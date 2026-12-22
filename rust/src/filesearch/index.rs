//! In-memory file-name index for one NTFS volume, keyed by MFT record number.
//!
//! Pure data structure: no filesystem access, so it is unit-tested on any
//! platform. The NTFS reader fills it from the MFT and keeps it current from
//! the USN change journal.
//!
//! Layout: one fixed-size `Entry` per MFT record (record numbers are dense, so
//! a `Vec` replaces a hash map), with names packed into two shared byte
//! buffers: the original UTF-8 name for display and a case-folded copy that
//! the search scans. A rename appends the new name and leaves the old bytes as
//! garbage until the next compaction.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use memchr::memmem::Finder;
use unicode_normalization::UnicodeNormalization;

/// NTFS keeps the root directory in MFT record 5.
pub const ROOT_RECORD: u32 = 5;
/// Records below this are NTFS metadata files ($MFT, $LogFile, ...).
const FIRST_USER_RECORD: u32 = 16;
const MAX_DEPTH: usize = 128;

const USED: u8 = 1;
const DIRECTORY: u8 = 2;

pub const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

/// The MFT record number: the low 48 bits of a file reference number.
pub fn record_of(file_reference: u64) -> u32 {
    let record = file_reference & 0x0000_FFFF_FFFF_FFFF;
    u32::try_from(record).unwrap_or(u32::MAX)
}

/// The search form of a name or query: NFC, then lowercase.
pub fn fold(value: &str) -> String {
    if value.is_ascii() {
        return value.to_ascii_lowercase();
    }
    let composed: String = value.nfc().collect();
    composed.to_lowercase()
}

#[derive(Clone, Copy, Default)]
struct Entry {
    parent: u32,
    name: u32,
    folded: u32,
    name_len: u16,
    folded_len: u16,
    flags: u8,
}

impl Entry {
    fn used(&self) -> bool {
        self.flags & USED != 0
    }
}

pub struct VolumeIndex {
    /// Display root such as `C:`, without the trailing separator.
    pub root: String,
    entries: Vec<Entry>,
    names: Vec<u8>,
    folded: Vec<u8>,
    garbage: usize,
    live: usize,
}

/// A parsed query: every token must occur in the file name.
pub struct Query {
    phrase: Vec<u8>,
    tokens: Vec<Vec<u8>>,
}

impl Query {
    pub fn new(text: &str) -> Option<Self> {
        let folded = fold(text);
        let tokens: Vec<Vec<u8>> = folded
            .split_whitespace()
            .map(|token| token.as_bytes().to_vec())
            .collect();
        if tokens.is_empty() {
            return None;
        }
        let phrase = tokens.join(&b' ');
        Some(Self { phrase, tokens })
    }
}

/// Smaller is better: exact name, then prefix, then any match; then shorter
/// names, then folders before files.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    tier: u8,
    length: u16,
    file: bool,
    volume: u16,
    record: u32,
}

/// Collects the best `limit` matches across volumes and counts them all.
pub struct Collector {
    limit: usize,
    heap: BinaryHeap<Rank>,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    /// Last write time as a FILETIME (100 ns since 1601, UTC), when read.
    pub modified: Option<u64>,
    /// Size in bytes; files only, when read.
    pub size: Option<u64>,
}

impl Collector {
    pub fn new(limit: usize) -> Self {
        Self { limit: limit.max(1), heap: BinaryHeap::new(), total: 0 }
    }

    fn offer(&mut self, rank: Rank) {
        self.total += 1;
        if self.heap.len() < self.limit {
            self.heap.push(rank);
        } else if let Some(worst) = self.heap.peek() {
            if rank.cmp(worst) == Ordering::Less {
                self.heap.pop();
                self.heap.push(rank);
            }
        }
    }

    /// Best-first `(volume, record)` pairs.
    pub fn into_sorted(self) -> Vec<(usize, u32)> {
        self.heap
            .into_sorted_vec()
            .into_iter()
            .map(|rank| (rank.volume as usize, rank.record))
            .collect()
    }
}

