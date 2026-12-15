//! The model-provider table: one row per provider, identified by its
//! normalised endpoint, naming every agent configured with it.

use crate::out::*;
use atb_core::scan;
use std::collections::BTreeMap;

pub(crate) fn run(agent: Option<String>, json: bool, p: &Paint) -> i32 {
    let snap = scan::scan_scoped(scan::ReadScope::PROVIDERS);

    if json {
        // The unfiltered set, plus the marker when a human view was narrowed.
        emit_json(&serde_json::json!({
            "providers": snap.providers,
            "filtered": agent.is_some(),
        }));
        // An inventory listing, like `atb agents` and `atb mcp`: findings and
        // their exit codes belong to `atb doctor`.
        return 0;
    }

    let names: BTreeMap<&str, &str> = snap
        .agents
        .iter()
        .map(|agent| (agent.id.as_str(), agent.name.as_str()))
        .collect();

    let shown: Vec<_> = snap
        .providers
        .iter()
        .filter(|provider| {
            agent
                .as_deref()
                .is_none_or(|want| provider.agents.iter().any(|id| id == want))
        })
        .collect();

    if shown.is_empty() {
        println!(
            "{}",
            p.dim("No model providers found in any probed location.")
        );
        return 0;
    }

    let rows: Vec<Vec<String>> = shown
        .iter()
        .map(|provider| {
            let agents = provider
                .agents
                .iter()
                .map(|id| names.get(id.as_str()).copied().unwrap_or(id.as_str()))
                .collect::<Vec<_>>()
                .join(", ");
            let mut auths: Vec<&str> = Vec::new();
            for decl in &provider.declarations {
                if !auths.contains(&decl.auth.label()) {
                    auths.push(decl.auth.label());
                }
            }
            vec![
                // The core computed the group key; the table prints it rather
                // than deriving a second copy that could drift.
                provider.key.clone(),
                provider.name.clone(),
                agents,
                auths.join(", "),
            ]
        })
        .collect();

    table(
        &rows,
        &["endpoint", "name", "agents", "auth"],
        p,
        &vec![false; rows.len()],
    );
    let shown_declarations: usize = shown
        .iter()
        .map(|provider| provider.declarations.len())
        .sum();
    println!();
    println!(
        "{}",
        p.dim(&format!(
            "{} provider{} · {} declaration{} · endpoint is the identifier, normalised (scheme, host, port, path prefix)",
            shown.len(),
            if shown.len() == 1 { "" } else { "s" },
            shown_declarations,
            if shown_declarations == 1 { "" } else { "s" },
        ))
    );
    0
}
