//! Instant file-name search over every fixed NTFS drive.
//!
//! An indexer thread reads each drive's MFT once (a few seconds for a million
//! files), then polls the USN change journal every second so new, renamed and
//! deleted files show up without a rescan. A search thread answers the latest
//! query only, so typing never queues stale work. Reading the MFT needs
//! administrator rights; without them the service reports `NeedsAdmin`.

pub mod index;
pub mod ntfs;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub use index::Hit;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::{GetFileAttributesExW, GetFileExInfoStandard, WIN32_FILE_ATTRIBUTE_DATA};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use index::{search_all, Query, VolumeIndex};
use ntfs::{OpenError, ReadError, Volume};

/// Results shown under the launcher's own shortcuts.
/// Hits resolved for a new query; scrolling asks for more in `MORE_STEP`s,
/// so every match can be reached without building paths for all of them.
pub const FIRST_PAGE: usize = 300;
pub const MORE_STEP: usize = 1000;
const POLL_INTERVAL: Duration = Duration::from_millis(1000);
const RESCAN_DELAY: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Off,
    /// The process is not elevated, so the MFT cannot be read.
    NeedsAdmin,
    Indexing { files: usize },
    Ready { files: usize },
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Results {
    pub generation: u64,
    pub hits: Vec<Hit>,
    /// Every match of the query.
    pub total: usize,
    /// How many of them scrolling can reach (a sorted list is capped).
    pub reachable: usize,
}

/// The column the PC file list is ordered by, as in Explorer's details view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    /// Best name match first (exact, prefix, then anywhere).
    #[default]
    Relevance,
    Name,
    Folder,
    Modified,
    Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

impl Sort {
    /// A click on a column header: first its natural direction (A→Z, newest
    /// or largest first), then reversed, then back to relevance.
    pub fn clicked(self, key: SortKey) -> Sort {
        let natural = matches!(key, SortKey::Modified | SortKey::Size);
        if key == SortKey::Relevance || self.key != key {
            Sort { key, descending: natural }
        } else if self.descending == natural {
            Sort { key, descending: !natural }
        } else {
            Sort::default()
        }
    }
}

/// Matches ordered by a column, at most; beyond this the list shows the
/// first `SORT_CAP` in relevance order, sorted.
pub const SORT_CAP: usize = 200_000;

pub enum Notice {
    Status(Status),
    Results(Results),
}

type Notify = Arc<dyn Fn(Notice) + Send + Sync>;

struct Shared {
    volumes: RwLock<Vec<VolumeIndex>>,
    status: Mutex<Status>,
    /// Bumped by `stop`; workers of an older session exit at their next check.
    session: AtomicU64,
    query: Mutex<Option<Request>>,
    wake: Condvar,
    notify: Notify,
}

impl Shared {
    fn set_status(&self, session: u64, status: Status) {
        if self.session.load(Ordering::SeqCst) != session {
            return;
        }
        let mut current = self.status.lock().unwrap_or_else(|p| p.into_inner());
        if *current != status {
            *current = status.clone();
            drop(current);
            (self.notify)(Notice::Status(status));
        }
    }

    fn live(&self, session: u64) -> bool {
        self.session.load(Ordering::SeqCst) == session
    }
}

pub struct FileSearch {
    shared: Arc<Shared>,
    search_thread: bool,
}

