//! Full scan: one snapshot, a table or JSON, and the exit code the severity implies.

use crate::out::*;
use atb_core::scan;

pub(crate) fn run(json: bool, p: &Paint) -> i32 {
    let snap = scan::scan();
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
    if c.broken + c.credentials + c.attention + c.notes > 0 {
        println!(
            "{} {} {}",
            p.red(&format!("✕ {}", c.broken + c.credentials)),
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
