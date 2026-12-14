//! Full scan: one snapshot, a table or JSON, and the exit code the severity implies.

use crate::out::*;
use atb_core::scan;
use std::path::PathBuf;

pub(crate) fn run(out: Option<PathBuf>, json: bool, p: &Paint) -> i32 {
    let snap = scan::scan();
    if let Some(path) = out {
        // A serialization failure is an operation that did not complete. Writing
        // an empty file instead would look like a scan that found nothing.
        let text = match serde_json::to_string_pretty(&snap) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("atb: cannot serialize the scan: {error}");
                return 3;
            }
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(&path, text) {
            eprintln!("atb: cannot write {}: {e}", path.display());
            return 3;
        }
    }
    if json {
        emit_json(&snap);
        return snap.exit_code();
    }

    let c = &snap.counters;
    println!(
        "{}",
        p.bold(&format!("{} · {}", snap.host, snap.generated_at))
    );
    // `findings` is the active count; an ignored row is stated beside it so the
    // number is never silently smaller than the list in `--json`.
    let ignored = if c.ignored > 0 {
        format!(" · {} ignored", c.ignored)
    } else {
        String::new()
    };
    println!(
        "{} agents ({} installed)   {} MCP servers   {} skills   {} findings{}",
        c.agents, c.agents_installed, c.mcp_servers, c.skills, c.findings, ignored
    );
    if c.blockers + c.attention + c.notes > 0 {
        println!(
            "{} {} {}",
            p.red(&format!("✕ {}", c.blockers)),
            p.amber(&format!("⚠ {}", c.attention)),
            p.dim(&format!("○ {}", c.notes))
        );
    }
    println!(
        "{}",
        p.dim(&format!(
            "scanned in {}ms · {} probes",
            snap.duration_ms,
            snap.probes.len()
        ))
    );
    snap.exit_code()
}