impl VolumeIndex {
    pub fn new(root: &str) -> Self {
        let mut index = Self {
            root: root.trim_end_matches('\\').to_string(),
            entries: Vec::new(),
            names: Vec::new(),
            folded: Vec::new(),
            garbage: 0,
            live: 0,
        };
        index.ensure(ROOT_RECORD);
        index.entries[ROOT_RECORD as usize] =
            Entry { parent: ROOT_RECORD, flags: USED | DIRECTORY, ..Default::default() };
        index
    }

    /// Indexed files and folders, excluding the root.
    pub fn len(&self) -> usize {
        self.live
    }

    fn ensure(&mut self, record: u32) {
        let needed = record as usize + 1;
        if self.entries.len() < needed {
            self.entries.resize(needed, Entry::default());
        }
    }

    /// Reserve entry slots before a bulk load to avoid repeated growth.
    pub fn reserve(&mut self, records: usize, name_bytes: usize) {
        if records > self.entries.len() {
            self.entries.reserve(records - self.entries.len());
        }
        self.names.reserve(name_bytes);
        self.folded.reserve(name_bytes);
    }

    fn push_name(buffer: &mut Vec<u8>, value: &[u8]) -> (u32, u16) {
        let length = value.len().min(u16::MAX as usize);
        let offset = buffer.len() as u32;
        buffer.extend_from_slice(&value[..length]);
        (offset, length as u16)
    }

    /// Add or update one record from an MFT scan or a journal entry.
    pub fn upsert(&mut self, file_reference: u64, parent_reference: u64, name: &str, attributes: u32) {
        let record = record_of(file_reference);
        if record < FIRST_USER_RECORD || record == u32::MAX || name.is_empty() {
            return;
        }
        let parent = record_of(parent_reference);
        let mut flags = USED;
        if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            flags |= DIRECTORY;
        }
        self.ensure(record);
        let existing = self.entries[record as usize];
        if existing.used() {
            let current = &self.names[existing.name as usize..][..existing.name_len as usize];
            if current == name.as_bytes() {
                let entry = &mut self.entries[record as usize];
                entry.parent = parent;
                entry.flags = flags;
                return;
            }
            self.garbage += existing.name_len as usize + existing.folded_len as usize;
        } else {
            self.live += 1;
        }
        let (name_offset, name_len) = Self::push_name(&mut self.names, name.as_bytes());
        let folded_name = fold(name);
        let (folded_offset, folded_len) = Self::push_name(&mut self.folded, folded_name.as_bytes());
        self.entries[record as usize] = Entry {
            parent,
            name: name_offset,
            folded: folded_offset,
            name_len,
            folded_len,
            flags,
        };
        self.maybe_compact();
    }

    pub fn remove(&mut self, file_reference: u64) {
        let record = record_of(file_reference);
        if record < FIRST_USER_RECORD {
            return;
        }
        if let Some(entry) = self.entries.get_mut(record as usize) {
            if entry.used() {
                self.garbage += entry.name_len as usize + entry.folded_len as usize;
                *entry = Entry::default();
                self.live -= 1;
            }
        }
        self.maybe_compact();
    }

    fn maybe_compact(&mut self) {
        let total = self.names.len() + self.folded.len();
        if self.garbage < 4 << 20 || self.garbage * 2 < total {
            return;
        }
        let mut names = Vec::with_capacity(self.names.len() - self.garbage / 2);
        let mut folded = Vec::with_capacity(self.folded.len() - self.garbage / 2);
        for entry in self.entries.iter_mut().filter(|entry| entry.used() && entry.name_len > 0) {
            let name = &self.names[entry.name as usize..][..entry.name_len as usize];
            entry.name = Self::push_name(&mut names, name).0;
            let fold = &self.folded[entry.folded as usize..][..entry.folded_len as usize];
            entry.folded = Self::push_name(&mut folded, fold).0;
        }
        self.names = names;
        self.folded = folded;
        self.garbage = 0;
    }

    fn name_of(&self, entry: &Entry) -> &str {
        let bytes = &self.names[entry.name as usize..][..entry.name_len as usize];
        std::str::from_utf8(bytes).unwrap_or("")
    }

    /// Scan every name for the query and offer matches to `collector`.
    pub fn search(&self, query: &Query, volume: usize, collector: &mut Collector) {
        // The longest token is the most selective prefilter.
        let mut order: Vec<&[u8]> = query.tokens.iter().map(Vec::as_slice).collect();
        order.sort_by_key(|token| std::cmp::Reverse(token.len()));
        let finders: Vec<Finder<'_>> = order.iter().map(|token| Finder::new(*token)).collect();
        for (record, entry) in self.entries.iter().enumerate() {
            if !entry.used() || entry.folded_len == 0 {
                continue;
            }
            let name = &self.folded[entry.folded as usize..][..entry.folded_len as usize];
            if !finders.iter().all(|finder| finder.find(name).is_some()) {
                continue;
            }
            let tier = if name == query.phrase.as_slice() {
                0
            } else if name.starts_with(&query.phrase) {
                1
            } else {
                2
            };
            collector.offer(Rank {
                tier,
                length: entry.name_len,
                file: entry.flags & DIRECTORY == 0,
                volume: volume as u16,
                record: record as u32,
            });
        }
    }

    /// The full path and display data of a record, if it is still present.
    pub fn hit(&self, record: u32) -> Option<Hit> {
        let entry = *self.entries.get(record as usize)?;
        if !entry.used() || record == ROOT_RECORD {
            return None;
        }
        let mut parts: Vec<&str> = vec![self.name_of(&entry)];
        let mut current = entry.parent;
        let mut depth = 0;
        while current != ROOT_RECORD {
            let parent = self.entries.get(current as usize)?;
            if !parent.used() || depth > MAX_DEPTH {
                // An orphan (its folder is gone or not yet indexed).
                return None;
            }
            parts.push(self.name_of(parent));
            current = parent.parent;
            depth += 1;
        }
        let mut path = self.root.clone();
        for part in parts.iter().rev() {
            path.push('\\');
            path.push_str(part);
        }
        Some(Hit {
            name: self.name_of(&entry).to_string(),
            path,
            is_dir: entry.flags & DIRECTORY != 0,
            ..Default::default()
        })
    }
}

