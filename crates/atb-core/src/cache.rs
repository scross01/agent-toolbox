//! In-memory caches: one snapshot per process, one file per scan.
//!
//! Neither is persistent. The snapshot cache lives until the app writes (or the
//! user rescans); the file cache is scoped to one scan, so an edited config is
//! never served from an older scan.

use crate::model::Snapshot;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// One scan at a time, shared by every caller: the first request scans, the
/// rest wait and read the same answer. A write the app made clears it.
#[derive(Default)]
pub struct SnapshotCache {
    scan: Mutex<()>,
    cached: Mutex<Option<Arc<Snapshot>>>,
}

impl SnapshotCache {
    /// The current snapshot, scanning once if there is none.
    pub fn get(&self) -> Arc<Snapshot> {
        self.get_with(crate::scan::scan_with_usage_live)
    }

    /// The scan is a parameter so a test proves the single-flight without
    /// touching the developer's home directory.
    pub(crate) fn get_with(&self, scan: impl FnOnce() -> Snapshot) -> Arc<Snapshot> {
        // Bind then check: the guard is released before the scan lock below,
        // so the lock order is always scan then cached.
        let cached = self.cached_lock().clone();
        if let Some(snapshot) = cached {
            return snapshot;
        }
        let _one = self.scan_lock();
        let cached = self.cached_lock().clone();
        if let Some(snapshot) = cached {
            return snapshot;
        }
        let snapshot = Arc::new(scan());
        *self.cached_lock() = Some(Arc::clone(&snapshot));
        snapshot
    }

    /// After this app writes: the next read rescans. Takes the scan lock so an
    /// invalidate during a scan is not overwritten by that scan's result.
    pub fn invalidate(&self) {
        let _one = self.scan_lock();
        *self.cached_lock() = None;
    }

    /// The explicit Rescan: ignore what is cached, then read once.
    pub fn fresh(&self) -> Arc<Snapshot> {
        self.invalidate();
        self.get()
    }

    // Lock order is always scan then cached. A poisoned lock still holds a
    // usable value: a panic in one scan must not take the app down.
    fn scan_lock(&self) -> MutexGuard<'_, ()> {
        self.scan.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn cached_lock(&self) -> MutexGuard<'_, Option<Arc<Snapshot>>> {
        self.cached
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }
}

/// The text of every file one scan reads, keyed by path. A config declared by
/// several readers is read and parsed once.
#[derive(Default)]
pub struct FileCache(RefCell<HashMap<PathBuf, Arc<str>>>);

impl FileCache {
    pub fn read_to_string(&self, path: &Path) -> std::io::Result<Arc<str>> {
        if let Some(text) = self.0.borrow().get(path) {
            return Ok(Arc::clone(text));
        }
        let text: Arc<str> = std::fs::read_to_string(path)?.into();
        self.0
            .borrow_mut()
            .insert(path.to_path_buf(), Arc::clone(&text));
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn scratch_home(tag: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("atb-cache-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        home
    }

    /// Concurrent readers wait for one scan instead of scanning in parallel.
    /// The scan is a real one against a scratch home, so the test is hermetic.
    #[test]
    fn concurrent_reads_share_one_scan() {
        let home = Arc::new(scratch_home("flight"));
        let cache = Arc::new(SnapshotCache::default());
        let scans = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let home = Arc::clone(&home);
                let cache = Arc::clone(&cache);
                let scans = Arc::clone(&scans);
                std::thread::spawn(move || {
                    cache.get_with(|| {
                        scans.fetch_add(1, Ordering::SeqCst);
                        crate::scan::scan_in(&home)
                    })
                })
            })
            .collect();
        let answers: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();

        assert_eq!(
            scans.load(Ordering::SeqCst),
            1,
            "one scan serves all readers"
        );
        assert!(
            answers
                .iter()
                .all(|answer| Arc::ptr_eq(answer, &answers[0]))
        );
        let _ = std::fs::remove_dir_all(&*home);
    }

    #[test]
    fn invalidate_forces_the_next_scan() {
        let home = scratch_home("invalidate");
        let cache = SnapshotCache::default();
        let first = cache.get_with(|| crate::scan::scan_in(&home));
        assert!(Arc::ptr_eq(
            &first,
            &cache.get_with(|| crate::scan::scan_in(&home))
        ));
        cache.invalidate();
        let second = cache.get_with(|| crate::scan::scan_in(&home));
        assert!(!Arc::ptr_eq(&first, &second));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The second read of one path is the cached text, not a new allocation.
    #[test]
    fn a_file_is_read_once_per_scan() {
        let dir = std::env::temp_dir().join(format!("atb-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        std::fs::write(&file, "{\"a\": 1}").unwrap();

        let cache = FileCache::default();
        let first = cache.read_to_string(&file).unwrap();
        let second = cache.read_to_string(&file).unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(&*second, "{\"a\": 1}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