/// Whether this process runs with an elevated (administrator) token.
pub fn is_elevated() -> bool {
    // SAFETY: the token handle is closed below; the output buffer is a live
    // TOKEN_ELEVATION of the size passed.
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0_u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut TOKEN_ELEVATION as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

impl FileSearch {
    pub fn new(notify: impl Fn(Notice) + Send + Sync + 'static) -> Self {
        Self {
            shared: Arc::new(Shared {
                volumes: RwLock::new(Vec::new()),
                status: Mutex::new(Status::Off),
                session: AtomicU64::new(0),
                query: Mutex::new(None),
                wake: Condvar::new(),
                notify: Arc::new(notify),
            }),
            search_thread: false,
        }
    }

    pub fn status(&self) -> Status {
        self.shared.status.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Searching is possible as soon as the first drive is indexed.
    pub fn is_searchable(&self) -> bool {
        matches!(self.status(), Status::Ready { .. } | Status::Indexing { .. })
    }

    /// Begin indexing unless already running; no-op when not elevated.
    pub fn start(&mut self) {
        if !matches!(self.status(), Status::Off | Status::Failed(_) | Status::NeedsAdmin) {
            return;
        }
        let session = self.shared.session.fetch_add(1, Ordering::SeqCst) + 1;
        if !is_elevated() {
            self.shared.set_status(session, Status::NeedsAdmin);
            return;
        }
        self.shared.set_status(session, Status::Indexing { files: 0 });
        let shared = self.shared.clone();
        let spawned = std::thread::Builder::new()
            .name("QuickAccessFileIndex".to_string())
            .spawn(move || run_indexer(&shared, session));
        if let Err(error) = spawned {
            self.shared.set_status(session, Status::Failed(error.to_string()));
        }
    }

    /// Stop indexing and free the index memory.
    pub fn stop(&mut self) {
        let session = self.shared.session.fetch_add(1, Ordering::SeqCst) + 1;
        self.shared.volumes.write().unwrap_or_else(|p| p.into_inner()).clear();
        self.shared.set_status(session, Status::Off);
    }

    /// Search for `text`; the answer arrives as `Notice::Results`.
    pub fn query(&mut self, generation: u64, text: &str, limit: usize, sort: Sort, extend: bool) {
        if !self.search_thread {
            let shared = self.shared.clone();
            self.search_thread = std::thread::Builder::new()
                .name("QuickAccessFileSearch".to_string())
                .spawn(move || run_searcher(&shared))
                .is_ok();
        }
        *self.shared.query.lock().unwrap_or_else(|p| p.into_inner()) =
            Some(Request { generation, text: text.to_string(), limit, sort, extend });
        self.shared.wake.notify_one();
    }

    /// Run one query synchronously; for the command-line self-check.
    pub fn search_now(&self, text: &str) -> (Vec<Hit>, usize) {
        search_blocking(&self.shared, text, FIRST_PAGE)
    }
}

/// `--file-search-check <report.json>`: index this PC, then prove that a new
/// file appears and a deleted one disappears through the change journal. Used
/// by CI, whose Windows runners are elevated. Returns the process exit code.
pub fn self_check(report: &std::path::Path) -> i32 {
    let mut search = FileSearch::new(|_| {});
    let started = Instant::now();
    search.start();
    let deadline = started + Duration::from_secs(600);
    let status = loop {
        let status = search.status();
        if !matches!(status, Status::Indexing { .. }) || Instant::now() > deadline {
            break status;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let index_ms = started.elapsed().as_millis();
    let mut checks = serde_json::Map::new();
    let mut ok = matches!(status, Status::Ready { .. });
    if ok {
        let timer = Instant::now();
        let (hits, total) = search.search_now("notepad.exe");
        checks.insert("notepad_ms".into(), (timer.elapsed().as_secs_f64() * 1000.0).into());
        checks.insert("notepad_total".into(), total.into());
        checks.insert("notepad_first".into(), hits.first().map(|hit| hit.path.clone()).unwrap_or_default().into());
        ok &= total > 0;

        let name = format!("qa-filesearch-{}.txt", uuid::Uuid::new_v4().simple());
        let path = std::env::temp_dir().join(&name);
        let wait_for = |present: bool| {
            let until = Instant::now() + Duration::from_secs(15);
            loop {
                let found = search.search_now(&name).1 > 0;
                if found == present || Instant::now() > until {
                    return found == present;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        };
        let created = std::fs::write(&path, b"x").is_ok() && wait_for(true);
        let removed = std::fs::remove_file(&path).is_ok() && wait_for(false);
        checks.insert("journal_create".into(), created.into());
        checks.insert("journal_delete".into(), removed.into());
        ok &= created && removed;
    }
    let value = serde_json::json!({
        "ok": ok,
        "elevated": is_elevated(),
        "status": format!("{status:?}"),
        "index_ms": index_ms as u64,
        "checks": checks,
    });
    let _ = std::fs::write(report, serde_json::to_string_pretty(&value).unwrap_or_default());
    search.stop();
    i32::from(!ok)
}

fn search_blocking(shared: &Shared, text: &str, limit: usize) -> (Vec<Hit>, usize) {
    let Some(query) = Query::new(text) else {
        return (Vec::new(), 0);
    };
    let volumes = shared.volumes.read().unwrap_or_else(|p| p.into_inner());
    search_all(volumes.iter(), &query, limit.max(1))
}

struct Request {
    generation: u64,
    text: String,
    limit: usize,
    sort: Sort,
    /// Same query and order, longer list: reuse the sorted result.
    extend: bool,
}

/// Read size and modification time for the rows about to be shown.
pub fn stat(hit: &mut Hit) {
    if hit.modified.is_some() {
        return;
    }
    let path = if hit.path.len() >= 240 { format!(r"\\?\{}", hit.path) } else { hit.path.clone() };
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    // SAFETY: the path is NUL-terminated and `data` matches the info level.
    let read = unsafe {
        GetFileAttributesExW(PCWSTR(wide.as_ptr()), GetFileExInfoStandard, (&mut data as *mut WIN32_FILE_ATTRIBUTE_DATA).cast())
    };
    if read.is_ok() {
        let time = data.ftLastWriteTime;
        hit.modified = Some((u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime));
        if !hit.is_dir {
            hit.size = Some((u64::from(data.nFileSizeHigh) << 32) | u64::from(data.nFileSizeLow));
        }
    }
}

/// `2026-12-22 15:05` in local time, as Explorer's details view shows it.
pub fn format_modified(filetime: u64) -> String {
    let time = FILETIME { dwLowDateTime: filetime as u32, dwHighDateTime: (filetime >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: plain conversions between caller-owned structs.
    let converted = unsafe {
        FileTimeToSystemTime(&time, &mut utc).is_ok() && SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_ok()
    };
    if !converted {
        return String::new();
    }
    format!("{:04}-{:02}-{:02} {:02}:{:02}", local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute)
}

/// Explorer's size column: whole kilobytes, rounded up.
pub fn format_size(bytes: u64) -> String {
    let kilobytes = bytes.div_ceil(1024);
    let digits = kilobytes.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{grouped} KB")
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('\\').map_or("", |(parent, _)| parent)
}

fn compare_present(a: Option<u64>, b: Option<u64>, descending: bool) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (Some(a), Some(b)) => {
            if descending {
                b.cmp(&a)
            } else {
                a.cmp(&b)
            }
        }
        // Unknown values (folders have no size) go last either way.
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// Order hits by a column. Stable, so ties keep relevance order.
pub fn sort_hits(hits: &mut [Hit], sort: Sort) {
    match sort.key {
        SortKey::Relevance => return,
        SortKey::Name => hits.sort_by_cached_key(|hit| index::fold(&hit.name)),
        SortKey::Folder => hits.sort_by_cached_key(|hit| (index::fold(parent_of(&hit.path)), index::fold(&hit.name))),
        SortKey::Modified => hits.sort_by(|a, b| compare_present(a.modified, b.modified, sort.descending)),
        SortKey::Size => hits.sort_by(|a, b| compare_present(a.size, b.size, sort.descending)),
    }
    if sort.descending && matches!(sort.key, SortKey::Name | SortKey::Folder) {
        hits.reverse();
    }
}

/// Dates and sizes already read, so narrowing a query ("C", "CC", "CCU")
/// or switching between date and size order does not read them again.
/// Entries expire so a file changed since stays correct.
struct StatCache {
    entries: HashMap<String, (Option<u64>, Option<u64>)>,
    since: Instant,
}

const STAT_CACHE_TTL: Duration = Duration::from_secs(60);
const STAT_CACHE_MAX: usize = 400_000;
const STAT_THREADS: usize = 8;
/// How many hits a stat worker reads between checks for a newer query.
const STAT_CHECK_EVERY: usize = 128;

impl StatCache {
    fn new() -> Self {
        Self { entries: HashMap::new(), since: Instant::now() }
    }

    fn expire(&mut self) {
        if self.since.elapsed() > STAT_CACHE_TTL || self.entries.len() > STAT_CACHE_MAX {
            self.entries.clear();
            self.since = Instant::now();
        }
    }
}

/// A newer query is waiting, so the current one's answer would be thrown away.
fn superseded(shared: &Shared) -> bool {
    shared.query.lock().unwrap_or_else(|p| p.into_inner()).is_some()
}

/// Read dates and sizes for every hit, in parallel and from the cache where
/// possible. Returns `false`, leaving the work unfinished, once a newer query
/// arrives.
fn stat_all(shared: &Shared, hits: &mut [Hit], cache: &mut StatCache) -> bool {
    cache.expire();
    let mut missing: Vec<usize> = Vec::new();
    for (position, hit) in hits.iter_mut().enumerate() {
        if hit.modified.is_some() {
            continue;
        }
        match cache.entries.get(&hit.path) {
            Some(&(modified, size)) => {
                hit.modified = modified;
                hit.size = size;
            }
            None => missing.push(position),
        }
    }
    if missing.is_empty() {
        return true;
    }
    let mut work: Vec<Hit> = missing.iter().map(|&position| std::mem::take(&mut hits[position])).collect();
    let cancelled = AtomicBool::new(false);
    let chunk = work.len().div_ceil(STAT_THREADS).max(1);
    std::thread::scope(|scope| {
        for part in work.chunks_mut(chunk) {
            let cancelled = &cancelled;
            scope.spawn(move || {
                for (done, hit) in part.iter_mut().enumerate() {
                    if done % STAT_CHECK_EVERY == 0 && (cancelled.load(Ordering::Relaxed) || superseded(shared)) {
                        cancelled.store(true, Ordering::Relaxed);
                        return;
                    }
                    stat(hit);
                }
            });
        }
    });
    for (&position, hit) in missing.iter().zip(work) {
        if hit.modified.is_some() {
            cache.entries.insert(hit.path.clone(), (hit.modified, hit.size));
        }
        hits[position] = hit;
    }
    !cancelled.load(Ordering::Relaxed)
}

/// `None` when a newer query arrived first.
fn search_sorted(shared: &Shared, text: &str, sort: Sort, cache: &mut StatCache) -> Option<(Vec<Hit>, usize)> {
    let (mut hits, total) = search_blocking(shared, text, SORT_CAP);
    if superseded(shared) {
        return None;
    }
    if matches!(sort.key, SortKey::Modified | SortKey::Size) && !stat_all(shared, &mut hits, cache) {
        return None;
    }
    sort_hits(&mut hits, sort);
    Some((hits, total))
}

fn run_searcher(shared: &Shared) {
    let mut sorted: Option<(String, Sort, Vec<Hit>, usize)> = None;
    let mut cache = StatCache::new();
    loop {
        let Request { generation, text, limit, sort, extend } = {
            let mut slot = shared.query.lock().unwrap_or_else(|p| p.into_inner());
            loop {
                if let Some(request) = slot.take() {
                    break request;
                }
                slot = shared.wake.wait(slot).unwrap_or_else(|p| p.into_inner());
            }
        };
        let (mut hits, total, reachable) = if sort.key == SortKey::Relevance {
            sorted = None;
            let (hits, total) = search_blocking(shared, &text, limit);
            (hits, total, total)
        } else {
            let reusable = extend && sorted.as_ref().is_some_and(|(cached, order, _, _)| *cached == text && *order == sort);
            if !reusable {
                let Some((hits, total)) = search_sorted(shared, &text, sort, &mut cache) else {
                    // Typing went on; answer only the latest query.
                    sorted = None;
                    continue;
                };
                sorted = Some((text.clone(), sort, hits, total));
            }
            let (_, _, all, total) = sorted.as_ref().expect("filled above");
            (all[..limit.min(all.len())].to_vec(), *total, all.len())
        };
        if !stat_all(shared, &mut hits, &mut cache) {
            continue;
        }
        (shared.notify)(Notice::Results(Results { generation, hits, total, reachable }));
    }
}

fn total_files(shared: &Shared) -> usize {
    shared.volumes.read().unwrap_or_else(|p| p.into_inner()).iter().map(VolumeIndex::len).sum()
}

/// Index one drive from its MFT.
fn scan(volume: &mut Volume, drive: &str) -> Result<VolumeIndex, String> {
    let mut index = VolumeIndex::new(drive);
    index.reserve(1 << 20, 24 << 20);
    volume.enumerate(|change| {
        let name = String::from_utf16_lossy(change.name);
        index.upsert(change.file, change.parent, &name, change.attributes);
    })?;
    Ok(index)
}

fn apply_changes(volume: &mut Volume, index: &mut VolumeIndex) -> Result<usize, ReadError> {
    volume.read_changes(|change| {
        if change.is_delete() {
            index.remove(change.file);
        } else if !change.is_stale_name() {
            let name = String::from_utf16_lossy(change.name);
            index.upsert(change.file, change.parent, &name, change.attributes);
        }
    })
}

fn run_indexer(shared: &Shared, session: u64) {
    let started = Instant::now();
    let mut volumes: Vec<(String, Volume)> = Vec::new();
    let mut last_error = None;
    for drive in ntfs::ntfs_fixed_drives() {
        if !shared.live(session) {
            return;
        }
        let mut volume = match Volume::open(&drive) {
            Ok(volume) => volume,
            Err(OpenError::AccessDenied) => {
                shared.set_status(session, Status::NeedsAdmin);
                return;
            }
            Err(OpenError::Other(error)) => {
                crate::log_warn!("File search skipped {drive}: {error}");
                last_error = Some(error);
                continue;
            }
        };
        match scan(&mut volume, &drive) {
            Ok(index) => {
                if !shared.live(session) {
                    return;
                }
                shared.volumes.write().unwrap_or_else(|p| p.into_inner()).push(index);
                shared.set_status(session, Status::Indexing { files: total_files(shared) });
                volumes.push((drive, volume));
            }
            Err(error) => {
                crate::log_warn!("File search could not read {drive}: {error}");
                last_error = Some(error);
            }
        }
    }
    if volumes.is_empty() {
        shared.set_status(
            session,
            Status::Failed(last_error.unwrap_or_else(|| "검색할 NTFS 드라이브가 없습니다".to_string())),
        );
        return;
    }
    crate::log_info!(
        "File search indexed {} entries on {} drive(s) in {} ms",
        total_files(shared),
        volumes.len(),
        started.elapsed().as_millis()
    );
    shared.set_status(session, Status::Ready { files: total_files(shared) });

    loop {
        std::thread::sleep(POLL_INTERVAL);
        if !shared.live(session) {
            return;
        }
        for (position, (drive, volume)) in volumes.iter_mut().enumerate() {
            let mut indexes = shared.volumes.write().unwrap_or_else(|p| p.into_inner());
            let Some(index) = indexes.get_mut(position) else { return };
            match apply_changes(volume, index) {
                Ok(_) => {}
                Err(ReadError::Rescan) => {
                    drop(indexes);
                    crate::log_warn!("File search journal reset on {drive}; rescanning");
                    match scan(volume, drive) {
                        Ok(fresh) if shared.live(session) => {
                            if let Some(slot) =
                                shared.volumes.write().unwrap_or_else(|p| p.into_inner()).get_mut(position)
                            {
                                *slot = fresh;
                            }
                        }
                        Ok(_) => return,
                        Err(error) => {
                            crate::log_warn!("File search rescan failed on {drive}: {error}");
                            std::thread::sleep(RESCAN_DELAY);
                        }
                    }
                }
                Err(ReadError::Other(error)) => {
                    drop(indexes);
                    crate::log_warn!("File search journal read failed on {drive}: {error}");
                    std::thread::sleep(RESCAN_DELAY);
                }
            }
        }
        shared.set_status(session, Status::Ready { files: total_files(shared) });
    }
}

#[cfg(test)]
mod sort_tests {
    use super::*;

    fn hit(name: &str, path: &str, modified: Option<u64>, size: Option<u64>) -> Hit {
        Hit { name: name.into(), path: path.into(), is_dir: size.is_none(), modified, size }
    }

    #[test]
    fn header_clicks_cycle_like_explorer_then_back_to_relevance() {
        let none = Sort::default();
        let name = none.clicked(SortKey::Name);
        assert_eq!(name, Sort { key: SortKey::Name, descending: false });
        let name_reversed = name.clicked(SortKey::Name);
        assert!(name_reversed.descending);
        assert_eq!(name_reversed.clicked(SortKey::Name), Sort::default());
        assert_eq!(name.clicked(SortKey::Modified), Sort { key: SortKey::Modified, descending: true });
    }

    #[test]
    fn sorts_by_each_column_with_unknown_values_last() {
        let base = vec![
            hit("b.txt", r"C:\z\b.txt", Some(2), Some(10)),
            hit("A 폴더", r"C:\a\A 폴더", Some(3), None),
            hit("c.txt", r"C:\m\c.txt", None, Some(30)),
        ];
        let names = |hits: &[Hit]| hits.iter().map(|hit| hit.name.clone()).collect::<Vec<_>>();
        let mut hits = base.clone();
        sort_hits(&mut hits, Sort { key: SortKey::Name, descending: false });
        assert_eq!(names(&hits), ["A 폴더", "b.txt", "c.txt"]);
        sort_hits(&mut hits, Sort { key: SortKey::Folder, descending: true });
        assert_eq!(names(&hits), ["b.txt", "c.txt", "A 폴더"]);
        sort_hits(&mut hits, Sort { key: SortKey::Modified, descending: true });
        assert_eq!(names(&hits), ["A 폴더", "b.txt", "c.txt"]);
        sort_hits(&mut hits, Sort { key: SortKey::Size, descending: false });
        assert_eq!(names(&hits), ["b.txt", "c.txt", "A 폴더"]);
    }

    #[test]
    fn sizes_read_like_explorer() {
        assert_eq!(format_size(0), "0 KB");
        assert_eq!(format_size(1), "1 KB");
        assert_eq!(format_size(1024), "1 KB");
        assert_eq!(format_size(5_000_000), "4,883 KB");
    }
}
