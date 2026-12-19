//! Reversible writes: dry-run diff, timestamped backup, atomic replace, undo.
//!
//! Order is fixed and there is no fast path. Nothing in this module is reachable
//! without producing a diff first.

use crate::paths;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Suffix for the temp file of an atomic write, so two applies to one file in
/// one process cannot collide on the same name.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    Context,
    Add,
    Remove,
    /// Omitted unchanged lines between hunks.
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_line: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub id: String,
    pub at: String,
    pub target: String,
    pub backup: String,
    pub op: String,
    /// How undo restores the target. A removal moves the directory or link
    /// aside, so it is put back as a whole; a text edit is written from the
    /// backup file. Old journals carry no field and are text edits.
    #[serde(default)]
    pub kind: EntryKind,
    /// Fingerprint of the bytes this entry expects to replace at undo time. A
    /// file edited after the apply no longer matches, so undo refuses instead of
    /// overwriting the newer work. Old journals carry no field and are accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Whether the target was absent before a text write: `Some(true)` is an
    /// explicit creation whose undo removes the file, `Some(false)` was an
    /// existing file. Old journals, vendor writes and moves carry no field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<bool>,
    /// A vendor action is recorded before it runs and marked `done` after. Undo
    /// ignores an entry whose vendor never finished.
    #[serde(default)]
    pub state: EntryState,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryState {
    #[default]
    Done,
    Pending,
}

fn fingerprint(text: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(text.as_bytes());
    format!("{:x}", hash.finalize())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    #[default]
    Text,
    Moved,
}

pub fn data_dir() -> PathBuf {
    paths::home().join(".agent-toolbox")
}

fn now_epoch_secs() -> String {
    // Seconds since epoch, formatted without pulling in a date crate.
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

/// What a plan changes. A config edit is a pair of strings; a removal names
/// whole paths, because a skill is a directory and its links are not lines.
#[derive(Debug, Clone)]
pub enum PlanBody {
    Text { before: String, after: String },
    Remove { paths: Vec<PathBuf> },
}

pub struct Plan {
    pub target: PathBuf,
    pub body: PlanBody,
    pub op: String,
    /// True when the preview saw no file and the plan creates one. Kept apart
    /// from an empty `before` so undo restores absence instead of an empty file.
    pub create: bool,
}

impl Plan {
    pub fn new(
        target: impl AsRef<Path>,
        before: impl Into<String>,
        after: impl Into<String>,
        op: &str,
    ) -> Self {
        Self {
            target: target.as_ref().to_path_buf(),
            body: PlanBody::Text {
                before: before.into(),
                after: after.into(),
            },
            op: op.to_string(),
            create: false,
        }
    }

    /// A plan that creates a file the preview found absent. Absence is carried
    /// explicitly so an empty existing file is never treated as a creation.
    pub fn create(target: impl AsRef<Path>, after: impl Into<String>, op: &str) -> Self {
        Self {
            target: target.as_ref().to_path_buf(),
            body: PlanBody::Text {
                before: String::new(),
                after: after.into(),
            },
            op: op.to_string(),
            create: true,
        }
    }

    /// A plan that removes whole paths. `target` is what the sheet names; every
    /// path in `paths` is listed in the diff and moved to the backup on apply.
    pub fn remove(target: impl AsRef<Path>, paths: Vec<PathBuf>, op: &str) -> Self {
        Self {
            target: target.as_ref().to_path_buf(),
            body: PlanBody::Remove { paths },
            op: op.to_string(),
            create: false,
        }
    }

    /// Hunks only: three lines of context around each change. A whole-file
    /// context is unusable in a sheet and prints configuration unrelated to the
    /// edit. A removal has no lines, so it lists its paths, one removed line
    /// each: the sheet then shows the full set of changes before anything moves.
    pub(crate) fn diff(&self) -> Vec<DiffLine> {
        match &self.body {
            PlanBody::Text { before, after } => trim_context(diff_lines(before, after), 3),
            PlanBody::Remove { paths } => paths
                .iter()
                .map(|path| DiffLine {
                    kind: DiffKind::Remove,
                    text: paths::display(path),
                    old_line: None,
                    new_line: None,
                })
                .collect(),
        }
    }

    /// The only diff allowed to leave the process or reach a screen: a config
    /// file's context lines carry whatever credential the row is about.
    pub fn redacted_diff(&self) -> Vec<DiffLine> {
        self.diff()
            .into_iter()
            .map(|line| DiffLine {
                text: crate::secrets::redact_text(&line.text),
                ..line
            })
            .collect()
    }

    pub fn is_noop(&self) -> bool {
        match &self.body {
            PlanBody::Text { before, after } => before == after,
            PlanBody::Remove { paths } => paths.is_empty(),
        }
    }
}

/// What one applied write produced. Serialized by every shell, so the JSON of
/// an apply cannot differ between the CLI, the window and the server.
#[derive(Debug, Serialize)]
pub struct Applied {
    pub id: String,
    pub target: String,
    pub backup: String,
}

/// The answer to an apply, identical on the local server and the desktop
/// shell: the flag the UI reads plus the write it produced. The CLI keeps its
/// richer envelope (it also prints previews and errors).
#[derive(Debug, Serialize)]
pub struct AppliedView {
    pub applied: bool,
    #[serde(flatten)]
    pub write: Applied,
}

/// Write a plan, but only when every path it touches is inside `$HOME`. The
/// shells call this one; `apply_in` exists for tests with a scratch folder.
pub fn apply(plan: &Plan) -> io::Result<Applied> {
    apply_owned_in(plan, &data_dir())
}

/// The shell entry for a plan whose data directory is chosen by the caller.
/// `apply_in` stays the scratch-folder seam for tests.
pub fn apply_owned_in(plan: &Plan, data_dir: &Path) -> io::Result<Applied> {
    ensure_owned(plan)?;
    apply_in(plan, data_dir)
}

/// The ownership check at apply time, after the plan was made. A target that
/// resolved outside `$HOME` since the preview is refused, not written.
fn ensure_owned(plan: &Plan) -> io::Result<()> {
    let targets: Vec<&Path> = match &plan.body {
        PlanBody::Text { .. } => vec![&plan.target],
        PlanBody::Remove { paths } => paths.iter().map(PathBuf::as_path).collect(),
    };
    for target in targets {
        if !paths::within_home(target) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "{} is outside the home directory; Agent Toolbox does not write it",
                    target.display()
                ),
            ));
        }
    }
    Ok(())
}

/// `apply` with an explicit data directory, so a test can keep its backup and
/// journal in a scratch folder instead of the user's `~/.agent-toolbox`.
pub fn apply_in(plan: &Plan, data_dir: &Path) -> io::Result<Applied> {
    if plan.is_noop() {
        return Err(no_change());
    }
    let lock = lock_journal(data_dir)?;
    apply_locked_in(plan, data_dir, &lock)
}

/// Apply a plan while the caller already holds the journal lock for
/// `data_dir`. Used by settings updates that must write two files under one
/// lock without re-entering the journal.
pub(crate) fn apply_owned_locked_in(
    plan: &Plan,
    data_dir: &Path,
    lock: &JournalLock,
) -> io::Result<Applied> {
    ensure_owned(plan)?;
    apply_locked_in(plan, data_dir, lock)
}

fn no_change() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "no change to apply")
}

