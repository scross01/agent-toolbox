//! Edits that touch a file on disk.
//!
//! One planner, used by the CLI, the local server and the desktop commands, so
//! the three cannot disagree about what a toggle means. Every edit produces a
//! `Plan`; nothing here writes. `write::apply` is the only writer.

use crate::model::McpServer;
use crate::paths;
use crate::registry::{self, McpFormat};
use crate::write::Plan;
use crate::{jsonc, secrets};

/// Locate a server by agent and name, then plan its enable/disable edit in the
/// format the source file actually uses (JSON, JSONC or TOML).
pub fn plan_mcp_toggle(agent_id: &str, name: &str, enabled: bool) -> Result<Plan, String> {
    let snapshot = crate::scan::scan();
    let server: &McpServer = snapshot
        .mcp
        .iter()
        .find(|server| server.agent == agent_id && server.name == name)
        .ok_or_else(|| format!("no MCP server `{name}` for agent `{agent_id}`"))?;

    if server.read_only {
        let label = registry::MCP_DB_SOURCES
            .iter()
            .find(|source| {
                crate::platform::resolve(&source.path)
                    .is_some_and(|path| path == paths::expand(&server.source.file))
            })
            .map(|source| source.label)
            .unwrap_or("its application");
        return Err(format!(
            "`{name}` is stored in {label}'s database; enable or disable it inside the app."
        ));
    }

    let path = paths::expand(&server.source.file);
    let before = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;

    let source = registry::MCP_SOURCES
        .iter()
        .find(|source| {
            crate::platform::resolve(&source.path).is_some_and(|source_path| source_path == path)
                && source.owners.contains(&agent_id)
        })
        .ok_or_else(|| {
            format!(
                "{} is not a writable source for {agent_id}",
                server.source.file
            )
        })?;

    let after = match source.format {
        McpFormat::Json | McpFormat::Jsonc => {
            let value = jsonc::parse_jsonc(&before)
                .map_err(|error| format!("{} does not parse: {error}", server.source.file))?;
            let mut object = value
                .get(source.key)
                .and_then(|node| node.get(name))
                .and_then(|node| node.as_object())
                .cloned()
                .unwrap_or_default();
            object.insert("enabled".into(), serde_json::Value::Bool(enabled));
            let text = serde_json::to_string(&serde_json::Value::Object(object))
                .map_err(|error| error.to_string())?;
            jsonc::upsert_member(&before, source.key, name, &text)
                .map_err(|error| error.to_string())?
        }
        McpFormat::Toml => {
            let mut doc = before
                .parse::<toml_edit::DocumentMut>()
                .map_err(|error| format!("{} does not parse: {error}", server.source.file))?;
            let table = doc
                .get_mut(source.key)
                .and_then(|item| item.as_table_like_mut())
                .ok_or_else(|| format!("{} has no [{}] table", server.source.file, source.key))?;
            let entry = table
                .get_mut(name)
                .and_then(|item| item.as_table_like_mut())
                .ok_or_else(|| format!("[{}] has no [{}] table", source.key, name))?;
            entry.insert("enabled", toml_edit::value(enabled));
            doc.to_string()
        }
    };

    let plan = Plan::new(
        &path,
        before,
        after,
        if enabled { "mcp.enable" } else { "mcp.disable" },
    );

    if plan.is_noop() {
        return Err(format!(
            "{} is already {}",
            name,
            if enabled { "enabled" } else { "disabled" }
        ));
    }

    Ok(plan)
}

/// A plan as it may be shown to a client: identity, target, redacted diff.
/// `before`/`after` never cross the boundary; apply happens where the plan was
/// built, keyed by this id.
#[derive(Debug, serde::Serialize)]
pub struct PlanView {
    pub id: String,
    pub target: String,
    pub op: String,
    pub diff: Vec<crate::write::DiffLine>,
    pub redactions: usize,
}

impl PlanView {
    pub fn new(id: impl Into<String>, plan: &Plan) -> Self {
        let diff = plan.redacted_diff();
        let redactions = diff
            .iter()
            .filter(|line| line.text.contains(secrets::REDACTED))
            .count();
        Self {
            id: id.into(),
            target: plan.target.display().to_string(),
            op: plan.op.clone(),
            diff,
            redactions,
        }
    }
}

/// A short, unique-enough handle for a pending plan.
pub fn plan_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{millis:x}-{:x}", std::process::id())
}
