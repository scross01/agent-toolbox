//! The user's ignore list, at `~/.config/agent-toolbox/ignored.toml`.
//!
//! An ignore is user intent, not a severity: the finding keeps its severity and
//! its row, and only leaves the active counters and the exit code. It is kept in
//! its own file rather than in the scan so it survives a rescan, and rather than
//! in `config.toml` so a bad entry cannot make the settings unreadable.
//!
//! A malformed store suppresses nothing: a file that does not parse is reported
//! as an unreadable probe and every finding stays active. A write request then
//! refuses that file instead of replacing the user's (possibly hand-edited)
//! bytes. Writes go through the same [`Plan`]/[`write::apply_in`] path as every
//! other setting, so an ignore has a backup and an undo entry.
//!
//! The file is a list of tables:
//!
//! ```toml
//! [[ignored]]
//! id = "F-1a2b3c02"
//! title = "skill `tabletop` has diverged across agents"
//! file = "~/.agents/skills/tabletop"
//! ```
//!
//! Only display strings are kept: the id, the finding's composed title and its
//! evidence path. Never a detail line, a snippet, env, headers or a credential.

use crate::model::{Finding, IgnoredFinding};
use crate::paths;
use crate::write::{self, Plan};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const FILE: &str = "ignored.toml";

pub fn path() -> PathBuf {
    crate::config::dir().join(FILE)
}

/// One toggle from a shell: the entry to save and the state wanted. The id is
/// the finding's stable one, so a rescan keeps matching it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IgnoreRequest {
    pub id: String,
    pub ignored: bool,
    /// Saved with a new entry so the Ignored view can name it later.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub file: String,
}

pub fn load() -> Result<Vec<IgnoredFinding>, String> {
    load_from(&path())
}

/// Read the store. A missing file is an empty list; anything unreadable or
/// unparseable is an error the scan turns into an unreadable probe.
pub fn load_from(file: &Path) -> Result<Vec<IgnoredFinding>, String> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("cannot read {}: {error}", paths::display(file))),
    };
    let doc = text
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| format!("{} does not parse as TOML: {error}", paths::display(file)))?;

    let mut entries = Vec::new();
    match doc.get("ignored") {
        // No key is the empty store: the write path removes the key when the
        // last entry goes.
        None => return Ok(entries),
        Some(item) => {
            // A present-but-wrong shape is not an empty list. Treating it as one
            // would silently suppress nothing while the file looked populated.
            let Some(tables) = item.as_array_of_tables() else {
                return Err(format!(
                    "{}: `ignored` must be an array of tables ([[ignored]])",
                    paths::display(file)
                ));
            };
            for table in tables.iter() {
                // A table with no id names nothing: skipping it is the only
                // honest reading, and it stays in the file for the user to fix.
                let Some(id) = table.get("id").and_then(|item| item.as_str()) else {
                    continue;
                };
                entries.push(IgnoredFinding {
                    id: id.to_string(),
                    title: table
                        .get("title")
                        .and_then(|item| item.as_str())
                        .unwrap_or(id)
                        .to_string(),
                    file: table
                        .get("file")
                        .and_then(|item| item.as_str())
                        .unwrap_or("")
                        .to_string(),
                });
            }
        }
    }
    Ok(entries)
}

/// Mark every finding the store names. Applied after `findings::finalize`, so
/// it keys on the stable id.
pub fn apply(findings: &mut [Finding], entries: &[IgnoredFinding]) {
    for finding in findings.iter_mut() {
        finding.ignored = entries.iter().any(|entry| entry.id == finding.id);
    }
}

pub fn set(request: &IgnoreRequest) -> Result<Vec<IgnoredFinding>, crate::error::CoreError> {
    set_in(request, &path(), &write::data_dir()).map_err(crate::error::CoreError::Refused)
}

