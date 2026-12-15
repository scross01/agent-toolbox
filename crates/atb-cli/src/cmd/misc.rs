//! Snapshot, undo and journal: the files the write pipeline leaves behind.

use crate::out::*;
use atb_core::{scan, write};
use std::path::PathBuf;

pub(crate) fn snapshot(out: Option<PathBuf>) -> i32 {
    // The same snapshot the window and the server hand the interface, so
    // `--out` writes a file the static build can read without losing usage.
    let snap = scan::scan_with_usage(atb_core::usage::fetch());
    let text = match serde_json::to_string_pretty(&snap) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("atb: cannot serialize the snapshot: {error}");
            return 3;
        }
    };
    match out {
        Some(path) => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match write_export(&path, &text) {
                Ok(_) => {
                    eprintln!("atb: wrote {}", path.display());
                    0
                }
                Err(e) => {
                    eprintln!("atb: {e}");
                    3
                }
            }
        }
        None => {
            println!("{text}");
            0
        }
    }
}

/// Write the snapshot export private to the user, like every other state file.
/// `OpenOptions::mode` only applies when the file is created, so an export that
/// already exists is narrowed explicitly rather than left at the umask default.
fn write_export(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // An existing export may predate this rule: narrow it too.
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(text.as_bytes())
}

pub(crate) fn undo(id: Option<String>) -> i32 {
    match write::undo(id.as_deref()) {
        Ok(0) => {
            eprintln!("atb: nothing to undo");
            1
        }
        Ok(n) => {
            println!("restored {n} file(s)");
            0
        }
        Err(e) => {
            eprintln!("atb: {e}");
            3
        }
    }
}

pub(crate) fn journal(json: bool) -> i32 {
    let entries = match write::journal_checked() {
        Ok(entries) => entries,
        Err(error) => {
            eprintln!("atb: cannot read the journal: {error}");
            return 1;
        }
    };
    if json {
        emit_json(&entries);
        return 0;
    }
    if entries.is_empty() {
        println!("no writes recorded");
        return 0;
    }
    for e in entries {
        println!(
            "{}  {}  {}",
            one_line(&e.id),
            one_line(&e.op),
            one_line(&e.target)
        );
    }
    0
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn the_export_is_private_and_stays_private() {
        use super::write_export;
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("atb-misc-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("snapshot.json");
        let mode = || std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;

        write_export(&path, "{}").unwrap();
        assert_eq!(mode(), 0o600, "a new export is private");

        write_export(&path, "{\"second\":true}").unwrap();
        assert_eq!(mode(), 0o600, "a rewrite does not widen it");

        // An export written before this rule may sit at the umask default.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_export(&path, "{\"third\":true}").unwrap();
        assert_eq!(mode(), 0o600, "an existing export is narrowed");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"third\":true}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
