//! Reversible writes: dry-run diff, timestamped backup, atomic replace, undo.
//!
//! Order is fixed and there is no fast path. Nothing in this module is reachable
//! without producing a diff first.

use crate::paths;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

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

fn now_epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn now_iso() -> String {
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
        }
    }

    /// A plan that removes whole paths. `target` is what the sheet names; every
    /// path in `paths` is listed in the diff and moved to the backup on apply.
    pub fn remove(target: impl AsRef<Path>, paths: Vec<PathBuf>, op: &str) -> Self {
        Self {
            target: target.as_ref().to_path_buf(),
            body: PlanBody::Remove { paths },
            op: op.to_string(),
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

#[derive(Debug)]
pub struct Applied {
    pub id: String,
    pub target: String,
    pub backup: String,
}

pub fn apply(plan: &Plan) -> io::Result<Applied> {
    apply_in(plan, &data_dir())
}

/// `apply` with an explicit data directory, so a test can keep its backup and
/// journal in a scratch folder instead of the user's `~/.agent-toolbox`.
pub fn apply_in(plan: &Plan, data_dir: &Path) -> io::Result<Applied> {
    if plan.is_noop() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "no change to apply",
        ));
    }
    match &plan.body {
        PlanBody::Text { before, after } => apply_text(plan, before, after, data_dir),
        PlanBody::Remove { paths } => apply_remove(plan, paths, data_dir),
    }
}

fn new_id() -> String {
    // The counter separates two applies in one millisecond: an id names one
    // plan, and undo restores exactly that plan.
    format!(
        "{}-{}-{}",
        now_epoch_ms(),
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

fn apply_text(plan: &Plan, before: &str, after: &str, data_dir: &Path) -> io::Result<Applied> {
    let id = new_id();
    let dir = create_backup_dir(data_dir, &id)?;

    let file_name = plan
        .target
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "config".into());
    let backup = dir.join(&file_name);
    fs::write(&backup, before)?;
    restrict(&backup, 0o600)?;

    if let Err(error) = atomic_write(&plan.target, after) {
        // The write never landed, so the backup describes nothing; do not leave
        // a folder behind that the journal cannot reach.
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }

    let entry = JournalEntry {
        id: id.clone(),
        at: now_iso(),
        target: plan.target.display().to_string(),
        backup: backup.display().to_string(),
        op: plan.op.clone(),
        kind: EntryKind::Text,
    };
    append_journal_in(data_dir, &entry)?;

    Ok(Applied {
        id,
        target: plan.target.display().to_string(),
        backup: backup.display().to_string(),
    })
}

/// Move every named path into this plan's backup folder, then journal each one.
/// A path that is missing refuses the whole plan before anything moves, so a
/// half-applied removal cannot exist. If a move fails partway, the paths moved
/// so far go back and the backup folder is dropped.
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

    let mut entries: Vec<JournalEntry> = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("item-{index}"));
        let backup = dir.join(format!("{index}-{name}"));
        if let Err(error) = move_path(path, &backup) {
            for entry in entries.iter().rev() {
                let _ = move_path(Path::new(&entry.backup), Path::new(&entry.target));
            }
            let _ = fs::remove_dir_all(&dir);
            return Err(error);
        }
        entries.push(JournalEntry {
            id: id.clone(),
            at: now_iso(),
            target: path.display().to_string(),
            backup: backup.display().to_string(),
            op: plan.op.clone(),
            kind: EntryKind::Moved,
        });
    }

    for entry in &entries {
        append_journal_in(data_dir, entry)?;
    }

    Ok(Applied {
        id,
        target: plan.target.display().to_string(),
        backup: dir.display().to_string(),
    })
}

/// Append one line and nothing else. A read-modify-write of the whole file lost
/// an entry whenever two applies overlapped; every journal write is one entry.
fn append_journal_in(data_dir: &Path, entry: &JournalEntry) -> io::Result<()> {
    fs::create_dir_all(data_dir)?;
    let mut line = serde_json::to_string(entry)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    line.push('\n');
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("journal.jsonl"))?;
    file.write_all(line.as_bytes())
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

/// Restore one plan: the newest, or the one this id names. A removal plan wrote
/// one line per path, so its id restores all of them. The consumed lines leave
/// the journal, so a second undo goes one plan further back.
pub fn undo(matches: Option<&str>) -> io::Result<usize> {
    undo_in(matches, &data_dir())
}

pub fn undo_in(matches: Option<&str>, data_dir: &Path) -> io::Result<usize> {
    let entries = journal_in(data_dir);
    let Some(newest) = entries.last() else {
        return Ok(0);
    };
    let id = matches.unwrap_or(&newest.id);
    let plan: Vec<&JournalEntry> = entries.iter().filter(|entry| entry.id == id).collect();
    if plan.is_empty() {
        return Ok(0);
    }

    let mut reverted = 0;
    for entry in &plan {
        let backup = Path::new(&entry.backup);
        match entry.kind {
            EntryKind::Text => {
                if backup.is_file() {
                    let content = fs::read_to_string(backup)?;
                    atomic_write(Path::new(&entry.target), &content)?;
                    reverted += 1;
                }
            }
            EntryKind::Moved => {
                if fs::symlink_metadata(backup).is_ok() {
                    let target = Path::new(&entry.target);
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    move_path(backup, target)?;
                    reverted += 1;
                }
            }
        }
    }

    // The plan is spent. Drop its lines so a second undo cannot replay it.
    let keep: Vec<&JournalEntry> = entries.iter().filter(|entry| entry.id != id).collect();
    rewrite_journal_in(data_dir, &keep)?;
    Ok(reverted)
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
    fs::write(&tmp, text)?;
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

/// Write beside the target, then rename over it. A symlink is refused rather
/// than followed: renaming over it would replace the user's link with a regular
/// file, and writing through it would edit a file the plan never named.
fn atomic_write(target: &Path, content: &str) -> io::Result<()> {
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
    let mode = target_mode(target);
    let tmp = parent.join(format!(
        ".{name}.{}-{}.atb-tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&tmp, content)?;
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

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("atb-write-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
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

    /// An id restores that plan alone and consumes its lines, leaving the others.
    #[test]
    fn undo_by_id_restores_and_consumes_that_plan() {
        let dir = scratch("undo-id");
        let target = dir.join("config.json");
        fs::write(&target, "0\n").unwrap();
        let data = dir.join("data");
        let first = apply_in(&Plan::new(&target, "0\n", "1\n", "mcp.enable"), &data).unwrap();
        apply_in(&Plan::new(&target, "1\n", "2\n", "mcp.disable"), &data).unwrap();

        assert_eq!(undo_in(Some(&first.id), &data).unwrap(), 1);
        assert_eq!(fs::read_to_string(&target).unwrap(), "0\n");
        let left = journal_in(&data);
        assert_eq!(left.len(), 1);
        assert_ne!(left[0].id, first.id);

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
}
