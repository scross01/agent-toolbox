//! Reversible writes: dry-run diff, timestamped backup, atomic replace, undo.
//!
//! Order is fixed and there is no fast path. Nothing in this module is reachable
//! without producing a diff first.

use crate::paths;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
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

pub struct Plan {
    pub target: PathBuf,
    pub before: String,
    pub after: String,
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
            before: before.into(),
            after: after.into(),
            op: op.to_string(),
        }
    }

    /// Hunks only: three lines of context around each change. A whole-file
    /// context is unusable in a sheet and prints configuration unrelated to the
    /// edit.
    pub(crate) fn diff(&self) -> Vec<DiffLine> {
        trim_context(diff_lines(&self.before, &self.after), 3)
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
        self.before == self.after
    }
}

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
    let id = format!("{}-{}", now_epoch_ms(), std::process::id());
    let dir = data_dir.join("backups").join(&id);
    fs::create_dir_all(&dir)?;

    let file_name = plan
        .target
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "config".into());
    let backup = dir.join(&file_name);
    fs::write(&backup, &plan.before)?;

    if let Err(error) = atomic_write(&plan.target, &plan.after) {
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
    };
    append_journal_in(data_dir, &entry)?;

    Ok(Applied {
        id,
        target: plan.target.display().to_string(),
        backup: backup.display().to_string(),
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

/// Restore the newest entry for a target, or the entry with a given id.
pub fn undo(matches: Option<&str>) -> io::Result<usize> {
    undo_in(matches, &data_dir())
}

pub fn undo_in(matches: Option<&str>, data_dir: &Path) -> io::Result<usize> {
    let entries = journal_in(data_dir);
    let mut reverted = 0;
    for entry in entries.iter().rev() {
        let hit = match matches {
            Some(id) => entry.id == id,
            None => true,
        };
        if !hit {
            continue;
        }
        let backup = Path::new(&entry.backup);
        if backup.is_file() {
            let content = fs::read_to_string(backup)?;
            atomic_write(Path::new(&entry.target), &content)?;
            reverted += 1;
        }
        if matches.is_some() {
            break;
        }
    }
    Ok(reverted)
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
    let tmp = parent.join(format!(
        ".{name}.{}-{}.atb-tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&tmp, content)?;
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
}
