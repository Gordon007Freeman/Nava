//! Parallel folder scanning with incremental updates.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;
use walkdir::WalkDir;

use super::tag::{self, TagData};

/// Directories that never contain music worth indexing.
const SKIPPED_DIRS: &[&str] = &[
    "$RECYCLE.BIN",
    "System Volume Information",
    "node_modules",
    ".git",
    ".trash",
];

/// What the scanner knows about a file it has seen before.
#[derive(Clone, Debug)]
pub struct KnownFile {
    pub id: u32,
    pub modified: u64,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub enum ScanEvent {
    Started { total: usize },
    Progress { scanned: usize, total: usize },
    Finished(Box<ScanResult>),
}

/// A file whose tags were read successfully.
#[derive(Debug)]
pub struct ScannedFile {
    pub path: PathBuf,
    pub modified: u64,
    pub size: u64,
    pub tags: TagData,
}

/// Outcome of a scan.
#[derive(Debug, Default)]
pub struct ScanResult {
    /// Files not seen before.
    pub added: Vec<ScannedFile>,
    /// Files whose modification time or size changed.
    pub updated: Vec<ScannedFile>,
    /// Files that no longer exist in any folder.
    pub removed: Vec<PathBuf>,
    /// Files that could not be read, with a reason.
    pub failed: Vec<(PathBuf, String)>,
    pub elapsed: Duration,
    pub unchanged: usize,
}

/// Metadata of a file used for change detection.
fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Some((modified, meta.len()))
}

/// Collect every audio file below `folders`, plus the individual `extra_files`
/// the user picked by hand (they may live outside any scanned folder).
pub fn collect_files(folders: &[PathBuf], extra_files: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut seen = HashSet::new();

    for folder in folders {
        if !folder.is_dir() {
            continue;
        }
        for entry in WalkDir::new(folder)
            .follow_links(false)
            .same_file_system(true)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                let skip = name.starts_with('.') && e.depth() > 0
                    || SKIPPED_DIRS.iter().any(|d| name.eq_ignore_ascii_case(d));
                !skip
            })
        {
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.into_path();
            if !tag::is_audio_file(&path) {
                continue;
            }
            // Canonicalise so overlapping folders do not index a file twice.
            let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen.insert(canonical.clone()) {
                files.push(canonical);
            }
        }
    }

    for file in extra_files {
        if !file.is_file() || !tag::is_audio_file(file) {
            continue;
        }
        let canonical = std::fs::canonicalize(file).unwrap_or_else(|_| file.clone());
        if seen.insert(canonical.clone()) {
            files.push(canonical);
        }
    }

    files.sort();
    files
}

/// Scan `folders` and `extra_files`, reporting progress on `events`. Files listed
/// in `known` whose modification time and size are unchanged are skipped.
pub fn scan(
    folders: &[PathBuf],
    extra_files: &[PathBuf],
    known: &HashMap<PathBuf, KnownFile>,
    events: UnboundedSender<ScanEvent>,
) -> ScanResult {
    let started = Instant::now();
    let files = collect_files(folders, extra_files);
    let total = files.len();
    let _ = events.send(ScanEvent::Started { total });

    let mut result = ScanResult::default();
    let mut present: HashSet<PathBuf> = HashSet::with_capacity(total);
    let mut to_read: Vec<(PathBuf, u64, u64, Option<u32>)> = Vec::new();

    for path in files {
        present.insert(path.clone());
        let Some((modified, size)) = file_stamp(&path) else {
            result.failed.push((path, "cannot read file metadata".into()));
            continue;
        };
        match known.get(&path) {
            Some(file) if file.modified == modified && file.size == size => {
                result.unchanged += 1;
            }
            file => to_read.push((path, modified, size, file.map(|f| f.id))),
        }
    }

    for (path, _) in known {
        if !present.contains(path) {
            result.removed.push(path.clone());
        }
    }

    let scanned = AtomicUsize::new(0);
    let progress_total = to_read.len();
    let parsed: Vec<Result<(PathBuf, u64, u64, Option<u32>, TagData), (PathBuf, String)>> =
        to_read
            .into_par_iter()
            .map(|(path, modified, size, id)| {
                let outcome = tag::read(&path)
                    .map(|tags| (path.clone(), modified, size, id, tags))
                    .map_err(|e| (path.clone(), e));
                let done = scanned.fetch_add(1, Ordering::Relaxed) + 1;
                if done % 16 == 0 || done == progress_total {
                    let _ = events.send(ScanEvent::Progress { scanned: done, total: progress_total });
                }
                outcome
            })
            .collect();

    for outcome in parsed {
        match outcome {
            Ok((path, modified, size, id, tags)) => {
                let file = ScannedFile { path, modified, size, tags };
                match id {
                    Some(_) => result.updated.push(file),
                    None => result.added.push(file),
                }
            }
            Err((path, message)) => result.failed.push((path, message)),
        }
    }

    result.elapsed = started.elapsed();
    let _ = events.send(ScanEvent::Finished(Box::new(result.clone())));
    result
}

impl Clone for ScanResult {
    fn clone(&self) -> Self {
        Self {
            added: self.added.clone(),
            updated: self.updated.clone(),
            removed: self.removed.clone(),
            failed: self.failed.clone(),
            elapsed: self.elapsed,
            unchanged: self.unchanged,
        }
    }
}

impl Clone for ScannedFile {
    fn clone(&self) -> Self {
        Self {
            path: self.path.clone(),
            modified: self.modified,
            size: self.size,
            tags: self.tags.clone(),
        }
    }
}

use rayon::prelude::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_extensions_are_detected_case_insensitively() {
        assert!(tag::is_audio_file(Path::new("/a/b.MP3")));
        assert!(tag::is_audio_file(Path::new("/a/b.flac")));
        assert!(!tag::is_audio_file(Path::new("/a/b.jpg")));
        assert!(!tag::is_audio_file(Path::new("/a/b")));
    }
}