/// The toggle itself, with the store and the data directory handed in so a test
/// stays in a scratch folder. The journal and backups go to `data_dir`, never
/// beside the store.
pub fn set_in(
    request: &IgnoreRequest,
    file: &Path,
    data_dir: &Path,
) -> Result<Vec<IgnoredFinding>, String> {
    // Load first: a store that does not parse is refused, never overwritten.
    let mut entries = load_from(file)?;
    if request.ignored {
        if !entries.iter().any(|entry| entry.id == request.id) {
            entries.push(IgnoredFinding {
                id: request.id.clone(),
                title: if request.title.is_empty() {
                    request.id.clone()
                } else {
                    request.title.clone()
                },
                file: request.file.clone(),
            });
        }
    } else {
        let before = entries.len();
        entries.retain(|entry| entry.id != request.id);
        if entries.len() == before {
            return Ok(entries);
        }
    }
    write_entries(file, &entries, data_dir)?;
    Ok(entries)
}

/// Replace only the `ignored` key, so a hand comment elsewhere in the file
/// survives. An empty list removes the key rather than leaving `ignored = []`.
fn write_entries(file: &Path, entries: &[IgnoredFinding], data_dir: &Path) -> Result<(), String> {
    let (existing, created) = match fs::read_to_string(file) {
        Ok(text) => (text, false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (String::new(), true),
        Err(error) => return Err(format!("cannot read {}: {error}", paths::display(file))),
    };
    let mut doc = existing
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| format!("{} does not parse as TOML: {error}", paths::display(file)))?;

    if entries.is_empty() {
        doc.remove("ignored");
    } else {
        let mut array = toml_edit::ArrayOfTables::new();
        for entry in entries {
            let mut table = toml_edit::Table::new();
            table["id"] = toml_edit::value(entry.id.clone());
            table["title"] = toml_edit::value(entry.title.clone());
            table["file"] = toml_edit::value(entry.file.clone());
            array.push(table);
        }
        doc.insert("ignored", toml_edit::Item::ArrayOfTables(array));
    }

    let target = paths::resolve_target(file);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", paths::display(parent)))?;
    }
    let plan = if created {
        Plan::create(target, doc.to_string(), "finding.ignore")
    } else {
        Plan::new(target, existing, doc.to_string(), "finding.ignore")
    };
    if plan.is_noop() {
        return Ok(());
    }
    write::apply_owned_in(&plan, data_dir)
        .map(|_applied| ())
        .map_err(|error| format!("cannot write {}: {error}", paths::display(&plan.target)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("atb-ignore-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn request(ignored: bool) -> IgnoreRequest {
        IgnoreRequest {
            id: "F-1a2b3c02".into(),
            ignored,
            title: "skill `tabletop` has diverged across agents".into(),
            file: "~/.agents/skills/tabletop".into(),
        }
    }

    #[test]
    fn an_ignore_round_trips_through_the_store() {
        let dir = scratch("roundtrip");
        let file = dir.join("ignored.toml");
        let data = dir.join("data");

        // The write now runs the $HOME ownership check: this test's scratch
        // directory stands in for the home.
        crate::paths::with_home(&dir, || {
            set_in(&request(true), &file, &data).unwrap();
            assert_eq!(
                load_from(&file).unwrap(),
                vec![IgnoredFinding {
                    id: "F-1a2b3c02".into(),
                    title: "skill `tabletop` has diverged across agents".into(),
                    file: "~/.agents/skills/tabletop".into(),
                }]
            );

            set_in(&request(false), &file, &data).unwrap();
            assert!(load_from(&file).unwrap().is_empty());
        });

        let _ = fs::remove_dir_all(&dir);
    }

    /// The first ignore on a machine where `~/.config/agent-toolbox` has never
    /// existed must create it, not report the store as outside the home.
    #[test]
    fn a_first_ignore_creates_the_config_directory() {
        let dir = scratch("first-write");
        let file = dir.join(".config/agent-toolbox/ignored.toml");
        let data = dir.join("data");
        assert!(
            !file.parent().unwrap().exists(),
            "the directory starts absent"
        );

        // The store lives inside the scratch home: a store elsewhere would pass
        // the ownership check for the wrong reason.
        crate::paths::with_home(&dir, || {
            set_in(&request(true), &file, &data).unwrap();
            assert!(file.exists());
            assert_eq!(
                load_from(&file).unwrap(),
                vec![IgnoredFinding {
                    id: "F-1a2b3c02".into(),
                    title: "skill `tabletop` has diverged across agents".into(),
                    file: "~/.agents/skills/tabletop".into(),
                }]
            );

            let mut second = request(true);
            second.id = "F-2".into();
            second.title = "two".into();
            second.file = "~/.y".into();
            set_in(&second, &file, &data).unwrap();
            assert_eq!(load_from(&file).unwrap().len(), 2);
        });

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_malformed_store_is_refused_not_overwritten() {
        let dir = scratch("malformed");
        let file = dir.join("ignored.toml");
        let data = dir.join("data");
        fs::write(&file, "[[ignored\n").unwrap();

        assert!(load_from(&file).is_err());
        assert!(set_in(&request(true), &file, &data).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "[[ignored\n");

        let _ = fs::remove_dir_all(&dir);
    }

    /// A present `ignored` key of the wrong shape is not an empty list: it is
    /// refused and named, and a write never replaces the user's bytes.
    #[test]
    fn a_wrongly_shaped_store_is_refused_not_overwritten() {
        let dir = scratch("wrong-shape");
        let file = dir.join("ignored.toml");
        let data = dir.join("data");
        fs::write(&file, "ignored = [\"F-1\"]\n").unwrap();

        let error = load_from(&file).expect_err("a list of strings is not a table list");
        assert!(error.contains("array of tables"), "{error}");
        assert!(set_in(&request(true), &file, &data).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "ignored = [\"F-1\"]\n");

        let _ = fs::remove_dir_all(&dir);
    }

    /// The store is a write like any other: a backup, one journal line and an
    /// undo that restores the seeded bytes exactly.
    #[test]
    fn a_write_is_journaled_and_undoable() {
        let dir = scratch("journal");
        let file = dir.join("ignored.toml");
        let data = dir.join("data");
        let seeded = "[[ignored]]\nid = \"F-1\"\ntitle = \"one\"\nfile = \"\"\n";
        fs::write(&file, seeded).unwrap();

        let mut second = request(true);
        second.id = "F-2".into();
        second.title = "two".into();
        second.file = "~/.y".into();
        crate::paths::with_home(&dir, || {
            set_in(&second, &file, &data).unwrap();

            assert_eq!(load_from(&file).unwrap().len(), 2);
            assert_eq!(write::journal_in(&data).len(), 1);
            assert_eq!(write::undo_in(None, &data).unwrap(), 1);
            assert_eq!(fs::read_to_string(&file).unwrap(), seeded);
        });

        let _ = fs::remove_dir_all(&dir);
    }

    /// The first ignore creates the store. Undo restores absence, not an
    /// empty file, because absence and an empty store are discovered differently.
    #[test]
    fn undo_creation_removes_an_ignore_file_it_created() {
        let dir = scratch("undo-create");
        let file = dir.join("ignored.toml");
        let data = dir.join("data");
        assert!(!file.exists());

        crate::paths::with_home(&dir, || {
            set_in(&request(true), &file, &data).unwrap();
            assert!(file.is_file());
            assert_eq!(write::undo_in(None, &data).unwrap(), 1);
            assert!(!file.exists(), "undo restores absence");
            assert!(write::journal_in(&data).is_empty());
        });

        let _ = fs::remove_dir_all(&dir);
    }

    /// An existing zero-byte store is not a creation: undo restores its empty
    /// bytes and keeps the file.
    #[test]
    fn undo_creation_restores_an_existing_empty_ignore_file() {
        let dir = scratch("undo-empty");
        let file = dir.join("ignored.toml");
        let data = dir.join("data");
        fs::write(&file, "").unwrap();

        crate::paths::with_home(&dir, || {
            set_in(&request(true), &file, &data).unwrap();
            assert_eq!(write::undo_in(None, &data).unwrap(), 1);
            assert!(file.exists(), "an existing empty file stays a file");
            assert_eq!(fs::read(&file).unwrap(), b"");
        });

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn entries_without_an_id_are_skipped() {
        let dir = scratch("no-id");
        let file = dir.join("ignored.toml");
        fs::write(
            &file,
            "[[ignored]]\ntitle = \"nameless\"\n\n[[ignored]]\nid = \"F-9\"\n",
        )
        .unwrap();

        let entries = load_from(&file).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "F-9");
        assert_eq!(
            entries[0].title, "F-9",
            "a missing title falls back to the id"
        );
        assert_eq!(entries[0].file, "");

        let _ = fs::remove_dir_all(&dir);
    }
}