fn apply_locked_in(plan: &Plan, data_dir: &Path, lock: &JournalLock) -> io::Result<Applied> {
    if lock.path != data_dir.join(".journal.lock") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the journal lock does not cover this data directory",
        ));
    }
    if plan.is_noop() {
        return Err(no_change());
    }
    match &plan.body {
        PlanBody::Text { before, after } => apply_text(plan, before, after, data_dir),
        PlanBody::Remove { paths } => apply_remove(plan, paths, data_dir),
    }
}

fn new_id() -> String {
    // Microseconds plus a counter separate two applies in one millisecond: an id
    // names one plan, and undo restores exactly that plan.
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0);
    format!(
        "{micros}-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// A folder that holds the copies undo restores. It carries the same credentials
/// the config did, so on unix it is private to the user, not `755`.
fn create_backup_dir(data_dir: &Path, id: &str) -> io::Result<PathBuf> {
    let backups = data_dir.join("backups");
    fs::create_dir_all(&backups)?;
    restrict(&backups, 0o700)?;
    let dir = backups.join(id);
    fs::create_dir_all(&dir)?;
    restrict(&dir, 0o700)?;
    Ok(dir)
}

/// Create or replace a private file. It is created with mode `0600` on unix
/// before the first byte is written, so a backup or journal never sits
/// world-readable, even for a moment.
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(path)?;
    file.write_all(text.as_bytes())
}

#[cfg(unix)]
fn restrict(path: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn restrict(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

/// The mode a replaced file must keep. A new file holds credentials as often as
/// an old one, so it starts private.
#[cfg(unix)]
fn target_mode(target: &Path) -> Option<u32> {
    match fs::symlink_metadata(target) {
        Ok(meta) => Some(meta.permissions().mode() & 0o777),
        Err(_) => Some(0o600),
    }
}

#[cfg(not(unix))]
fn target_mode(_target: &Path) -> Option<u32> {
    None
}

fn stale_error(target: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "{} changed since the preview; preview the change again",
            target.display()
        ),
    )
}

/// The caller already holds the journal lock across the stale check, backup,
/// journal append and replacement.
fn apply_text(plan: &Plan, before: &str, after: &str, data_dir: &Path) -> io::Result<Applied> {
    // The plan is bound to the bytes it was built from. An editor or a vendor
    // that wrote the file after the preview wins; this apply is refused.
    let current = match fs::read_to_string(&plan.target) {
        Ok(text) => {
            // The preview saw this path absent; a file that appeared since is
            // a presence mismatch, even when its bytes are empty.
            if plan.create {
                return Err(stale_error(&plan.target));
            }
            text
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // A missing existing file is stale, whether the preview saw empty
            // bytes or not. Only an explicit creation expects absence.
            if !plan.create {
                return Err(stale_error(&plan.target));
            }
            String::new()
        }
        Err(error) => return Err(error),
    };
    if current != before {
        return Err(stale_error(&plan.target));
    }

    let id = new_id();
    let dir = create_backup_dir(data_dir, &id)?;

    let file_name = plan
        .target
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "config".into());
    let backup = dir.join(&file_name);
    write_private(&backup, before)?;
    restrict(&backup, 0o600)?;

    let entry = JournalEntry {
        id: id.clone(),
        at: now_epoch_secs(),
        target: plan.target.display().to_string(),
        backup: backup.display().to_string(),
        op: plan.op.clone(),
        kind: EntryKind::Text,
        expected: Some(fingerprint(after)),
        created: Some(plan.create),
        state: EntryState::Done,
    };
    // Record the recovery state before the mutation. A journal write that fails
    // leaves the target untouched.
    if let Err(error) = append_journal_in(data_dir, &entry) {
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }

    if let Err(error) = atomic_write(&plan.target, after) {
        let _ = drop_entries_in(data_dir, &id);
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }

    Ok(Applied {
        id,
        target: plan.target.display().to_string(),
        backup: backup.display().to_string(),
    })
}

/// Move every named path into this plan's backup folder, then journal each one.
/// A path that is missing refuses the whole plan before anything moves, so a
/// half-applied removal cannot exist. If a move fails partway, the paths moved
/// so far go back; the backup folder is dropped only when every restore
/// succeeded, because a failed restore is recoverable from nothing else.
fn apply_remove(plan: &Plan, paths: &[PathBuf], data_dir: &Path) -> io::Result<Applied> {
    for path in paths {
        if fs::symlink_metadata(path).is_err() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} is not there", path.display()),
            ));
        }
    }

    let id = new_id();
    let dir = create_backup_dir(data_dir, &id)?;

    let entries: Vec<JournalEntry> = paths
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| format!("item-{index}"));
            JournalEntry {
                id: id.clone(),
                at: now_epoch_secs(),
                target: path.display().to_string(),
                backup: dir.join(format!("{index}-{name}")).display().to_string(),
                op: plan.op.clone(),
                kind: EntryKind::Moved,
                expected: None,
                created: None,
                state: EntryState::Done,
            }
        })
        .collect();

    // Every path is journaled before the first move. A journal failure leaves
    // all of them where they are.
    for entry in &entries {
        if let Err(error) = append_journal_in(data_dir, entry) {
            let _ = drop_entries_in(data_dir, &id);
            let _ = fs::remove_dir_all(&dir);
            return Err(error);
        }
    }

    let mut moved: Vec<&JournalEntry> = Vec::new();
    for entry in &entries {
        if let Err(error) = move_path(Path::new(&entry.target), Path::new(&entry.backup)) {
            return Err(rollback_moves(&moved, data_dir, &id, &dir, error));
        }
        moved.push(entry);
    }

    Ok(Applied {
        id,
        target: plan.target.display().to_string(),
        backup: dir.display().to_string(),
    })
}

/// Move the already-applied paths back. The backup directory and its journal
/// lines are kept whenever any restore fails: they are the only recovery path.
fn rollback_moves(
    moved: &[&JournalEntry],
    data_dir: &Path,
    id: &str,
    dir: &Path,
    cause: io::Error,
) -> io::Error {
    let mut failed = Vec::new();
    for done in moved.iter().rev() {
        if let Err(error) = move_path(Path::new(&done.backup), Path::new(&done.target)) {
            failed.push(format!("{}: {error}", done.target));
        }
    }
    if failed.is_empty() {
        let _ = drop_entries_in(data_dir, id);
        let _ = fs::remove_dir_all(dir);
        cause
    } else {
        io::Error::new(
            cause.kind(),
            format!(
                "{cause}; restoring {} failed ({}), so the backup was kept at {}",
                failed.len(),
                failed.join(", "),
                dir.display()
            ),
        )
    }
}

