//! Edits that touch a file on disk.
//!
//! One planner, used by the CLI, the local server and the desktop commands, so
//! the three cannot disagree about what a toggle means. Every edit produces a
//! `Plan`; nothing here writes. `write::apply` is the only writer.

use crate::model::McpServer;
use crate::paths;
use crate::registry::{self, McpFormat};
use crate::write::{self, Plan};
use crate::{jsonc, secrets};
use std::collections::HashMap;
use std::sync::Mutex;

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
        let label = app_database_label(&server.source.file).unwrap_or("its application");
        return Err(format!(
            "`{name}` is stored in {label}'s database; enable or disable it inside the app."
        ));
    }

    // The capability is the core's fact, not a guess from the file extension:
    // a YAML source is readable but its toggle would have nothing to write.
    if !server.writable {
        return Err(format!(
            "{} is a file Agent Toolbox reads but cannot edit",
            server.source.file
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
        // Defence in depth: `server.writable` already refused the row, and a
        // future YAML writer must replace this arm deliberately.
        McpFormat::Yaml | McpFormat::YamlList => {
            return Err(format!(
                "{} is YAML; Agent Toolbox reads it but cannot edit it yet",
                server.source.file
            ))
        }
        McpFormat::Toml => {
            if let Some(after) = toggle_toml_sequence(&before, source.key, name, enabled)
                .map_err(|error| format!("{}: {error}", server.source.file))?
            {
                // Mistral Vibe's `[[key]]` tables carry their own switch.
                after
            } else {
                let mut doc = before
                    .parse::<toml_edit::DocumentMut>()
                    .map_err(|error| format!("{} does not parse: {error}", server.source.file))?;
                let table = doc
                    .get_mut(source.key)
                    .and_then(|item| item.as_table_like_mut())
                    .ok_or_else(|| {
                        format!("{} has no [{}] table", server.source.file, source.key)
                    })?;
                let entry = table
                    .get_mut(name)
                    .and_then(|item| item.as_table_like_mut())
                    .ok_or_else(|| format!("[{}] has no [{}] table", source.key, name))?;
                entry.insert("enabled", toml_edit::value(enabled));
                doc.to_string()
            }
        }
    };

    let plan = Plan::new(
        paths::resolve_target(&path),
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

/// Toggle a server inside an `[[key]]` array of tables (Mistral Vibe), where
/// each table names itself and the switch is `disabled` — Vibe's default is
/// enabled, so enabling means dropping the key rather than writing `false`.
/// `Ok(None)` means the file uses the other TOML shape (a table map) and the
/// caller should edit it as one.
fn toggle_toml_sequence(
    before: &str,
    key: &str,
    name: &str,
    enabled: bool,
) -> Result<Option<String>, String> {
    let mut doc: toml_edit::DocumentMut = before
        .parse()
        .map_err(|error: toml_edit::TomlError| error.to_string())?;
    let Some(tables) = doc
        .get_mut(key)
        .and_then(|item| item.as_array_of_tables_mut())
    else {
        return Ok(None);
    };
    let table = tables
        .iter_mut()
        .find(|table| table.get("name").and_then(|item| item.as_str()) == Some(name))
        .ok_or_else(|| format!("[[{key}]] has no entry named {name}"))?;

    let disabled = table
        .get("disabled")
        .and_then(|item| item.as_bool())
        .unwrap_or(false);
    if disabled == !enabled {
        // Already in the requested state: the plan's no-op check reports it.
        return Ok(Some(before.to_string()));
    }
    if enabled {
        table.remove("disabled");
    } else {
        table.insert("disabled", toml_edit::value(true));
    }
    Ok(Some(doc.to_string()))
}

/// The vendor whose database holds this file, when the evidence is an app's own
/// store rather than a config file. Registry knowledge lives in the core so both
/// shells print the same label instead of walking `MCP_DB_SOURCES` themselves.
pub fn app_database_label(file: &str) -> Option<&'static str> {
    registry::MCP_DB_SOURCES
        .iter()
        .find(|source| {
            crate::platform::resolve(&source.path).is_some_and(|path| path == paths::expand(file))
        })
        .map(|source| source.label)
}

/// What crosses a shell boundary when an operation fails. A refusal names what
/// the user can act on (a path, a read-only server); an unexpected io failure is
/// redacted, because its text can carry whatever the config carried.
#[derive(Debug, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShellError {
    Message { message: String },
    Io { detail: String },
}

impl ShellError {
    pub fn from_message(message: impl Into<String>) -> Self {
        Self::Message {
            message: message.into(),
        }
    }

    pub fn from_io(error: std::io::Error) -> Self {
        Self::Io {
            detail: secrets::redact_text(&error.to_string()),
        }
    }
}

/// The plans a shell holds between the diff and the apply, once for both shells.
/// File contents never leave this process; only a redacted diff and an id do.
pub struct PendingPlans {
    inner: Mutex<HashMap<String, Plan>>,
}

impl Default for PendingPlans {
    fn default() -> Self {
        Self::new()
    }
}

impl PendingPlans {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
        }
    }

    /// Build the diff, keep the plan, and hand out only its id.
    pub fn plan(&self, agent: &str, name: &str, enabled: bool) -> Result<PlanView, ShellError> {
        let plan = plan_mcp_toggle(agent, name, enabled).map_err(ShellError::from_message)?;
        let id = plan_id();
        let view = PlanView::new(id.clone(), &plan);
        self.inner.lock().unwrap().insert(id, plan);
        Ok(view)
    }

    /// Write a plan this process produced. An id is spent by its apply.
    pub fn apply(&self, id: &str) -> Result<write::Applied, ShellError> {
        let plan = self
            .inner
            .lock()
            .unwrap()
            .remove(id)
            .ok_or_else(|| ShellError::from_message("no such pending plan"))?;
        write::apply(&plan).map_err(ShellError::from_io)
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write::DiffKind;
    use std::path::PathBuf;

    /// A Vibe config with two servers, an auth block and an unrelated table, so
    /// a toggle can be checked for touching only the entry it names.
    const VIBE: &str = "[[providers]]\nname = \"mistral\"\n\n[[mcp_servers]]\nname = \"fetch\"\ntransport = \"stdio\"\ncommand = \"uvx\"\nargs = [\"mcp-server-fetch\"]\n\n[[mcp_servers]]\nname = \"linear\"\ntransport = \"streamable-http\"\nurl = \"mcp.linear.app/mcp\"\n\n[mcp_servers.auth]\ntype = \"static\"\napi_key_env = \"LINEAR_API_KEY\"\n";

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("atb-edit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch directory");
        dir
    }

    #[test]
    fn vibe_toggle_disables_only_the_named_table() {
        let after = toggle_toml_sequence(VIBE, "mcp_servers", "linear", false)
            .expect("valid TOML")
            .expect("the Vibe shape is recognised");

        let doc: toml_edit::DocumentMut = after.parse().expect("still valid TOML");
        let tables = doc
            .get("mcp_servers")
            .and_then(|item| item.as_array_of_tables())
            .expect("still an array of tables");
        assert_eq!(tables.len(), 2);
        assert!(
            tables.get(0).and_then(|t| t.get("disabled")).is_none(),
            "the other server keeps its state"
        );
        assert_eq!(
            tables
                .get(1)
                .and_then(|t| t.get("disabled"))
                .and_then(|item| item.as_bool()),
            Some(true)
        );
        // The provider preset and the first server's definition survive intact.
        assert!(after.contains("[[providers]]\nname = \"mistral\""));
        assert!(after.contains("command = \"uvx\""));
        assert!(after.contains("api_key_env = \"LINEAR_API_KEY\""));
    }

    #[test]
    fn vibe_toggle_enables_by_dropping_the_flag() {
        let disabled = VIBE.replace(
            "url = \"mcp.linear.app/mcp\"\n",
            "url = \"mcp.linear.app/mcp\"\ndisabled = true\n",
        );
        let enabled = toggle_toml_sequence(&disabled, "mcp_servers", "linear", true)
            .expect("valid TOML")
            .expect("the Vibe shape is recognised");
        assert_eq!(enabled, VIBE, "enabling restores the file exactly");

        // Already enabled: nothing to write, so the caller reports a no-op
        // instead of adding a redundant `disabled = false`.
        let unchanged = toggle_toml_sequence(&enabled, "mcp_servers", "linear", true)
            .expect("valid TOML")
            .expect("the Vibe shape is recognised");
        assert_eq!(unchanged, enabled);
    }

    #[test]
    fn vibe_toggle_of_an_unknown_name_is_an_error() {
        let error = toggle_toml_sequence(VIBE, "mcp_servers", "missing", false)
            .expect_err("no such server");
        assert!(error.contains("missing"), "{error}");
    }

    #[test]
    fn a_table_map_is_left_to_the_other_reader() {
        let codex = "[mcp_servers.context7]\nurl = \"https://mcp.context7.com/mcp\"\n";
        assert_eq!(
            toggle_toml_sequence(codex, "mcp_servers", "context7", false).unwrap(),
            None
        );
    }

    #[test]
    fn an_id_that_is_not_pending_is_a_refusal() {
        let plans = PendingPlans::new();
        match plans.apply("spent-id") {
            Ok(_) => panic!("an id that was never planned cannot be applied"),
            Err(ShellError::Message { message }) => assert_eq!(message, "no such pending plan"),
            Err(other) => panic!("expected a message, got {other:?}"),
        }
    }

    /// The two variants are what a shell sends: a refusal keeps its wording, an
    /// io failure keeps its kind and loses any credential in its text.
    #[test]
    fn a_shell_error_serializes_with_its_kind() {
        let message = serde_json::to_value(ShellError::from_message("no such pending plan"))
            .expect("serializes");
        assert_eq!(
            message,
            serde_json::json!({ "kind": "message", "message": "no such pending plan" })
        );

        let io = serde_json::to_value(ShellError::from_io(std::io::Error::other(
            "Authorization: Bearer deadbeef-token-value",
        )))
        .expect("serializes");
        assert_eq!(io["kind"], "io");
        let detail = io["detail"].as_str().unwrap();
        assert!(!detail.contains("deadbeef-token-value"), "{detail}");
        assert!(detail.contains(secrets::REDACTED), "{detail}");
    }

    /// The Vibe write path end to end: preview, then backup, journal and undo.
    #[test]
    fn vibe_toggle_is_previewed_backed_up_and_undoable() {
        let dir = scratch("vibe-write");
        let target = dir.join("config.toml");
        std::fs::write(&target, VIBE).unwrap();

        let after = toggle_toml_sequence(VIBE, "mcp_servers", "linear", false)
            .unwrap()
            .unwrap();
        let plan = Plan::new(&target, VIBE, after.clone(), "mcp.disable");

        // Dry run: one added line, and the file on disk is untouched.
        let diff = plan.redacted_diff();
        assert_eq!(
            diff.iter()
                .filter(|line| line.kind == DiffKind::Add)
                .count(),
            1
        );
        assert_eq!(
            diff.iter()
                .filter(|line| line.kind == DiffKind::Remove)
                .count(),
            0
        );
        assert!(diff
            .iter()
            .any(|line| line.text.contains("disabled = true")));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), VIBE);

        let data = dir.join("data");
        let applied = crate::write::apply_in(&plan, &data).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), after);

        // Backup holds the pre-edit bytes; the journal records the operation.
        assert_eq!(std::fs::read_to_string(&applied.backup).unwrap(), VIBE);
        let journal = crate::write::journal_in(&data);
        assert_eq!(journal.len(), 1);
        assert_eq!(journal[0].op, "mcp.disable");
        assert_eq!(journal[0].target, target.display().to_string());

        // Undo restores the original file.
        assert_eq!(crate::write::undo_in(Some(&applied.id), &data).unwrap(), 1);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), VIBE);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
