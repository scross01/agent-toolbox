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
            match std::fs::write(&path, text) {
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
    let entries = write::journal();
    if json {
        emit_json(&entries);
        return 0;
    }
    if entries.is_empty() {
        println!("no writes recorded");
        return 0;
    }
    for e in entries {
        println!("{}  {}  {}", e.id, e.op, e.target);
    }
    0
}
