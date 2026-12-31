//! The agent table, with the state filter and the counts each surface contributes.

use crate::out::*;
use crate::{RoleFilter, StateFilter};
use atb_core::model::{AgentRole, CountColumn, InstallState};
use atb_core::scan;

pub(crate) fn run(state: StateFilter, role: Option<RoleFilter>, json: bool, p: &Paint) -> i32 {
    let snap = scan::scan();
    let agents: Vec<_> = snap
        .agents
        .iter()
        .filter(|a| match state {
            StateFilter::All => true,
            StateFilter::Installed => a.state == InstallState::Installed,
            StateFilter::ConfigOnly => a.state == InstallState::ConfigOnly,
            StateFilter::NotFound => a.state == InstallState::NotFound,
        })
        .filter(|a| match role {
            None => true,
            Some(RoleFilter::Harness) => a.roles.contains(&AgentRole::Harness),
            Some(RoleFilter::Orchestrator) => a.roles.contains(&AgentRole::Orchestrator),
        })
        .collect();

    if json {
        // The unfiltered set the exit code is computed from, plus the marker
        // that says a human-facing view was narrowed.
        emit_json(&serde_json::json!({
            "agents": snap.agents,
            "filtered": state != StateFilter::All || role.is_some(),
        }));
        return 0;
    }

    let rows: Vec<Vec<String>> = agents
        .iter()
        .map(|a| {
            vec![
                lamp_for_state(a.state, p),
                {
                    let mut name = a.name.clone();
                    if a.discontinued {
                        name.push_str(" · discontinued");
                    }
                    if a.roles.contains(&AgentRole::Orchestrator) {
                        name.push_str(" · orchestrator");
                    }
                    name
                },
                a.state.label().to_string(),
                surface_label(a),
                runs_label(a, &snap.agents),
                if no_own(a, CountColumn::Mcp) {
                    "—".into()
                } else {
                    a.mcp_servers
                        .map(|own| count_cell(own, a.mcp_shared))
                        .unwrap_or_else(|| "—".into())
                },
                if no_own(a, CountColumn::Skills) {
                    "—".into()
                } else {
                    count_cell(a.skills, a.skills_shared)
                },
                a.sessions
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "—".into()),
                surface_binary(a, &[atb_core::model::Surface::Cli]),
                surface_binary(
                    a,
                    &[
                        atb_core::model::Surface::Desktop,
                        atb_core::model::Surface::Ide,
                    ],
                ),
            ]
        })
        .collect();
    let muted: Vec<bool> = agents.iter().map(|a| a.discontinued).collect();
    table(
        &rows,
        &[
            "",
            "agent",
            "state",
            "surfaces",
            "runs",
            "mcp",
            "skills",
            "sessions",
            "cli binary",
            "desktop binary",
        ],
        p,
        &muted,
    );
    0
}

/// A column an orchestrator has no own list for prints a dash, never `0`.
fn no_own(agent: &atb_core::model::Agent, column: CountColumn) -> bool {
    agent.no_own_counts.contains(&column)
}

/// What an orchestrator runs: name and state word, or a dash when it is not an
/// orchestrator, has no configured host, or its host source could not be read.
fn runs_label(agent: &atb_core::model::Agent, agents: &[atb_core::model::Agent]) -> String {
    if !agent.roles.contains(&AgentRole::Orchestrator) {
        return "—".into();
    }
    let Some(hosts) = &agent.hosts else {
        return "—".into();
    };
    if hosts.is_empty() {
        return "—".into();
    }
    hosts
        .iter()
        .map(|hosted| {
            let name = agents
                .iter()
                .find(|row| row.id == hosted.agent)
                .map(|row| row.name.as_str())
                .unwrap_or(hosted.agent.as_str());
            let state = match hosted.state {
                atb_core::model::HostState::Configured => "configured",
                atb_core::model::HostState::Capable => "capable",
            };
            format!("{name} ({state})")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `2 +1` reads as two own entries plus one read in from elsewhere.
fn count_cell(own: usize, shared: usize) -> String {
    if shared == 0 {
        own.to_string()
    } else {
        format!("{own} +{shared}")
    }
}
