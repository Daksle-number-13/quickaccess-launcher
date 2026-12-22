//! Instant file-name search over every fixed NTFS drive.
//!
//! An indexer thread reads each drive's MFT once (a few seconds for a million
//! files), then polls the USN change journal every second so new, renamed and
//! deleted files show up without a rescan. A search thread answers the latest
//! query only, so typing never queues stale work. Reading the MFT needs
//! administrator rights; without them the service reports `NeedsAdmin`.

pub mod index;
pub mod ntfs;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub use index::Hit;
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
    pub total: usize,
}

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
    query: Mutex<Option<(u64, String, usize)>>,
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
    pub fn query(&mut self, generation: u64, text: &str, limit: usize) {
        if !self.search_thread {
            let shared = self.shared.clone();
            self.search_thread = std::thread::Builder::new()
                .name("QuickAccessFileSearch".to_string())
                .spawn(move || run_searcher(&shared))
                .is_ok();
        }
        *self.shared.query.lock().unwrap_or_else(|p| p.into_inner()) = Some((generation, text.to_string(), limit));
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

fn run_searcher(shared: &Shared) {
    loop {
        let (generation, text, limit) = {
            let mut slot = shared.query.lock().unwrap_or_else(|p| p.into_inner());
            loop {
                if let Some(request) = slot.take() {
                    break request;
                }
                slot = shared.wake.wait(slot).unwrap_or_else(|p| p.into_inner());
            }
        };
        let (hits, total) = search_blocking(shared, &text, limit);
        (shared.notify)(Notice::Results(Results { generation, hits, total }));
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
