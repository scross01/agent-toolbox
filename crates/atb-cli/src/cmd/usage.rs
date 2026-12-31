//! Agents View usage over its HTTP API, with an explicit daemon start.

use crate::out::*;
use atb_core::registry;

pub(crate) fn run(start_daemon: bool, json: bool, p: &Paint) -> i32 {
    if start_daemon {
        // Explicit, never a side effect of a scan. The core owns the command
        // line, so the desktop button runs exactly this.
        match atb_core::usage::start_daemon() {
            Ok(()) => println!("{}", p.dim("started agentsview serve --background")),
            Err(error) => {
                eprintln!("atb: {error}");
                return 3;
            }
        }
    }

    // An alias edited since the last run must land without a restart, as it
    // does for a scan.
    registry::reload();

    // The daemon answers when it is ready, not when its parent returns.
    let usage = if start_daemon {
        atb_core::usage::fetch_when_ready()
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

    let tables = registry::tables();
    let rows = usage_rows(tables.agents(), &usage);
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

/// One table row per agent in `agents` that the daemon reported usage for, in
/// the table's order. Callers pass the merged registry, so an overlay agent
/// gets a row exactly like a built-in one.
fn usage_rows(
    agents: &[registry::Harness],
    usage: &atb_core::model::UsageState,
) -> Vec<Vec<String>> {
    agents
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
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use atb_core::model::{AgentKind, AgentUsage, UsageState};
    use std::collections::BTreeMap;

    fn agent(id: &'static str, name: &'static str) -> registry::Harness {
        registry::Harness {
            id,
            name,
            kind: AgentKind::Cli,
            bins: &[],
            roots: &[],
            app: "",
            linux_app: "",
            discontinued: false,
            roles: &[atb_core::model::AgentRole::Harness],
            hosts: &[],
            host_sources: &[],
            desktop_roots: &[],
            vendor_mcp_cli: None,
            usage_aliases: &[],
            mcp_owned: &[],
            skill_owned: &[],
            provider_owned: &[],
            plugin_owned: &[],
            hook_owned: &[],
        }
    }

    #[test]
    fn usage_rows_cover_the_merged_registry() {
        // One built-in row and one only the overlay adds: the function reads
        // whatever merged table its caller passes, so both get a row.
        let agents = [
            agent("registry", "Registry Agent"),
            agent("overlay", "Overlay Agent"),
        ];
        // `usage_rows` reads only `by_agent`; every other field is the empty
        // value, so the test needs no daemon and makes no network call.
        let usage = UsageState {
            available: true,
            cause: None,
            total_tokens: None,
            total_sessions: None,
            endpoint: None,
            path: None,
            detail: None,
            sessions_detail: None,
            by_agent: BTreeMap::from([
                (
                    "registry".to_string(),
                    AgentUsage {
                        sessions: Some(3),
                        tokens: Some(120),
                        cost_usd: Some(0.25),
                        ..Default::default()
                    },
                ),
                (
                    "overlay".to_string(),
                    AgentUsage {
                        sessions: Some(1),
                        tokens: Some(40),
                        ..Default::default()
                    },
                ),
            ]),
            unmapped: Vec::new(),
            monitored: None,
        };

        let rows = usage_rows(&agents, &usage);

        assert_eq!(
            rows,
            vec![
                vec![
                    "Registry Agent".to_string(),
                    "3".to_string(),
                    "120".to_string(),
                    "0.25".to_string()
                ],
                vec![
                    "Overlay Agent".to_string(),
                    "1".to_string(),
                    "40".to_string(),
                    "—".to_string()
                ],
            ]
        );
    }
}
