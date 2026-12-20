//! Journal persistence and its exclusive lock.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::{data_dir, restrict, write_private, JournalEntry, TEMP_COUNTER};

/// A lock beside the journal.
///
/// On Unix it is an advisory `flock` on an open descriptor: the kernel releases
/// it when the holder exits, so age is never a reason to steal it, and the file
/// must not be unlinked because a second process would then lock a new inode
/// while the first still "held" the old one. Windows keeps the old
/// `create_new` + mtime heuristic as a best-effort fallback; it is not a tested
/// host.
#[cfg(unix)]
pub(crate) struct JournalLock {
    /// The file the lock covers; `apply_locked_in` checks it against its data
    /// directory. It is never removed.
    pub(super) path: PathBuf,
    /// Dropping the descriptor releases the `flock`.
    _file: std::fs::File,
}

#[cfg(not(unix))]
pub(crate) struct JournalLock {
    pub(super) path: PathBuf,
}

#[cfg(not(unix))]
impl Drop for JournalLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// One acquisition attempt. `None` means another process (or another
/// descriptor) holds it.
pub(super) fn try_lock(data_dir: &Path) -> io::Result<Option<JournalLock>> {
    fs::create_dir_all(data_dir)?;
    #[cfg(unix)]
    restrict(data_dir, 0o700)?;
    let path = data_dir.join(".journal.lock");

    #[cfg(unix)]
    {
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true);
        options.mode(0o600);
        let mut file = options.open(&path)?;
        restrict(&path, 0o600)?;
        // SAFETY: `file` is a live descriptor for the whole call, and `flock`
        // touches nothing in this process's memory.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let error = io::Error::last_os_error();
            return match error.kind() {
                io::ErrorKind::WouldBlock => Ok(None),
                _ => Err(error),
            };
        }
        // Held: the pid is diagnostics only, never the lock's authority.
        file.set_len(0)?;
        let _ = writeln!(file, "{}", std::process::id());
        Ok(Some(JournalLock { path, _file: file }))
    }

    #[cfg(not(unix))]
    {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        match options.open(&path) {
            Ok(mut file) => {
                let _ = writeln!(file, "{}", std::process::id());
                Ok(Some(JournalLock { path }))
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let stale = fs::metadata(&path)
                    .and_then(|meta| meta.modified())
                    .ok()
                    .and_then(|at| at.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(300));
                if stale {
                    let _ = fs::remove_file(&path);
                }
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
}

pub(crate) fn lock_journal(data_dir: &Path) -> io::Result<JournalLock> {
    for _ in 0..200 {
        if let Some(lock) = try_lock(data_dir)? {
            return Ok(lock);
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "another Agent Toolbox write is running; try again",
    ))
}

pub(super) fn drop_entries_in(data_dir: &Path, id: &str) -> io::Result<()> {
    // A rewrite cannot keep what it cannot parse: refuse instead.
    let entries = journal_in_checked(data_dir)?;
    let keep: Vec<&JournalEntry> = entries.iter().filter(|entry| entry.id != id).collect();
    rewrite_journal_in(data_dir, &keep)
}

/// Write the journal without the plans that undo consumed. The old file is
/// replaced whole, so a reader never sees half a journal.
pub(super) fn rewrite_journal_in(data_dir: &Path, keep: &[&JournalEntry]) -> io::Result<()> {
    let mut text = String::new();
    for entry in keep {
        let line = serde_json::to_string(entry)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        text.push_str(&line);
        text.push('\n');
    }
    fs::create_dir_all(data_dir)?;
    let path = data_dir.join("journal.jsonl");
    let tmp = data_dir.join(format!(
        ".journal.{}-{}.atb-tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    write_private(&tmp, &text)?;
    match fs::rename(&tmp, &path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&tmp);
            Err(error)
        }
    }
}

/// Append one line and nothing else. A read-modify-write of the whole file lost
/// an entry whenever two applies overlapped; every journal write is one entry.
pub(super) fn append_journal_in(data_dir: &Path, entry: &JournalEntry) -> io::Result<()> {
    let mut line = serde_json::to_string(entry)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    line.push('\n');
    let mut file = open_private_append(&data_dir.join("journal.jsonl"))?;
    file.write_all(line.as_bytes())
}

/// Create the data directory private, and open a state file `0600` (an
/// existing file is tightened too). The journal records paths and content
/// fingerprints, so it is never world-readable, even for a moment.
fn open_private_append(path: &Path) -> io::Result<std::fs::File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
        #[cfg(unix)]
        restrict(parent, 0o700)?;
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    options.mode(0o600);
    let file = options.open(path)?;
    #[cfg(unix)]
    restrict(path, 0o600)?;
    Ok(file)
}

pub fn journal() -> Vec<JournalEntry> {
    journal_in(&data_dir())
}

pub fn journal_in(data_dir: &Path) -> Vec<JournalEntry> {
    let Ok(text) = fs::read_to_string(data_dir.join("journal.jsonl")) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|l| serde_json::from_str::<JournalEntry>(l).ok())
        .collect()
}

/// The journal, with a read or parse failure reported instead of hidden.
/// The shell surfaces it; internal callers keep `journal_in`.
pub fn journal_checked() -> io::Result<Vec<JournalEntry>> {
    journal_in_checked(&data_dir())
}

pub fn journal_in_checked(data_dir: &Path) -> io::Result<Vec<JournalEntry>> {
    let text = match fs::read_to_string(data_dir.join("journal.jsonl")) {
        Ok(text) => text,
        // A journal that was never written is empty, not an error.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    text.lines()
        .enumerate()
        .map(|(index, line)| {
            serde_json::from_str::<JournalEntry>(line).map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("journal line {}: {error}", index + 1),
                )
            })
        })
        .collect()
}