/// Append one line and nothing else. A read-modify-write of the whole file lost
/// an entry whenever two applies overlapped; every journal write is one entry.
fn append_journal_in(data_dir: &Path, entry: &JournalEntry) -> io::Result<()> {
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

/// Restore one plan: the newest, or the one this id names. A removal plan wrote
/// one line per path, so its id restores all of them. The consumed lines leave
/// the journal, so a second undo goes one plan further back.
pub fn undo(matches: Option<&str>) -> io::Result<usize> {
    undo_in(matches, &data_dir())
}

pub fn undo_in(matches: Option<&str>, data_dir: &Path) -> io::Result<usize> {
    // One lock covers read, restore and rewrite, so a concurrent apply cannot
    // append between the read and the rewrite and lose its entry.
    let _lock = lock_journal(data_dir)?;
    let entries = journal_in(data_dir);
    let done: Vec<&JournalEntry> = entries
        .iter()
        .filter(|entry| entry.state == EntryState::Done)
        .collect();
    let Some(newest) = done.last() else {
        return Ok(0);
    };
    let id = matches.unwrap_or(&newest.id);
    let plan: Vec<&JournalEntry> = done
        .iter()
        .copied()
        .filter(|entry| entry.id == id)
        .collect();
    if plan.is_empty() {
        return Ok(0);
    }

    // Pre-flight the whole plan before restoring anything: a refusal halfway
    // through would leave some paths restored while the journal still lists
    // all of them, and a retry then finds their targets occupied.
    for entry in &plan {
        let backup = Path::new(&entry.backup);
        match entry.kind {
            EntryKind::Text => {
                // An explicit creation is checked before the legacy empty-file
                // shortcut: undo removes the file, never writes the backup back.
                if entry.created == Some(true) {
                    check_undo_creation(entry)?;
                    continue;
                }
                if !backup.is_file() {
                    continue;
                }
                let content = fs::read_to_string(backup)?;
                let current = fs::read_to_string(&entry.target).unwrap_or_default();
                if let Some(expected) = &entry.expected {
                    if fingerprint(&current) != *expected && current != content {
                        return Err(stale_error(Path::new(&entry.target)));
                    }
                }
            }
            EntryKind::Moved => {
                if fs::symlink_metadata(backup).is_err() {
                    continue;
                }
                if fs::symlink_metadata(&entry.target).is_ok() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "{} exists again; refusing to replace it from the backup",
                            entry.target
                        ),
                    ));
                }
            }
        }
    }

    let mut reverted = 0;
    let mut spent_dirs: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    for entry in &plan {
        let backup = Path::new(&entry.backup);
        match entry.kind {
            EntryKind::Text => {
                if entry.created == Some(true) {
                    if check_undo_creation(entry)? {
                        match fs::remove_file(&entry.target) {
                            Ok(()) => {}
                            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                            Err(error) => return Err(error),
                        }
                    }
                    reverted += 1;
                    if let Some(dir) = backup.parent() {
                        spent_dirs.insert(dir.to_path_buf());
                    }
                    continue;
                }
                if !backup.is_file() {
                    if let Some(dir) = backup.parent() {
                        spent_dirs.insert(dir.to_path_buf());
                    }
                    continue;
                }
                let content = fs::read_to_string(backup)?;
                let current = fs::read_to_string(&entry.target).unwrap_or_default();
                if let Some(expected) = &entry.expected {
                    if fingerprint(&current) != *expected {
                        // The edit never landed: the target still holds what the
                        // backup does. Drop the line; there is nothing to undo.
                        if current == content {
                            if let Some(dir) = backup.parent() {
                                spent_dirs.insert(dir.to_path_buf());
                            }
                            continue;
                        }
                        return Err(stale_error(Path::new(&entry.target)));
                    }
                }
                atomic_write(Path::new(&entry.target), &content)?;
                reverted += 1;
                if let Some(dir) = backup.parent() {
                    spent_dirs.insert(dir.to_path_buf());
                }
            }
            EntryKind::Moved => {
                if fs::symlink_metadata(backup).is_err() {
                    if let Some(dir) = backup.parent() {
                        spent_dirs.insert(dir.to_path_buf());
                    }
                    continue;
                }
                let target = Path::new(&entry.target);
                if fs::symlink_metadata(target).is_ok() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "{} exists again; refusing to replace it from the backup",
                            target.display()
                        ),
                    ));
                }
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                move_path(backup, target)?;
                reverted += 1;
                if let Some(dir) = backup.parent() {
                    spent_dirs.insert(dir.to_path_buf());
                }
            }
        }
    }

    // The plan is spent. Drop its lines so a second undo cannot replay it.
    let keep: Vec<&JournalEntry> = entries.iter().filter(|entry| entry.id != id).collect();
    rewrite_journal_in(data_dir, &keep)?;
    // The plan is spent: its journal lines and its backups both go. A failed
    // removal is not an error here (the undo itself succeeded); the rollback
    // path has the same best-effort cleanup.
    for dir in spent_dirs {
        let _ = fs::remove_dir_all(dir);
    }
    Ok(reverted)
}

/// Refuse a creation undo without touching the target, naming the reason.
fn creation_undo_refused(target: &Path, reason: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {reason}; refusing to remove it", target.display()),
    )
}

/// Check a creation entry before undo removes its target. Returns true when
/// the target is still present and must be removed; an absent target is already
/// undone. Requires a valid empty backup, an in-scope regular target with no
/// symlink substitution, and bytes matching the recorded fingerprint.
fn check_undo_creation(entry: &JournalEntry) -> io::Result<bool> {
    let target = Path::new(&entry.target);
    let backup = Path::new(&entry.backup);
    let meta = match fs::symlink_metadata(backup) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(creation_undo_refused(target, "the backup is missing"))
        }
        Err(error) => return Err(error),
    };
    if !meta.is_file() {
        return Err(creation_undo_refused(
            target,
            "the backup is not a regular file",
        ));
    }
    let backup_content = fs::read_to_string(backup)?;
    if !backup_content.is_empty() {
        return Err(creation_undo_refused(
            target,
            "the backup for a created file is not empty",
        ));
    }

    let meta = match fs::symlink_metadata(target) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if meta.file_type().is_symlink() {
        return Err(creation_undo_refused(target, "the target is now a symlink"));
    }
    if !meta.is_file() {
        return Err(creation_undo_refused(
            target,
            "the target is not a regular file",
        ));
    }
    if !paths::within_home(target) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} is outside the home directory; Agent Toolbox does not remove it",
                target.display()
            ),
        ));
    }
    let expected = entry
        .expected
        .as_deref()
        .ok_or_else(|| stale_error(target))?;
    let current = fs::read_to_string(target)?;
    if fingerprint(&current) != expected {
        return Err(stale_error(target));
    }
    Ok(true)
}

/// A lock beside the journal. `create_new` is atomic on every platform this
/// build supports; a lock left by a killed process goes stale after five
/// minutes and is cleared.
pub(crate) struct JournalLock {
    path: PathBuf,
}

impl Drop for JournalLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) fn lock_journal(data_dir: &Path) -> io::Result<JournalLock> {
    fs::create_dir_all(data_dir)?;
    #[cfg(unix)]
    restrict(data_dir, 0o700)?;
    let path = data_dir.join(".journal.lock");
    for _ in 0..200 {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        match options.open(&path) {
            Ok(mut file) => {
                let _ = writeln!(file, "{}", std::process::id());
                return Ok(JournalLock { path });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let stale = fs::metadata(&path)
                    .and_then(|meta| meta.modified())
                    .ok()
                    .and_then(|at| at.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(300));
                if stale {
                    let _ = fs::remove_file(&path);
                    continue;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "another Agent Toolbox write is running; try again",
    ))
}

fn drop_entries_in(data_dir: &Path, id: &str) -> io::Result<()> {
    let entries = journal_in(data_dir);
    let keep: Vec<&JournalEntry> = entries.iter().filter(|entry| entry.id != id).collect();
    rewrite_journal_in(data_dir, &keep)
}

/// A vendor command is about to change a file Agent Toolbox does not write. The
/// file and a pending journal line are saved first, so a failed vendor run and
/// a finished one both have a recovery path.
pub struct ExternalWrite {
    id: String,
    target: PathBuf,
    backup: PathBuf,
    before: String,
    data_dir: PathBuf,
    lock: Option<JournalLock>,
}

pub fn begin_external(target: &Path, op: &str) -> io::Result<ExternalWrite> {
    if !paths::within_home(target) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} is outside the home directory; Agent Toolbox does not write it",
                target.display()
            ),
        ));
    }
    let data_dir = data_dir();
    let lock = lock_journal(&data_dir)?;
    let before = fs::read_to_string(target)?;
    let id = new_id();
    let dir = create_backup_dir(&data_dir, &id)?;
    let name = target
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "config".into());
    let backup = dir.join(name);
    write_private(&backup, &before)?;
    restrict(&backup, 0o600)?;
    let entry = JournalEntry {
        id: id.clone(),
        at: now_epoch_secs(),
        target: target.display().to_string(),
        backup: backup.display().to_string(),
        op: op.to_string(),
        kind: EntryKind::Text,
        expected: None,
        created: None,
        state: EntryState::Pending,
    };
    if let Err(error) = append_journal_in(&data_dir, &entry) {
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }
    Ok(ExternalWrite {
        id,
        target: target.to_path_buf(),
        backup,
        before,
        data_dir,
        lock: Some(lock),
    })
}

