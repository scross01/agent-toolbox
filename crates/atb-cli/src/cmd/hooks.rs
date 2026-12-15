//! The hooks each agent runs on its own lifecycle events.

use crate::out::*;
use atb_core::model::Hook;
use atb_core::scan;

pub(crate) fn run(agent: Option<String>, json: bool, p: &Paint) -> i32 {
    let snap = scan::scan_scoped(scan::ReadScope::HOOKS);
    let filtered = agent.is_some();
    let hooks: Vec<&Hook> = snap
        .hooks
        .iter()
        .filter(|row| agent.as_deref().map(|a| row.agent == a).unwrap_or(true))
        .collect();

    if json {
        emit_json(&serde_json::json!({
            "hooks": snap.hooks,
            "filtered": filtered,
        }));
        return 0;
    }

    if hooks.is_empty() {
        println!("{}", p.dim("No hooks found in any probed location."));
        return 0;
    }

    let rows: Vec<Vec<String>> = hooks
        .iter()
        .map(|row| {
            vec![
                row.event.clone(),
                match row.enabled {
                    Some(true) => "on".into(),
                    Some(false) => "off".into(),
                    None => "—".into(),
                },
                row.agent.clone(),
                row.source.file.clone(),
            ]
        })
        .collect();
    table(&rows, &["event", "enabled", "agent", "source"], p, &[]);
    0
}
