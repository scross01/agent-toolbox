//! Findings grouped by concern, in text, JSON or SARIF, and the ignore toggle.
//!
//! Concern and severity are read from the core snapshot; this file only groups
//! and prints. An ignore is user intent persisted by the core: the row keeps
//! its severity and stays in `--json`, while the counters and the exit code
//! leave it out.

use crate::out::*;
use crate::sarif;
use atb_core::edit;
use atb_core::ignore::{self, IgnoreRequest};
use atb_core::model::{Concern, Finding, Snapshot};
use atb_core::paths;
use atb_core::scan;

pub(crate) fn run(
    ignored: bool,
    ignore: Option<String>,
    unignore: Option<String>,
    sarif: bool,
    json: bool,
    p: &Paint,
) -> i32 {
    // Unused-agent notes need usage, so doctor reads it with the scan,
    // overlapped with the file readers instead of paid before them.
    let snap = scan::scan_with_usage_live();

    // The flags act on the whole finding set, so they run before any empty-list
    // return: an all-ignored scan must still be listable and un-ignorable.
    if let Some(id) = ignore {
        return ignore_one(&snap, &id, json, p);
    }
    if let Some(id) = unignore {
        return unignore_one(&id, json, p);
    }

    // `--json` is global, so both formats can be asked for at once. SARIF wins:
    // it is the more specific flag, and the one a CI pipeline names explicitly.
    if sarif {
        emit_json(&sarif::report(&snap));
        return snap.exit_code();
    }

    if json {
        emit_json(&serde_json::json!({
            "findings": snap.findings,
            "summary": {
                "total": snap.findings.len(),
                "active": snap.counters.findings,
                "ignored": snap.counters.ignored,
                "broken": snap.counters.broken,
                "credentials": snap.counters.credentials,
                "attention": snap.counters.attention,
                "notes": snap.counters.notes,
                "exit": snap.exit_code(),
            }
        }));
        return snap.exit_code();
    }

    if !ignored && snap.counters.findings == 0 {
        if snap.counters.ignored > 0 {
            println!(
                "{}",
                p.ok(&format!(
                    "● no active findings · {} ignored",
                    snap.counters.ignored
                ))
            );
        } else {
            println!("{}", p.ok("● no findings"));
        }
        return 0;
    }

    let mut listed = 0usize;
    for (concern, heading) in [
        (Concern::Broken, "Broken"),
        (Concern::Credentials, "Credentials"),
        (Concern::Attention, "Attention"),
        (Concern::Note, "Note"),
    ] {
        let group: Vec<&Finding> = snap
            .findings
            .iter()
            .filter(|f| f.ignored == ignored)
            .filter(|f| f.concern == concern)
            .collect();
        if group.is_empty() {
            continue;
        }
        listed += group.len();
        println!("{}\n", p.bold(&format!("{heading} · {}", group.len())));
        for f in group {
            let ignored_word = if f.ignored {
                format!(" {}", p.dim("ignored"))
            } else {
                String::new()
            };
            println!(
                "{} {}{}",
                severity_mark(f.severity, p),
                p.bold(&f.title),
                ignored_word
            );
            println!("   {}", p.dim(&f.detail));
            println!(
                "   {}",
                p.dim(&format!(
                    "{}{}",
                    f.evidence.file,
                    f.evidence.line.map(|l| format!(":{l}")).unwrap_or_default()
                ))
            );
            if let Some(label) = edit::app_database_label(&f.evidence.file) {
                println!(
                    "   {} {}",
                    p.amber("app database"),
                    p.dim(&format!("· change this server inside {label}"))
                );
            }
            if let Some(r) = &f.remediation {
                println!("   {}", p.ok(&format!("$ {r}")));
            }
            println!();
        }
    }

    if ignored {
        // The store keeps entries whose finding is gone, so the Ignored view is
        // where a stale mark is still reachable and can be removed.
        let ids: std::collections::HashSet<&str> =
            snap.findings.iter().map(|f| f.id.as_str()).collect();
        for entry in snap
            .ignored_findings
            .iter()
            .filter(|entry| !ids.contains(entry.id.as_str()))
        {
            println!(
                "{}  {} ({}, no longer in this scan)",
                sanitized(&entry.id),
                sanitized(&entry.title),
                sanitized(&entry.file)
            );
        }
        if listed == 0 && snap.ignored_findings.is_empty() {
            println!("{}", p.ok("● nothing ignored"));
        }
    } else if snap.counters.ignored > 0 {
        println!(
            "{}",
            p.dim(&format!(
                "{} ignored · atb doctor --ignored",
                snap.counters.ignored
            ))
        );
    }

    snap.exit_code()
}

/// Mark one finding ignored. The id is looked up in the whole set, ignored
/// included, so a second toggle of the same row finds it.
fn ignore_one(snap: &Snapshot, id: &str, json: bool, p: &Paint) -> i32 {
    let Some(finding) = snap.findings.iter().find(|finding| finding.id == id) else {
        eprintln!(
            "atb: no finding with id {}; atb doctor --json lists the ids",
            sanitized(id)
        );
        return 3;
    };
    let request = IgnoreRequest {
        id: id.to_string(),
        ignored: true,
        title: finding.title.clone(),
        file: finding.evidence.file.clone(),
    };
    match ignore::set(&request) {
        Ok(entries) => {
            if json {
                emit_json(&entries);
            } else {
                println!(
                    "{}",
                    p.ok(&format!(
                        "● ignored {id} · {} ignored in {}",
                        entries.len(),
                        paths::display(&ignore::path())
                    ))
                );
            }
            0
        }
        Err(error) => {
            eprintln!("atb: {}", sanitized(&error.to_string()));
            3
        }
    }
}

/// Remove one finding's mark. An id that is not in the store is already in the
/// wanted state, so it is not an error.
fn unignore_one(id: &str, json: bool, p: &Paint) -> i32 {
    let entries = match ignore::load() {
        Ok(entries) => entries,
        Err(error) => {
            eprintln!("atb: {}", sanitized(&error.to_string()));
            return 3;
        }
    };
    let Some(entry) = entries.iter().find(|entry| entry.id == id) else {
        if json {
            emit_json(&entries);
        } else {
            println!("{}", p.ok(&format!("● nothing to un-ignore · {id}")));
        }
        return 0;
    };
    let request = IgnoreRequest {
        id: id.to_string(),
        ignored: false,
        title: entry.title.clone(),
        file: entry.file.clone(),
    };
    match ignore::set(&request) {
        Ok(entries) => {
            if json {
                emit_json(&entries);
            } else {
                println!(
                    "{}",
                    p.ok(&format!("● un-ignored {id} · {} ignored", entries.len()))
                );
            }
            0
        }
        Err(error) => {
            eprintln!("atb: {}", sanitized(&error.to_string()));
            3
        }
    }
}