impl ExternalWrite {
    /// Mark the vendor action complete and bind undo to what the vendor left.
    pub fn commit(mut self) -> io::Result<Applied> {
        let after = fs::read_to_string(&self.target).unwrap_or_default();
        let mut entries = journal_in(&self.data_dir);
        for entry in entries.iter_mut().filter(|entry| entry.id == self.id) {
            entry.state = EntryState::Done;
            entry.expected = Some(fingerprint(&after));
        }
        let keep: Vec<&JournalEntry> = entries.iter().collect();
        rewrite_journal_in(&self.data_dir, &keep)?;
        self.lock.take();
        Ok(Applied {
            id: self.id.clone(),
            target: self.target.display().to_string(),
            backup: self.backup.display().to_string(),
        })
    }

    /// Put the file back after a vendor failure, then forget the pending line.
    /// A restore that fails keeps the line, so the file is not left unaccounted.
    pub fn rollback(self) -> io::Result<()> {
        atomic_write(&self.target, &self.before)?;
        drop_entries_in(&self.data_dir, &self.id)
    }
}

/// Write the journal without the plans that undo consumed. The old file is
/// replaced whole, so a reader never sees half a journal.
fn rewrite_journal_in(data_dir: &Path, keep: &[&JournalEntry]) -> io::Result<()> {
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

/// Move a path to its backup, falling back to copy and delete when the two sit
/// on different volumes (a rename cannot cross one). A symlink is moved as the
/// link itself, never followed: `rename` acts on the link, which is what a
/// removed link must keep for undo.
fn move_path(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(rename_error) => {
            copy_path(from, to).map_err(|_| rename_error)?;
            remove_path(from)
        }
    }
}

/// Copy a link, a file or a directory tree. Used only as the cross-volume
/// fallback for `move_path`.
fn copy_path(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(from)?;
        return symlink(&target, to);
    }
    if meta.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_path(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    fs::copy(from, to).map(|_| ())
}

fn remove_path(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

#[cfg(unix)]
fn symlink(target: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(windows)]
fn symlink(target: &Path, at: &Path) -> io::Result<()> {
    if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, at)
    } else {
        std::os::windows::fs::symlink_file(target, at)
    }
}

/// Replace `path` with `text` as a private file: `0600` on unix whether or not
/// it existed, and no backup or journal entry. For the one credential the user
/// chooses to keep (the Agents View token): a settings write would copy it into
/// both, and those are never a place for a secret.
pub(crate) fn replace_private(path: &Path, text: &str) -> io::Result<()> {
    // The mode is set before the rename, not after: a pre-existing 0644 file
    // must never be world-readable for the moment between the two.
    atomic_write_as(path, text, Some(0o600))
}

/// Write beside the target, then rename over it. A symlink is refused rather
/// than followed: renaming over it would replace the user's link with a regular
/// file, and writing through it would edit a file the plan never named.
fn atomic_write(target: &Path, content: &str) -> io::Result<()> {
    atomic_write_as(target, content, target_mode(target))
}

fn atomic_write_as(target: &Path, content: &str, mode: Option<u32>) -> io::Result<()> {
    if fs::symlink_metadata(target).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is a symlink; resolve it and target the real file",
                target.display()
            ),
        ));
    }
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let name = target
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    // The temp file is created with the umask, and the rename would carry that
    // mode onto the target: a private config would become readable by others.
    let tmp = parent.join(format!(
        ".{name}.{}-{}.atb-tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    // Create the temporary file private, before any configuration bytes land
    // in it. The umask is not trusted to hide credentials, even briefly.
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&tmp)?;
    file.write_all(content.as_bytes())?;
    drop(file);
    if let Some(mode) = mode {
        if let Err(error) = restrict(&tmp, mode) {
            let _ = fs::remove_file(&tmp);
            return Err(error);
        }
    }
    match fs::rename(&tmp, target) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&tmp);
            Err(error)
        }
    }
}

fn trim_context(lines: Vec<DiffLine>, context: usize) -> Vec<DiffLine> {
    if !lines.iter().any(|line| line.kind != DiffKind::Context) {
        return Vec::new();
    }
    let mut keep = vec![false; lines.len()];
    for (index, line) in lines.iter().enumerate() {
        if line.kind == DiffKind::Context {
            continue;
        }
        let low = index.saturating_sub(context);
        let high = (index + context).min(lines.len() - 1);
        for slot in &mut keep[low..=high] {
            *slot = true;
        }
    }
    let mut out = Vec::with_capacity(lines.len());
    let mut skipped = false;
    for (index, line) in lines.into_iter().enumerate() {
        if keep[index] {
            out.push(line);
            skipped = false;
        } else if !skipped {
            out.push(DiffLine {
                kind: DiffKind::Skip,
                text: "⋯".into(),
                old_line: None,
                new_line: None,
            });
            skipped = true;
        }
    }
    out
}

