//! Agents View usage over its HTTP API, with an explicit daemon start.

use crate::out::*;
use atb_core::registry;

pub(crate) fn run(start_daemon: bool, json: bool, p: &Paint) -> i32 {
    if start_daemon {
        // Explicit, never a side effect of a scan.
        match std::process::Command::new("agentsview")
            .args(["serve", "--background"])
            .status()
        {
            Ok(s) if s.success() => println!("{}", p.dim("started agentsview serve --background")),
            Ok(s) => {
                eprintln!("atb: agentsview exited {}", s.code().unwrap_or(-1));
                return 3;
            }
            Err(e) => {
                eprintln!("atb: cannot run agentsview: {e}");
                return 3;
            }
        }
    }

    // The daemon answers when it is ready, not when its parent returns.
    let usage = if start_daemon {
        wait_for_usage()
    } else {
        atb_core::usage::fetch()
    };

    if json {
        emit_json(&usage);
        return if usage.available { 0 } else { 1 };
    }

    if !usage.available {
        let cause = match usage.cause {
            Some(atb_core::model::UsageCause::NotInstalled) => "Agents View is not installed.",
            Some(atb_core::model::UsageCause::DaemonNotRunning) => {
                "Agents View is installed but its daemon is not running."
            }
            Some(atb_core::model::UsageCause::TokenRejected) => "Agents View rejected the token.",
            Some(atb_core::model::UsageCause::ApiVersionNotUnderstood) => {
                "Agents View answered with an API version this build does not understand."
            }
            Some(atb_core::model::UsageCause::Timeout) => "Agents View did not answer in time.",
            None => "Usage is unavailable.",
        };
        println!("{}", p.amber(cause));
        if let Some(path) = &usage.path {
            println!("   {}", p.dim(path));
        }
        if let Some(endpoint) = &usage.endpoint {
            println!("   {}", p.dim(endpoint));
        }
        if let Some(detail) = &usage.detail {
            println!("   {}", p.dim(detail));
        }
        if matches!(
            usage.cause,
            Some(atb_core::model::UsageCause::DaemonNotRunning)
        ) {
            println!("   {}", p.ok("$ atb usage --start-daemon"));
        }
        return 1;
    }

    let rows: Vec<Vec<String>> = registry::AGENTS
        .iter()
        .filter_map(|agent| usage.by_agent.get(agent.id).map(|entry| (agent, entry)))
        .map(|(agent, entry)| {
            vec![
                agent.name.to_string(),
                entry
                    .sessions
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "—".into()),
                entry
                    .tokens
                    .map(|t| t.to_string())
                    .unwrap_or_else(|| "—".into()),
                entry
                    .cost_usd
                    .map(|c| format!("{c:.2}"))
                    .unwrap_or_else(|| "—".into()),
            ]
        })
        .collect();
    table(&rows, &["agent", "sessions", "tokens", "cost"], p, &[]);

    // Named by Agents View but not in the registry: their usage is inside the
    // fleet total, so naming them keeps the gap between rows and total honest.
    if !usage.unmapped.is_empty() {
        let listed: Vec<String> = usage
            .unmapped
            .iter()
            .map(|harness| match (harness.sessions, harness.tokens) {
                (0, Some(tokens)) => format!("{} ({} tokens)", harness.name, tokens),
                (1, _) => format!("{} (1 session)", harness.name),
                (sessions, _) => format!("{} ({sessions} sessions)", harness.name),
            })
            .collect();
        println!(
            "{}",
            p.dim(&format!(
                "not mapped to a registry row: {}",
                listed.join(", ")
            ))
        );
    }
    if let Some(detail) = usage.sessions_detail.as_deref() {
        println!(
            "{}",
            p.dim(&format!("session counts unknown: Agents View {detail}"))
        );
    }
    0
}

/// Poll for a daemon this run just started: a fixed delay is either longer than
/// needed or shorter than the start takes.
fn wait_for_usage() -> atb_core::model::UsageState {
    const STEP: std::time::Duration = std::time::Duration::from_millis(200);
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
    let start = std::time::Instant::now();
    loop {
        let usage = atb_core::usage::fetch();
        if usage.available || start.elapsed() >= LIMIT {
            return usage;
        }
        std::thread::sleep(STEP);
    }
}