/// Search several volumes and resolve the best `limit` hits.
pub fn search_all<'a>(
    volumes: impl IntoIterator<Item = &'a VolumeIndex> + Clone,
    query: &Query,
    limit: usize,
) -> (Vec<Hit>, usize) {
    let mut collector = Collector::new(limit * 2);
    for (volume, index) in volumes.clone().into_iter().enumerate() {
        index.search(query, volume, &mut collector);
    }
    let total = collector.total;
    let indexes: Vec<&VolumeIndex> = volumes.into_iter().collect();
    let hits: Vec<Hit> = collector
        .into_sorted()
        .into_iter()
        .filter_map(|(volume, record)| indexes.get(volume)?.hit(record))
        .take(limit)
        .collect();
    (hits, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: u32 = FILE_ATTRIBUTE_DIRECTORY;
    const ROOT: u64 = 0x0005_0000_0000_0005;

    fn reference(record: u64) -> u64 {
        (7_u64 << 48) | record
    }

    fn sample() -> VolumeIndex {
        let mut index = VolumeIndex::new("C:\\");
        index.upsert(reference(100), ROOT, "Users", DIR);
        index.upsert(reference(101), reference(100), "박진수", DIR);
        index.upsert(reference(102), reference(101), "품질 보고서.xlsx", 0);
        index.upsert(reference(103), reference(101), "Report.DOCX", 0);
        index.upsert(reference(104), reference(100), "report", DIR);
        index.upsert(reference(105), ROOT, "$Recycle.Bin", DIR);
        index
    }

    fn find(index: &VolumeIndex, text: &str) -> Vec<String> {
        let query = Query::new(text).unwrap();
        search_all([index], &query, 50).0.into_iter().map(|hit| hit.path).collect()
    }

    #[test]
    fn builds_full_paths_from_parent_records() {
        let index = sample();
        assert_eq!(index.hit(102).unwrap().path, r"C:\Users\박진수\품질 보고서.xlsx");
        assert!(index.hit(ROOT_RECORD).is_none());
        assert_eq!(index.len(), 6);
    }

    #[test]
    fn matches_case_insensitively_and_ranks_exact_first() {
        let index = sample();
        assert_eq!(find(&index, "REPORT"), [r"C:\Users\report", r"C:\Users\박진수\Report.DOCX"]);
        assert_eq!(find(&index, "보고서"), [r"C:\Users\박진수\품질 보고서.xlsx"]);
    }

    #[test]
    fn every_token_must_match_the_name() {
        let index = sample();
        assert_eq!(find(&index, "품질 xlsx"), [r"C:\Users\박진수\품질 보고서.xlsx"]);
        assert!(find(&index, "품질 docx").is_empty());
        assert!(Query::new("   ").is_none());
    }

    #[test]
    fn folds_decomposed_hangul() {
        let mut index = VolumeIndex::new("D:");
        // "한글" in NFD, as files copied from macOS store it.
        index.upsert(reference(20), ROOT, "\u{1112}\u{1161}\u{11AB}\u{1100}\u{1173}\u{11AF}.txt", 0);
        assert_eq!(find(&index, "한글").len(), 1);
    }

    #[test]
    fn rename_move_and_delete_follow_the_journal() {
        let mut index = sample();
        index.upsert(reference(102), reference(100), "품질 결과.xlsx", 0);
        assert_eq!(find(&index, "품질"), [r"C:\Users\품질 결과.xlsx"]);
        index.remove(reference(102));
        assert!(find(&index, "품질").is_empty());
        assert_eq!(index.len(), 5);
        index.remove(reference(102));
        assert_eq!(index.len(), 5);
    }

    #[test]
    fn orphans_and_metadata_are_skipped() {
        let mut index = sample();
        index.upsert(reference(3), ROOT, "$Volume", 0);
        assert!(find(&index, "volume").is_empty());
        index.remove(reference(101));
        assert!(index.hit(102).is_none());
        assert!(find(&index, "보고서").is_empty());
    }

    #[test]
    fn keeps_only_the_best_hits_but_counts_all() {
        let mut index = VolumeIndex::new("C:");
        for record in 0..500_u64 {
            let name = format!("log{}.txt", "x".repeat((record % 40) as usize));
            index.upsert(reference(100 + record), ROOT, &name, 0);
        }
        index.upsert(reference(99), ROOT, "log", DIR);
        let query = Query::new("log").unwrap();
        let (hits, total) = search_all([&index], &query, 10);
        assert_eq!(total, 501);
        assert_eq!(hits.len(), 10);
        assert_eq!(hits[0].path, r"C:\log");
        assert!(hits[1..].iter().all(|hit| hit.name.len() <= "logxxxxx.txt".len()));
    }

    #[test]
    fn compaction_keeps_names_intact() {
        let mut index = VolumeIndex::new("C:");
        index.upsert(reference(16), ROOT, "keep.txt", 0);
        let long = "y".repeat(4000);
        for round in 0..1200 {
            index.upsert(reference(17), ROOT, &format!("{long}{round}"), 0);
        }
        assert!(index.garbage < 4 << 20);
        assert_eq!(find(&index, "keep"), [r"C:\keep.txt"]);
        assert_eq!(find(&index, "y1199").len(), 1);
    }

    #[test]
    fn multiple_volumes_merge_by_rank() {
        let mut c = VolumeIndex::new("C:");
        let mut d = VolumeIndex::new("D:");
        c.upsert(reference(20), ROOT, "abc-long-name", 0);
        d.upsert(reference(20), ROOT, "abc", 0);
        let query = Query::new("abc").unwrap();
        let (hits, total) = search_all([&c, &d], &query, 5);
        assert_eq!(total, 2);
        assert_eq!(hits[0].path, r"D:\abc");
    }
}
