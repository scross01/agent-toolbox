//! The agent table, with the state filter and the counts each surface contributes.

use crate::out::*;
use crate::StateFilter;
use atb_core::model::InstallState;
use atb_core::scan;

pub(crate) fn run(state: StateFilter, json: bool, p: &Paint) -> i32 {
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
        .collect();

    if json {
        // The unfiltered set the exit code is computed from, plus the marker
        // that says a human-facing view was narrowed.
        emit_json(&serde_json::json!({
            "agents": snap.agents,
            "filtered": state != StateFilter::All,
        }));
        return 0;
    }

    let rows: Vec<Vec<String>> = agents
        .iter()
        .map(|a| {
            vec![
                lamp_for_state(a.state, p),
                if a.discontinued {
                    format!("{} · discontinued", a.name)
                } else {
                    a.name.clone()
                },
                state_word(a.state).to_string(),
                surface_label(a),
                a.mcp_servers
                    .map(|own| count_cell(own, a.mcp_shared))
                    .unwrap_or_else(|| "—".into()),
                count_cell(a.skills, a.skills_shared),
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

/// `2 +1` reads as two own entries plus one read in from elsewhere.
fn count_cell(own: usize, shared: usize) -> String {
    if shared == 0 {
        own.to_string()
    } else {
        format!("{own} +{shared}")
    }
}
