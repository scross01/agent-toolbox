//! Findings grouped by severity, in text or JSON.

use crate::out::*;
use atb_core::edit;
use atb_core::model::Severity;
use atb_core::scan;

pub(crate) fn run(json: bool, p: &Paint) -> i32 {
    // Doctor is the one scan that reads usage: unused-agent notes need it.
    let snap = scan::scan_with_usage(atb_core::usage::fetch());

    if json {
        emit_json(&serde_json::json!({
            "findings": snap.findings,
            "summary": {
                "total": snap.findings.len(),
                "blockers": snap.counters.blockers,
                "attention": snap.counters.attention,
                "notes": snap.counters.notes,
                "exit": snap.exit_code(),
            }
        }));
        return snap.exit_code();
    }

    if snap.findings.is_empty() {
        println!("{}", p.ok("● no findings"));
        return 0;
    }

    for (severity, heading) in [
        (Severity::Blocker, "Blocker"),
        (Severity::Attention, "Attention"),
        (Severity::Note, "Note"),
    ] {
        let group: Vec<_> = snap
            .findings
            .iter()
            .filter(|f| f.severity == severity)
            .collect();
        if group.is_empty() {
            continue;
        }
        println!("{}\n", p.bold(&format!("{heading}s · {}", group.len())));
        for f in group {
            println!("{} {}", severity_mark(severity, p), p.bold(&f.title));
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
    snap.exit_code()
}