/// Line diff via longest-common-subsequence. Files here are configuration-sized.
pub fn diff_lines(before: &str, after: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();

    if a.len() * b.len() > 4_000_000 {
        // Pathological size: fall back to a whole-file replacement view.
        let mut out = Vec::new();
        for (i, line) in a.iter().enumerate() {
            out.push(DiffLine {
                kind: DiffKind::Remove,
                text: (*line).into(),
                old_line: Some(i + 1),
                new_line: None,
            });
        }
        for (i, line) in b.iter().enumerate() {
            out.push(DiffLine {
                kind: DiffKind::Add,
                text: (*line).into(),
                old_line: None,
                new_line: Some(i + 1),
            });
        }
        return out;
    }

    let mut dp = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(DiffLine {
                kind: DiffKind::Context,
                text: a[i].into(),
                old_line: Some(i + 1),
                new_line: Some(j + 1),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine {
                kind: DiffKind::Remove,
                text: a[i].into(),
                old_line: Some(i + 1),
                new_line: None,
            });
            i += 1;
        } else {
            out.push(DiffLine {
                kind: DiffKind::Add,
                text: b[j].into(),
                old_line: None,
                new_line: Some(j + 1),
            });
            j += 1;
        }
    }
    while i < a.len() {
        out.push(DiffLine {
            kind: DiffKind::Remove,
            text: a[i].into(),
            old_line: Some(i + 1),
            new_line: None,
        });
        i += 1;
    }
    while j < b.len() {
        out.push(DiffLine {
            kind: DiffKind::Add,
            text: b[j].into(),
            old_line: None,
            new_line: Some(j + 1),
        });
        j += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every shell serializes this one shape, so all three name the journal
    /// entry and the backup the same way.
    #[test]
    fn applied_serializes_its_id_target_and_backup() {
        let applied = Applied {
            id: "journal-3".into(),
            target: "/home/u/.claude.json".into(),
            backup: "/home/u/.agent-toolbox/backups/3".into(),
        };
        let value = serde_json::to_value(&applied).unwrap();
        assert_eq!(value["id"], "journal-3");
        assert_eq!(value["target"], "/home/u/.claude.json");
        assert_eq!(value["backup"], "/home/u/.agent-toolbox/backups/3");
    }

    /// The server and the desktop shell answer with one shape: the flag plus
    /// the write, exactly four keys.
    #[test]
    fn an_applied_view_names_the_flag_and_the_write() {
        let view = AppliedView {
            applied: true,
            write: Applied {
                id: "journal-3".into(),
                target: "/home/u/.claude.json".into(),
                backup: "/home/u/.agent-toolbox/backups/3".into(),
            },
        };
        let value = serde_json::to_value(&view).unwrap();
        let keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["applied", "id", "target", "backup"]);
        assert_eq!(value["applied"], true);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("atb-write-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The journal carries paths and content fingerprints: it is private, like
    /// the backups beside it.
    #[cfg(unix)]
    #[test]
    fn the_journal_and_its_directory_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("journal-mode");
        let target = dir.join("config.json");
        fs::write(&target, "{}\n").unwrap();
        let data = dir.join("data");
        apply_in(
            &Plan::new(&target, "{}\n", "{\"a\": 1}\n", "mcp.enable"),
            &data,
        )
        .unwrap();

        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&data), 0o700, "the data directory is private");
        assert_eq!(
            mode(&data.join("journal.jsonl")),
            0o600,
            "the journal is private"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// The mode is set before the rename: a pre-existing 0644 token file never
    /// sits world-readable after the write.
    #[cfg(unix)]
    #[test]
    fn replace_private_lands_with_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("private");
        let file = dir.join("token");
        fs::write(&file, "old").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();

        replace_private(&file, "new").unwrap();

        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// The ownership check is the gate: a target that resolves outside the home
    /// is refused and left untouched.
    #[cfg(unix)]
    #[test]
    fn a_write_target_outside_home_is_refused() {
        let home = scratch("owned-home");
        let outside = scratch("owned-outside");
        let real = outside.join("outside.json");
        fs::write(&real, "{}\n").unwrap();
        let link = home.join("link.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        // The plan names the link's real target, as one built from a scan would.
        let plan = Plan::new(
            paths::resolve_target(&link),
            "{}\n",
            "{\"a\": 1}\n",
            "mcp.enable",
        );
        let data = home.join("data");
        let error = paths::with_home(&home, || apply_owned_in(&plan, &data))
            .expect_err("a target outside home is refused");
        assert!(error.to_string().contains("outside the home directory"));
        assert_eq!(fs::read_to_string(&real).unwrap(), "{}\n");

        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&outside);
    }

    /// A config reached through a dotfiles link: the plan names the real file,
    /// so the link survives and the journal can undo into it.
    #[cfg(unix)]
    #[test]
    fn a_plan_for_a_link_writes_the_file_and_keeps_the_link() {
        let dir = scratch("link");
        let real = dir.join("real.json");
        fs::write(&real, "{\"a\": 1}\n").unwrap();
        let link = dir.join("link.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let plan = Plan::new(
            paths::resolve_target(&link),
            "{\"a\": 1}\n",
            "{\"a\": 2}\n",
            "mcp.enable",
        );
        let data = dir.join("data");
        let applied = apply_in(&plan, &data).unwrap();

        assert_eq!(fs::read_to_string(&real).unwrap(), "{\"a\": 2}\n");
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink(),
            "the link stays a link"
        );
        let real = fs::canonicalize(&real).unwrap().display().to_string();
        assert_eq!(applied.target, real);
        assert_eq!(journal_in(&data)[0].target, real);

        let _ = fs::remove_dir_all(&dir);
    }

    /// Defence against a link swapped in after the plan was built: writing
    /// would replace the link or edit a file the plan never named.
    #[cfg(unix)]
    #[test]
    fn atomic_write_refuses_a_symlink() {
        let dir = scratch("refuse");
        let real = dir.join("real.toml");
        fs::write(&real, "x = 1\n").unwrap();
        let link = dir.join("link.toml");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let error = atomic_write(&link, "x = 2\n").expect_err("a symlink is not a write target");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains(&link.display().to_string()));
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "x = 1\n");

        let _ = fs::remove_dir_all(&dir);
    }

    /// Two applies, two journal lines: the journal is appended, never rewritten
    /// from a stale copy.
    #[test]
    fn every_apply_appends_one_journal_line() {
        let dir = scratch("journal");
        let target = dir.join("config.json");
        fs::write(&target, "{}\n").unwrap();
        let data = dir.join("data");
        apply_in(
            &Plan::new(&target, "{}\n", "{\"a\": 1}\n", "mcp.enable"),
            &data,
        )
        .unwrap();
        apply_in(
            &Plan::new(&target, "{\"a\": 1}\n", "{\"a\": 2}\n", "mcp.disable"),
            &data,
        )
        .unwrap();

        let entries = journal_in(&data);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].op, "mcp.enable");
        assert_eq!(entries[1].op, "mcp.disable");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A config that was private stays private, and so does its backup: both
    /// hold whatever credential the row is about.
    #[cfg(unix)]
    #[test]
    fn a_write_keeps_the_files_mode_and_its_backup_private() {
        let dir = scratch("mode");
        let target = dir.join("config.json");
        fs::write(&target, "{}\n").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();

        let data = dir.join("data");
        let applied = apply_in(
            &Plan::new(&target, "{}\n", "{\"a\": 1}\n", "mcp.enable"),
            &data,
        )
        .unwrap();

        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&target), 0o600, "the target keeps its mode");
        let backup = Path::new(&applied.backup);
        assert_eq!(mode(backup), 0o600, "the backup is private");
        assert_eq!(
            mode(backup.parent().unwrap()),
            0o700,
            "the folder is private"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// A bare undo restores one plan, not the whole history, and consumes the
    /// lines it restored so the next undo goes one step further back.
    #[test]
    fn undo_restores_one_plan_at_a_time() {
        let dir = scratch("undo-one");
        let target = dir.join("config.json");
        fs::write(&target, "0\n").unwrap();
        let data = dir.join("data");
        let first = apply_in(&Plan::new(&target, "0\n", "1\n", "mcp.enable"), &data).unwrap();
        apply_in(&Plan::new(&target, "1\n", "2\n", "mcp.disable"), &data).unwrap();

        assert_eq!(undo_in(None, &data).unwrap(), 1);
        assert_eq!(fs::read_to_string(&target).unwrap(), "1\n");
        assert_eq!(journal_in(&data).len(), 1, "only the older plan is left");
        assert_eq!(journal_in(&data)[0].id, first.id);

        assert_eq!(undo_in(None, &data).unwrap(), 1);
        assert_eq!(fs::read_to_string(&target).unwrap(), "0\n");
        assert!(journal_in(&data).is_empty(), "both plans are spent");

        assert_eq!(undo_in(None, &data).unwrap(), 0);
        assert_eq!(fs::read_to_string(&target).unwrap(), "0\n");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A restored plan takes its backup with it; a refused undo keeps it.
    #[test]
    fn undo_drops_the_backup_it_restored() {
        let dir = scratch("undo-backup");
        let target = dir.join("config.json");
        fs::write(&target, "0\n").unwrap();
        let data = dir.join("data");
        let applied = apply_in(&Plan::new(&target, "0\n", "1\n", "mcp.enable"), &data).unwrap();
        let backup_dir = Path::new(&applied.backup).parent().unwrap().to_path_buf();
        assert!(backup_dir.exists());

        assert_eq!(undo_in(Some(&applied.id), &data).unwrap(), 1);
        assert!(!backup_dir.exists(), "the spent backup is removed");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A removal plan restores every path or none: if one target is occupied
    /// again, the whole undo is refused before anything is moved back.
    #[test]
    fn a_refused_undo_restores_nothing() {
        let dir = scratch("undo-prefight");
        let data = dir.join("data");
        let first = dir.join("a.txt");
        let second = dir.join("b.txt");
        fs::write(&first, "a").unwrap();
        fs::write(&second, "b").unwrap();
        let applied = apply_in(
            &Plan::remove(&first, vec![first.clone(), second.clone()], "skill.delete"),
            &data,
        )
        .unwrap();
        assert!(!first.exists() && !second.exists(), "both paths moved");
        fs::write(&second, "recreated").unwrap();

        let error = undo_in(Some(&applied.id), &data).expect_err("the target is occupied");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(!first.exists(), "nothing was restored before the refusal");
        assert_eq!(fs::read_to_string(&second).unwrap(), "recreated");
        assert_eq!(journal_in(&data).len(), 2, "the journal is untouched");
        assert!(
            Path::new(&applied.backup).exists(),
            "a refused undo keeps the backup"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// An id restores that plan alone and consumes its lines, leaving the others.
    #[test]
    fn undo_by_id_restores_and_consumes_that_plan() {
        let dir = scratch("undo-id");
        let target = dir.join("config.json");
        fs::write(&target, "0\n").unwrap();
        let data = dir.join("data");
        let first = apply_in(&Plan::new(&target, "0\n", "1\n", "mcp.enable"), &data).unwrap();
        apply_in(&Plan::new(&target, "1\n", "2\n", "mcp.disable"), &data).unwrap();

        // The older plan cannot be undone while a newer edit sits on top: that
        // would silently discard the second change.
        let error = undo_in(Some(&first.id), &data).expect_err("a stale undo is refused");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read_to_string(&target).unwrap(), "2\n");
        assert_eq!(journal_in(&data).len(), 2, "nothing was consumed");

        // Newest first, then the older plan is current and restores cleanly.
        assert_eq!(undo_in(None, &data).unwrap(), 1);
        assert_eq!(fs::read_to_string(&target).unwrap(), "1\n");
        assert_eq!(undo_in(Some(&first.id), &data).unwrap(), 1);
        assert_eq!(fs::read_to_string(&target).unwrap(), "0\n");
        assert!(journal_in(&data).is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    /// A new file has no bytes to compare, so an explicit creation may create
    /// it, and undo restores absence rather than an empty file.
    #[test]
    fn a_missing_file_may_be_created_when_the_preview_was_empty() {
        let dir = scratch("new-file");
        let target = dir.join("config.toml");
        let data = dir.join("data");

        paths::with_home(&dir, || {
            let applied = apply_in(
                &Plan::create(&target, "agentsview_url = \"x\"\n", "config.set"),
                &data,
            )
            .expect("a new file is writable");

            assert_eq!(
                fs::read_to_string(&target).unwrap(),
                "agentsview_url = \"x\"\n"
            );
            assert_eq!(undo_in(Some(&applied.id), &data).unwrap(), 1);
            assert!(!target.exists(), "undo restores absence, not an empty file");
            assert!(journal_in(&data).is_empty());
        });

        let _ = fs::remove_dir_all(&dir);
    }

    /// A file that appears between the preview and the locked write is not
    /// overwritten: the creation plan expects absence.
    #[test]
    fn creation_race_refuses_when_an_absent_file_becomes_empty() {
        let dir = scratch("race-appear");
        let target = dir.join("config.toml");
        let data = dir.join("data");
        let plan = Plan::create(&target, "url = \"x\"\n", "config.set");
        fs::write(&target, "").unwrap();

        let error = apply_in(&plan, &data).expect_err("the file appeared");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read_to_string(&target).unwrap(), "");
        assert!(journal_in(&data).is_empty(), "no entry for a refused apply");
        assert!(!data.join("backups").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    /// An existing empty file removed after the preview is gone: the update
    /// plan does not recreate it as a creation.
    #[test]
    fn creation_race_refuses_when_an_empty_file_becomes_absent() {
        let dir = scratch("race-vanish");
        let target = dir.join("config.toml");
        let data = dir.join("data");
        fs::write(&target, "").unwrap();
        let plan = Plan::new(&target, "", "url = \"x\"\n", "config.set");
        fs::remove_file(&target).unwrap();

        let error = apply_in(&plan, &data).expect_err("the file vanished");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(!target.exists());
        assert!(journal_in(&data).is_empty(), "no entry for a refused apply");
        assert!(!data.join("backups").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    /// The target's bytes changed after the creation apply: undo refuses and
    /// keeps the journal line and backup for recovery.
    #[test]
    fn undo_creation_guard_refuses_changed_bytes() {
        let dir = scratch("creation-changed");
        let target = dir.join("config.toml");
        let data = dir.join("data");
        let applied = paths::with_home(&dir, || {
            apply_in(&Plan::create(&target, "url = \"x\"\n", "config.set"), &data).unwrap()
        });
        fs::write(&target, "url = \"newer\"\n").unwrap();

        let error = paths::with_home(&dir, || undo_in(Some(&applied.id), &data))
            .expect_err("the target changed");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read_to_string(&target).unwrap(), "url = \"newer\"\n");
        assert_eq!(journal_in(&data).len(), 1, "the recovery entry is kept");
        assert!(Path::new(&applied.backup).is_file(), "the backup is kept");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A journal line without the presence flag is a legacy text entry: undo
    /// writes the empty backup back and keeps the file.
    #[test]
    fn undo_creation_guard_keeps_legacy_text_entries() {
        let dir = scratch("creation-legacy");
        let target = dir.join("config.toml");
        let data = dir.join("data");
        let backup_dir = data.join("backups/legacy");
        fs::create_dir_all(&backup_dir).unwrap();
        let backup = backup_dir.join("config.toml");
        fs::write(&backup, "").unwrap();
        fs::write(&target, "url = \"x\"\n").unwrap();
        let line = format!(
            "{{\"id\":\"legacy\",\"at\":\"1\",\"target\":{},\"backup\":{},\"op\":\"config.set\",\"kind\":\"text\",\"expected\":{}}}\n",
            serde_json::to_string(&target.display().to_string()).unwrap(),
            serde_json::to_string(&backup.display().to_string()).unwrap(),
            serde_json::to_string(&fingerprint("url = \"x\"\n")).unwrap(),
        );
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("journal.jsonl"), line).unwrap();

        assert_eq!(
            paths::with_home(&dir, || undo_in(Some("legacy"), &data)).unwrap(),
            1
        );
        assert!(target.exists(), "legacy undo still restores an empty file");
        assert_eq!(fs::read_to_string(&target).unwrap(), "");
        assert!(journal_in(&data).is_empty());
        assert!(!backup_dir.exists(), "the spent backup is removed");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A deleted backup refuses the creation undo and retains the entry.
    #[test]
    fn undo_creation_guard_refuses_a_deleted_backup() {
        let dir = scratch("creation-backup");
        let target = dir.join("config.toml");
        let data = dir.join("data");
        let applied = paths::with_home(&dir, || {
            apply_in(&Plan::create(&target, "url = \"x\"\n", "config.set"), &data).unwrap()
        });
        fs::remove_file(&applied.backup).unwrap();

        let error = paths::with_home(&dir, || undo_in(Some(&applied.id), &data))
            .expect_err("a missing backup refuses");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read_to_string(&target).unwrap(), "url = \"x\"\n");
        assert_eq!(journal_in(&data).len(), 1);
        assert!(Path::new(&applied.backup).parent().unwrap().exists());

        let _ = fs::remove_dir_all(&dir);
    }

    /// A symlink swapped in for the created file is never removed.
    #[cfg(unix)]
    #[test]
    fn undo_creation_guard_refuses_a_link_substitution() {
        let dir = scratch("creation-link");
        let target = dir.join("config.toml");
        let other = dir.join("other.toml");
        let data = dir.join("data");
        let applied = paths::with_home(&dir, || {
            apply_in(&Plan::create(&target, "url = \"x\"\n", "config.set"), &data).unwrap()
        });
        fs::remove_file(&target).unwrap();
        fs::write(&other, "keep\n").unwrap();
        std::os::unix::fs::symlink(&other, &target).unwrap();

        let error = paths::with_home(&dir, || undo_in(Some(&applied.id), &data))
            .expect_err("a symlink refuses");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(fs::symlink_metadata(&target)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(&other).unwrap(), "keep\n");
        assert_eq!(journal_in(&data).len(), 1);
        assert!(Path::new(&applied.backup).is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    /// An interrupted undo that already removed the target is finished on the
    /// next attempt: the entry is consumed and the backup removed.
    #[test]
    fn undo_creation_guard_retries_after_interrupted_cleanup() {
        let dir = scratch("creation-retry");
        let target = dir.join("config.toml");
        let data = dir.join("data");
        let applied = paths::with_home(&dir, || {
            apply_in(&Plan::create(&target, "url = \"x\"\n", "config.set"), &data).unwrap()
        });
        let backup_dir = Path::new(&applied.backup).parent().unwrap().to_path_buf();
        fs::remove_file(&target).unwrap();

        assert_eq!(
            paths::with_home(&dir, || undo_in(Some(&applied.id), &data)).unwrap(),
            1
        );
        assert!(!target.exists());
        assert!(journal_in(&data).is_empty());
        assert!(!backup_dir.exists(), "the spent backup is removed");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A file edited after the preview is not overwritten by the old plan.
    #[test]
    fn an_apply_refuses_bytes_changed_after_the_preview() {
        let dir = scratch("stale");
        let target = dir.join("config.json");
        fs::write(&target, "0\n").unwrap();
        let data = dir.join("data");
        let plan = Plan::new(&target, "0\n", "1\n", "mcp.enable");
        fs::write(&target, "vendor\n").unwrap();

        let error = apply_in(&plan, &data).expect_err("the plan is stale");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read_to_string(&target).unwrap(), "vendor\n");
        assert!(journal_in(&data).is_empty(), "no entry for a refused apply");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A journal that cannot be written stops the edit before the target moves.
    #[cfg(unix)]
    #[test]
    fn a_journal_failure_leaves_the_target_untouched() {
        let dir = scratch("journal-full");
        let target = dir.join("config.json");
        fs::write(&target, "0\n").unwrap();
        let data = dir.join("data");
        // The data directory is now chmodded private on every write, so a
        // read-only directory no longer fails. A directory where the journal
        // file belongs does: opening it for append cannot succeed.
        fs::create_dir_all(data.join("journal.jsonl")).unwrap();

        let result = apply_in(&Plan::new(&target, "0\n", "1\n", "mcp.enable"), &data);

        assert!(result.is_err(), "the journal write failed");
        assert_eq!(fs::read_to_string(&target).unwrap(), "0\n");

        let _ = fs::remove_dir_all(&dir);
    }

    fn moved_entry(id: &str, target: &Path, backup: &Path) -> JournalEntry {
        JournalEntry {
            id: id.into(),
            at: now_epoch_secs(),
            target: target.display().to_string(),
            backup: backup.display().to_string(),
            op: "skill.delete".into(),
            kind: EntryKind::Moved,
            expected: None,
            created: None,
            state: EntryState::Done,
        }
    }

    /// A failed removal puts every moved path back and then drops the backup.
    #[test]
    fn rollback_drops_the_backup_when_every_restore_succeeds() {
        let dir = scratch("rollback-ok");
        let data = dir.join("data");
        let backup_dir = data.join("backups/one");
        fs::create_dir_all(&backup_dir).unwrap();
        let backup = backup_dir.join("0-file.txt");
        fs::write(&backup, "kept\n").unwrap();
        let target = dir.join("file.txt");
        fs::write(&target, "current\n").unwrap();
        let entry = moved_entry("one", &target, &backup);
        append_journal_in(&data, &entry).unwrap();

        let cause = io::Error::new(io::ErrorKind::InvalidData, "the move failed");
        let error = rollback_moves(&[&entry], &data, "one", &backup_dir, cause);

        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(error.to_string(), "the move failed");
        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            "kept\n",
            "the file is back"
        );
        assert!(
            journal_in(&data).iter().all(|entry| entry.id != "one"),
            "the journal line is consumed"
        );
        assert!(!backup_dir.exists(), "the backup is dropped");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A restore that fails keeps the backup and its journal line: deleting
    /// them would make the loss permanent.
    #[test]
    fn rollback_keeps_the_backup_when_a_restore_fails() {
        let dir = scratch("rollback-fail");
        let data = dir.join("data");
        let backup_dir = data.join("backups/one");
        fs::create_dir_all(&backup_dir).unwrap();
        let backup = backup_dir.join("0-file.txt");
        fs::write(&backup, "kept\n").unwrap();
        // Neither rename nor its copy fallback can create the missing parents.
        let target = dir.join("missing/deep/file.txt");
        let entry = moved_entry("one", &target, &backup);
        append_journal_in(&data, &entry).unwrap();

        let cause = io::Error::new(io::ErrorKind::InvalidData, "the move failed");
        let error = rollback_moves(&[&entry], &data, "one", &backup_dir, cause);

        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(
            error
                .to_string()
                .contains(&backup_dir.display().to_string()),
            "the error names where the backup was kept: {error}"
        );
        assert!(
            journal_in(&data).iter().any(|entry| entry.id == "one"),
            "the journal line is kept"
        );
        assert_eq!(
            fs::read_to_string(&backup).unwrap(),
            "kept\n",
            "the backup is kept"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// The lock is what serialises applies: a second apply cannot finish while
    /// the first holds the journal.
    #[test]
    fn a_held_journal_lock_keeps_a_second_apply_waiting() {
        let dir = scratch("lock-held");
        let data = dir.join("data");
        let first = dir.join("first.json");
        let second = dir.join("second.json");
        fs::write(&first, "0\n").unwrap();
        fs::write(&second, "0\n").unwrap();
        apply_in(&Plan::new(&first, "0\n", "1\n", "mcp.enable"), &data).unwrap();

        let held = lock_journal(&data).unwrap();
        let (done, finished) = std::sync::mpsc::channel();
        let worker = std::thread::spawn({
            let data = data.clone();
            let second = second.clone();
            move || {
                let result = apply_in(&Plan::new(&second, "0\n", "1\n", "mcp.disable"), &data);
                done.send(result.map(|_| ())).unwrap();
            }
        });
        assert!(
            finished.recv_timeout(Duration::from_millis(100)).is_err(),
            "the second apply cannot finish while the lock is held"
        );
        drop(held);
        finished
            .recv_timeout(Duration::from_secs(5))
            .expect("the second apply finishes once the lock is free")
            .expect("the second apply succeeded");
        worker.join().unwrap();

        assert_eq!(fs::read_to_string(&first).unwrap(), "1\n");
        assert_eq!(fs::read_to_string(&second).unwrap(), "1\n");
        let entries = journal_in(&data);
        assert_eq!(entries.len(), 2, "one line per apply");
        assert_ne!(entries[0].id, entries[1].id, "each apply has its own id");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A lock left by a killed process is cleared after five minutes.
    #[test]
    fn a_stale_journal_lock_is_recovered() {
        let dir = scratch("lock-stale");
        let data = dir.join("data");
        fs::create_dir_all(&data).unwrap();
        let path = data.join(".journal.lock");
        fs::write(&path, "stale\n").unwrap();
        let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
        let old = SystemTime::now() - Duration::from_secs(600);
        file.set_times(fs::FileTimes::new().set_modified(old))
            .unwrap();

        let held = lock_journal(&data).expect("a ten-minute-old lock is stale");
        assert!(path.exists(), "the recovered lock is held");
        drop(held);
        assert!(!path.exists(), "the lock is released");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn diff_marks_added_line() {
        let d = diff_lines("a\nb\n", "a\nb\nc\n");
        assert_eq!(d.iter().filter(|l| l.kind == DiffKind::Add).count(), 1);
        assert_eq!(d.iter().filter(|l| l.kind == DiffKind::Remove).count(), 0);
    }

    #[test]
    fn a_change_deep_in_a_file_keeps_only_its_hunk() {
        let before: String = (0..200).map(|i| format!("line {i}\n")).collect();
        let after = before.replace("line 100", "line 100 changed");
        let plan = Plan::new("/tmp/x", &before, &after, "test");
        let diff = plan.diff();
        assert!(diff.len() < 12, "{}", diff.len());
        assert_eq!(
            diff.iter().filter(|l| l.kind == DiffKind::Remove).count(),
            1
        );
        assert_eq!(diff.iter().filter(|l| l.kind == DiffKind::Skip).count(), 2);
    }

    #[test]
    fn diff_marks_removed_line() {
        let d = diff_lines("a\nb\n", "a\n");
        assert_eq!(d.iter().filter(|l| l.kind == DiffKind::Remove).count(), 1);
    }

    #[test]
    fn redacted_diff_hides_a_token_in_context() {
        let before = "{\n  \"Authorization\": \"Bearer ctx7sk-secret-value-1234\"\n}";
        let after =
            "{\n  \"Authorization\": \"Bearer ctx7sk-secret-value-1234\",\n  \"enabled\": false\n}";
        let plan = Plan::new("/tmp/x.json", before, after, "mcp.disable");
        let text: String = plan
            .redacted_diff()
            .iter()
            .map(|l| l.text.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!text.contains("ctx7sk-secret-value-1234"), "{text}");
        assert!(text.contains(crate::secrets::REDACTED));
    }

    /// A skill is a directory and its links are separate paths: a removal moves
    /// each one aside, journals it, and undo puts every one of them back. The
    /// diff names all of them before anything moves.
    #[cfg(unix)]
    #[test]
    fn a_removal_is_backed_up_and_undo_restores_every_path() {
        let dir = scratch("remove");
        let skill = dir.join("skills/find-skills");
        fs::create_dir_all(&skill).unwrap();
        fs::write(skill.join("SKILL.md"), "---\nname: find-skills\n---\n").unwrap();
        let link = dir.join("agents/find-skills");
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&skill, &link).unwrap();

        let plan = Plan::remove(&skill, vec![link.clone(), skill.clone()], "skill.delete");
        let diff = plan.redacted_diff();
        assert_eq!(diff.len(), 2, "both paths are in the preview");
        assert!(diff.iter().all(|line| line.kind == DiffKind::Remove));
        assert!(diff.iter().any(|line| line.text.contains("find-skills")));

        let data = dir.join("data");
        let applied = apply_in(&plan, &data).unwrap();
        assert!(!paths::exists(&skill), "the directory is gone");
        assert!(!paths::exists(&link), "the link is gone");
        assert!(Path::new(&applied.backup).join("1-find-skills").is_dir());

        let journal = journal_in(&data);
        assert_eq!(journal.len(), 2, "one entry per removed path");
        assert!(journal.iter().all(|entry| entry.kind == EntryKind::Moved));

        assert_eq!(undo_in(Some(&applied.id), &data).unwrap(), 2);
        assert!(skill.join("SKILL.md").is_file(), "the tree is back");
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink(),
            "the link is a link again"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// One missing path refuses the plan before any file moves, so a removal is
    /// all of it or none of it.
    #[test]
    fn a_removal_with_a_missing_path_changes_nothing() {
        let dir = scratch("remove-missing");
        let skill = dir.join("skills/find-skills");
        fs::create_dir_all(skill.join("nested")).unwrap();
        fs::write(skill.join("SKILL.md"), "---\nname: find-skills\n---\n").unwrap();

        let plan = Plan::remove(
            &skill,
            vec![skill.clone(), dir.join("skills/not-there")],
            "skill.delete",
        );
        let data = dir.join("data");
        let error = apply_in(&plan, &data).expect_err("a missing path is a refusal");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(skill.join("SKILL.md").is_file(), "nothing moved");
        assert!(journal_in(&data).is_empty(), "no journal entry");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A vendor command has a pending journal line and a backup before it runs,
    /// and a finished line after it succeeds.
    #[test]
    fn a_vendor_write_is_recorded_before_it_runs() {
        let home = scratch("external");
        paths::with_home(&home, || {
            let target = home.join("config.json");
            fs::write(&target, "before\n").unwrap();

            let guard = begin_external(&target, "mcp.delete").unwrap();
            let pending = journal_in(&data_dir());
            assert_eq!(pending.len(), 1);
            assert_eq!(pending[0].state, EntryState::Pending);

            fs::write(&target, "after\n").unwrap();
            let applied = guard.commit().unwrap();
            assert_eq!(journal_in(&data_dir())[0].state, EntryState::Done);

            assert_eq!(undo_in(Some(&applied.id), &data_dir()).unwrap(), 1);
            assert_eq!(fs::read_to_string(&target).unwrap(), "before\n");
        });
        let _ = fs::remove_dir_all(&home);
    }

    /// A failed vendor run is put back, and its pending line goes away.
    #[test]
    fn a_failed_vendor_write_is_rolled_back() {
        let home = scratch("external-fail");
        paths::with_home(&home, || {
            let target = home.join("config.json");
            fs::write(&target, "before\n").unwrap();

            let guard = begin_external(&target, "mcp.delete").unwrap();
            fs::write(&target, "half\n").unwrap();
            guard.rollback().unwrap();

            assert_eq!(fs::read_to_string(&target).unwrap(), "before\n");
            assert!(journal_in(&data_dir()).is_empty());
        });
        let _ = fs::remove_dir_all(&home);
    }
}
