//! The plugins each agent's own configuration declares or installs.

use crate::out::*;
use atb_core::model::Plugin;
use atb_core::scan;

pub(crate) fn run(agent: Option<String>, json: bool, p: &Paint) -> i32 {
    let snap = scan::scan_scoped(scan::ReadScope::PLUGINS);
    let filtered = agent.is_some();
    let plugins: Vec<&Plugin> = snap
        .plugins
        .iter()
        .filter(|row| agent.as_deref().map(|a| row.agent == a).unwrap_or(true))
        .collect();

    if json {
        emit_json(&serde_json::json!({
            "plugins": snap.plugins,
            "filtered": filtered,
        }));
        return 0;
    }

    if plugins.is_empty() {
        println!("{}", p.dim("No plugins found in any probed location."));
        return 0;
    }

    let rows: Vec<Vec<String>> = plugins
        .iter()
        .map(|row| {
            vec![
                row.name.clone(),
                row.marketplace.clone().unwrap_or_else(|| "—".into()),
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
    table(
        &rows,
        &["plugin", "marketplace", "enabled", "agent", "source"],
        p,
        &[],
    );
    0
}
