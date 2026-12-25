//! Notices changed files by looking at them again and again. This needs no extra dependency
//! and works the same on every platform and for network folders.

use std::fs::{self, Metadata};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::Duration;

#[cfg(test)]
mod tests;

const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// Looking at more files twice a second would cost noticeable time.
pub const MAX_FILES: usize = 10_000;
/// Written by build tools, often many times while a service starts.
const IGNORED_DIRECTORIES: [&str; 3] = ["target", "node_modules", "__pycache__"];

/// Dropping the watcher ends its thread.
pub struct Watcher {
    findings: Arc<Findings>,
    _alive: SyncSender<()>,
}

#[derive(Default)]
struct Findings {
    has_changed: AtomicBool,
    has_too_many_files: AtomicBool,
}

impl Watcher {
    pub fn start(paths: Vec<PathBuf>) -> io::Result<Self> {
        let findings = Arc::new(Findings::default());
        let (alive, is_dropped) = sync_channel(0);
        let thread_findings = Arc::clone(&findings);
        thread::Builder::new()
            .name("watcher".to_string())
            .spawn(move || watch(&paths, &thread_findings, &is_dropped))?;
        Ok(Self { findings, _alive: alive })
    }

    /// Whether files have changed since the last call.
    pub fn take_change(&self) -> bool {
        self.findings.has_changed.swap(false, Ordering::Relaxed)
    }

    /// True once, when watching has ended because of the number of files.
    pub fn take_overload(&self) -> bool {
        self.findings.has_too_many_files.swap(false, Ordering::Relaxed)
    }
}

/// Reports a change only after the files have been quiet for one interval, so that saving
/// many files at once causes one restart.
fn watch(paths: &[PathBuf], findings: &Findings, is_dropped: &Receiver<()>) {
    let mut last_seen = fingerprint(paths);
    let mut is_pending = false;
    while is_dropped.recv_timeout(POLL_INTERVAL) == Err(RecvTimeoutError::Timeout) {
        let current = fingerprint(paths);
        if current.is_none() {
            findings.has_too_many_files.store(true, Ordering::Relaxed);
            return;
        }
        if current != last_seen {
            last_seen = current;
            is_pending = true;
        } else if is_pending {
            is_pending = false;
            findings.has_changed.store(true, Ordering::Relaxed);
        }
    }
}

/// Changes with every name, size and modification time. `None` means too many files.
fn fingerprint(paths: &[PathBuf]) -> Option<u64> {
    let mut open: Vec<PathBuf> = paths.to_vec();
    let mut count = 0;
    let mut sum = 0_u64;
    while let Some(path) = open.pop() {
        count += 1;
        if count > MAX_FILES {
            return None;
        }
        // Links inside a directory are not followed, which also rules out endless loops.
        let is_given = paths.contains(&path);
        let metadata = if is_given { fs::metadata(&path) } else { fs::symlink_metadata(&path) };
        let Ok(metadata) = metadata else { continue };
        if metadata.is_dir() {
            open.extend(entries(&path));
        }
        // The order in which a directory lists its files has no meaning, so it must not count.
        sum = sum.wrapping_add(hash(&path, &metadata));
    }
    Some(sum)
}

fn entries(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else { return Vec::new() };
    let is_watched = |name: &str| !name.starts_with('.') && !IGNORED_DIRECTORIES.contains(&name);
    entries
        .flatten()
        .filter(|entry| is_watched(&entry.file_name().to_string_lossy()))
        .map(|entry| entry.path())
        .take(MAX_FILES + 1)
        .collect()
}

fn hash(path: &Path, metadata: &Metadata) -> u64 {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    if !metadata.is_dir() {
        metadata.len().hash(&mut hasher);
        metadata.modified().ok().hash(&mut hasher);
    }
    hasher.finish()
}
