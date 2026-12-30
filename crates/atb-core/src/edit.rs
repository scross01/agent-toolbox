//! Edits that touch a file on disk.
//!
//! One planner, used by the CLI, the local server and the desktop commands, so
//! the three cannot disagree about what a toggle means. Every edit produces a
//! `Plan`; nothing here writes. `write::apply` is the only writer.

use crate::error::CoreError;
use crate::model::{CopyPlace, McpServer, Skill, SkillCopy};
use crate::paths;
use crate::registry::{self, McpFormat};
use crate::write::{self, Plan};
use crate::{jsonc, secrets};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// A server found in a file this build can rewrite: the registry source that
/// names its format and key, and the bytes to edit.
struct Target {
    file: String,
    source: registry::McpSource,
    path: std::path::PathBuf,
    before: String,
}

/// The one row a plan names. A server can be declared more than once for one
/// agent — Kilo lists the same server in `kilo.json` and in its editor's
/// settings — so the file is part of the request. Without it, two rows are an
/// error that names both files, never a guess at the first.
fn pick<'a>(
    servers: &'a [McpServer],
    agent_id: &str,
    name: &str,
    file: Option<&str>,
) -> Result<&'a McpServer, CoreError> {
    let rows: Vec<&McpServer> = servers
        .iter()
        .filter(|server| server.agent == agent_id && server.name == name)
        .collect();
    match file {
        Some(file) => rows
            .into_iter()
            .find(|server| same_file(&server.source.file, file))
            .ok_or_else(|| {
                CoreError::Refused(format!("no MCP server `{name}` for `{agent_id}` in {file}"))
            }),
        None => match rows.as_slice() {
            [] => Err(CoreError::Refused(format!(
                "no MCP server `{name}` for agent `{agent_id}`"
            ))),
            [one] => Ok(*one),
            many => Err(CoreError::Refused(format!(
                "`{name}` is declared {} times for `{agent_id}`: {}; name the file to edit",
                many.len(),
                many.iter()
                    .map(|server| server.source.file.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        },
    }
}

/// Two spellings of one path: the row keeps the form the user writes (`~/…`),
/// and a caller may send either that or the expanded path.
fn same_file(row: &str, asked: &str) -> bool {
    row == asked || paths::expand(row) == paths::expand(asked)
}

/// Locate a server by agent, name and, when it is declared more than once, the
/// file the row shows. Refuse every row the editor cannot write, naming what the
/// user can act on. `verb` is what the caller plans to do to it, so an
/// app-database refusal reads as "remove it inside the app".
fn locate(agent_id: &str, name: &str, file: Option<&str>, verb: &str) -> Result<Target, CoreError> {
    locate_in(&registry::tables(), agent_id, name, file, verb)
}

/// The gate against one table set: an MCP-only read, not a whole-home scan.
/// Nothing else a scan collects — skills, providers, desktop entries — is used
/// here, and the rows `mcp::read_all` returns are the ones `scan().mcp` carries.
fn locate_in(
    tables: &registry::Merged,
    agent_id: &str,
    name: &str,
    file: Option<&str>,
    verb: &str,
) -> Result<Target, CoreError> {
    // The request names the file, so read only it; a bare name still reads the
    // whole MCP configuration, because it must detect the ambiguity it refuses.
    let servers = match file {
        Some(file) => crate::mcp::read_one_file(tables, &paths::expand(file)).servers,
        None => crate::mcp::read_all(tables).servers,
    };
    let server = pick(&servers, agent_id, name, file)?;

    if server.read_only {
        let label = app_database_label(&server.source.file).unwrap_or("its application");
        return Err(CoreError::Refused(format!(
            "`{name}` is stored in {label}'s database; {verb} it inside the app."
        )));
    }

    // The capability is the core's fact, not a guess from the file extension:
    // a YAML source is readable but its write would have nothing to edit.
    if !server.writable {
        return Err(CoreError::Refused(format!(
            "{} is a file Agent Toolbox reads but cannot edit",
            server.source.file
        )));
    }

    let path = paths::expand(&server.source.file);
    // A registry path is a name, not a grant. The file it resolves to must sit
    // inside the user's home, or this plan would write someone else's tree.
    if !paths::within_home(&path) || !paths::within_home(&paths::resolve_target(&path)) {
        return Err(CoreError::Refused(format!(
            "{} resolves outside the home directory; Agent Toolbox does not edit it",
            server.source.file
        )));
    }
    let before = std::fs::read_to_string(&path)
        .map_err(|error| CoreError::Refused(format!("cannot read {}: {error}", path.display())))?;

    let source = tables
        .mcp()
        .iter()
        .find(|source| {
            crate::platform::resolve(&source.path).is_some_and(|source_path| source_path == path)
                && source.owners.contains(&agent_id)
        })
        .cloned()
        .ok_or_else(|| {
            CoreError::Refused(format!(
                "{} is not a writable source for {agent_id}",
                server.source.file
            ))
        })?;

    Ok(Target {
        file: server.source.file.clone(),
        source,
        path,
        before,
    })
}

/// Locate a server by agent, name and its file, then plan its enable/disable
/// edit in the format the source file actually uses (JSON, JSONC or TOML).
pub fn plan_mcp_toggle(
    agent_id: &str,
    name: &str,
    file: Option<&str>,
    enabled: bool,
) -> Result<Plan, CoreError> {
    let target = locate(agent_id, name, file, "enable or disable")?;

    let after = match target.source.format {
        // Splice only the `enabled` member; the entry keeps its own line
        // breaks, ordering and indentation, so the diff is one line.
        McpFormat::Json | McpFormat::Jsonc | McpFormat::T3Json => {
            let key = crate::mcp::json_server_key(&target.before, target.source.key, name);
            jsonc::upsert_nested_member(
                &target.before,
                &key,
                name,
                "enabled",
                if enabled { "true" } else { "false" },
            )
            .map_err(|error| CoreError::Refused(format!("{}: {error}", target.file)))?
        }
        // Defence in depth: `server.writable` already refused the row, and a
        // future YAML writer must replace this arm deliberately.
        McpFormat::Yaml | McpFormat::YamlList => {
            return Err(CoreError::Refused(format!(
                "{} is YAML; Agent Toolbox reads it but cannot edit it yet",
                target.file
            )));
        }
        McpFormat::Hocon => {
            return Err(CoreError::Refused(format!(
                "{} is HOCON; Agent Toolbox reads it but cannot edit it yet",
                target.file
            )));
        }
        McpFormat::FreeMilkJson => {
            return Err(CoreError::Refused(format!(
                "{} is a FreeMilk integrations list; Agent Toolbox reads it but cannot edit it yet",
                target.file
            )));
        }
        McpFormat::ZeroJson => {
            return Err(CoreError::Refused(format!(
                "{}: Zero's config is read-only in Agent Toolbox; use the zero CLI",
                target.file
            )));
        }
        McpFormat::BionicJson => {
            return Err(CoreError::Refused(format!(
                "{}: LM Studio Bionic's MCP connections are read-only in Agent Toolbox; manage them in Bionic",
                target.file
            )));
        }
        McpFormat::Toml => {
            if let Some(after) =
                toggle_toml_sequence(&target.before, target.source.key, name, enabled)
                    .map_err(|error| CoreError::Refused(format!("{}: {error}", target.file)))?
            {
                // Mistral Vibe's `[[key]]` tables carry their own switch.
                after
            } else {
                let mut doc =
                    target
                        .before
                        .parse::<toml_edit::DocumentMut>()
                        .map_err(|_error| {
                            CoreError::Refused(format!("{} does not parse as TOML", target.file))
                        })?;
                let table = doc
                    .get_mut(target.source.key)
                    .and_then(|item| item.as_table_like_mut())
                    .ok_or_else(|| {
                        CoreError::Refused(format!(
                            "{} has no [{}] table",
                            target.file, target.source.key
                        ))
                    })?;
                let entry = table
                    .get_mut(name)
                    .and_then(|item| item.as_table_like_mut())
                    .ok_or_else(|| {
                        CoreError::Refused(format!(
                            "[{}] has no [{}] table",
                            target.source.key, name
                        ))
                    })?;
                entry.insert("enabled", toml_edit::value(enabled));
                doc.to_string()
            }
        }
    };

    let plan = Plan::new(
        paths::resolve_target(&target.path),
        target.before,
        after,
        if enabled { "mcp.enable" } else { "mcp.disable" },
    );

    if plan.is_noop() {
        return Err(CoreError::Refused(format!(
            "{} is already {}",
            name,
            if enabled { "enabled" } else { "disabled" }
        )));
    }

    Ok(plan)
}

/// Locate a server by agent, name and its file, then plan the removal of its
/// whole entry from that file, in the format it uses. The diff is the entry's
/// own lines, and the backup keeps the file restorable with `atb undo`.
pub fn plan_mcp_delete(agent_id: &str, name: &str, file: Option<&str>) -> Result<Plan, CoreError> {
    let target = locate(agent_id, name, file, "remove")?;

    let after = match target.source.format {
        McpFormat::Json | McpFormat::Jsonc | McpFormat::T3Json => {
            let key = crate::mcp::json_server_key(&target.before, target.source.key, name);
            jsonc::remove_nested_member(&target.before, &key, name)
                .map_err(|error| CoreError::Refused(format!("{}: {error}", target.file)))?
        }
        McpFormat::Yaml | McpFormat::YamlList => {
            return Err(CoreError::Refused(format!(
                "{} is YAML; Agent Toolbox reads it but cannot edit it yet",
                target.file
            )));
        }
        McpFormat::Hocon => {
            return Err(CoreError::Refused(format!(
                "{} is HOCON; Agent Toolbox reads it but cannot edit it yet",
                target.file
            )));
        }
        McpFormat::FreeMilkJson => {
            return Err(CoreError::Refused(format!(
                "{} is a FreeMilk integrations list; Agent Toolbox reads it but cannot edit it yet",
                target.file
            )));
        }
        McpFormat::ZeroJson => {
            return Err(CoreError::Refused(format!(
                "{}: Zero's config is read-only in Agent Toolbox; use the zero CLI",
                target.file
            )));
        }
        McpFormat::BionicJson => {
            return Err(CoreError::Refused(format!(
                "{}: LM Studio Bionic's MCP connections are read-only in Agent Toolbox; manage them in Bionic",
                target.file
            )));
        }
        McpFormat::Toml => {
            if let Some(after) = delete_toml_sequence(&target.before, target.source.key, name)
                .map_err(|error| CoreError::Refused(format!("{}: {error}", target.file)))?
            {
                after
            } else {
                let mut doc =
                    target
                        .before
                        .parse::<toml_edit::DocumentMut>()
                        .map_err(|_error| {
                            CoreError::Refused(format!("{} does not parse as TOML", target.file))
                        })?;
                let table = doc
                    .get_mut(target.source.key)
                    .and_then(|item| item.as_table_like_mut())
                    .ok_or_else(|| {
                        CoreError::Refused(format!(
                            "{} has no [{}] table",
                            target.file, target.source.key
                        ))
                    })?;
                if table.remove(name).is_none() {
                    return Err(CoreError::Refused(format!(
                        "[{}] has no [{}] table",
                        target.source.key, name
                    )));
                }
                doc.to_string()
            }
        }
    };

    let plan = Plan::new(
        paths::resolve_target(&target.path),
        target.before,
        after,
        "mcp.delete",
    );

    if plan.is_noop() {
        return Err(CoreError::Refused(format!(
            "{name} is not in {}",
            target.file
        )));
    }

    Ok(plan)
}

fn refusal(copy: &SkillCopy) -> String {
    format!(
        "{} is outside the agent's own configuration or the shared hub; Agent Toolbox does not own it",
        copy.dir
    )
}

/// The paths a delete of one skill file removes: every link that resolves to
/// it, and the real directory only when that directory is a copy Agent Toolbox
/// or an agent owns. Permission to remove a link inside `$HOME` says nothing
/// about the checkout it points at, so an external source keeps its files.
fn delete_paths(skill: &Skill, copy: &SkillCopy) -> Result<Vec<PathBuf>, CoreError> {
    if copy.broken {
        if !copy.removable {
            return Err(CoreError::Refused(refusal(copy)));
        }
        // A broken link has no file: only the link itself is left to remove.
        return Ok(vec![paths::expand(&copy.dir)]);
    }

    let mut links: Vec<PathBuf> = Vec::new();
    let mut file: Option<PathBuf> = None;
    for other in &skill.copies {
        if other.broken || other.real_path != copy.real_path {
            continue;
        }
        if !other.removable {
            return Err(CoreError::Refused(refusal(other)));
        }
        if other.is_symlink {
            let link = paths::expand(&other.dir);
            if !links.contains(&link) {
                links.push(link);
            }
        } else if matches!(other.place, Some(CopyPlace::Hub | CopyPlace::Config)) {
            file = Some(paths::expand(&other.real_path));
        }
    }
    let mut paths = links;
    if let Some(file) = file {
        if !paths::exists(&file) {
            return Err(CoreError::Refused(format!(
                "{} is not there",
                paths::display(&file)
            )));
        }
        paths.push(file);
    }
    if paths.is_empty() {
        return Err(CoreError::Refused(format!(
            "{} is a source outside the skill directories Agent Toolbox owns; remove it there, or remove just a link to it",
            paths::display(&paths::expand(&copy.real_path))
        )));
    }
    Ok(paths)
}

/// Whether a vendor command can be delegated for this row: the vendor edits its
/// own default file, so the name must be declared exactly once here.
pub fn delegation_allowed(agent_id: &str, name: &str, file: Option<&str>) -> bool {
    let tables = registry::tables();
    let readout = match file {
        Some(file) => crate::mcp::read_one_file(&tables, &paths::expand(file)),
        None => crate::mcp::read_all(&tables),
    };
    readout
        .servers
        .iter()
        .filter(|server| server.agent == agent_id && server.name == name)
        .count()
        == 1
}

/// Plan the removal of one skill file and every symlink that points at it. The
/// diff lists each path, so the sheet shows the whole change before it happens.
pub fn plan_skill_delete(path: &str) -> Result<Plan, CoreError> {
    let (skill, copy) = crate::skills::copy_at(path)?;
    let paths = delete_paths(&skill, &copy)?;
    let target = paths
        .last()
        .cloned()
        .ok_or_else(|| CoreError::Refused(format!("nothing to remove for {}", copy.dir)))?;
    Ok(Plan::remove(target, paths, "skill.delete"))
}

/// Plan the removal of one symlink. The file it points at stays.
pub fn plan_skill_unlink(path: &str) -> Result<Plan, CoreError> {
    let (_, copy) = crate::skills::copy_at(path)?;
    if !copy.is_symlink {
        return Err(CoreError::Refused(format!(
            "{} is a real directory, not a symlink; delete the file instead",
            copy.dir
        )));
    }
    if !copy.removable {
        return Err(CoreError::Refused(refusal(&copy)));
    }
    let link = paths::expand(&copy.dir);
    Ok(Plan::remove(&link, vec![link.clone()], "skill.unlink"))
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
        .map_err(|_error: toml_edit::TomlError| "the file does not parse as TOML".to_string())?;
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

/// Remove a server from an `[[key]]` array of tables (Mistral Vibe), where the
/// table itself is the entry. `Ok(None)` means the file uses the table-map
/// shape and the caller should remove the sub-table instead.
fn delete_toml_sequence(before: &str, key: &str, name: &str) -> Result<Option<String>, String> {
    let mut doc: toml_edit::DocumentMut = before
        .parse()
        .map_err(|_error: toml_edit::TomlError| "the file does not parse as TOML".to_string())?;
    let Some(tables) = doc
        .get_mut(key)
        .and_then(|item| item.as_array_of_tables_mut())
    else {
        return Ok(None);
    };
    let index = tables
        .iter()
        .position(|table| table.get("name").and_then(|item| item.as_str()) == Some(name))
        .ok_or_else(|| format!("[[{key}]] has no entry named {name}"))?;
    tables.remove(index);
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

impl From<CoreError> for ShellError {
    fn from(error: CoreError) -> Self {
        match error {
            CoreError::Refused(message) => ShellError::Message { message },
            // Reuse the one io conversion: it redacts the detail.
            CoreError::Io(error) => ShellError::from_io(error),
        }
    }
}

/// What a toggle request carries, in the shell's own words. Both shells decode
/// this one shape, so a field renamed here cannot be read on one side and
/// forgotten on the other.
#[derive(Debug, serde::Deserialize)]
pub struct ToggleMcpRequest {
    pub agent: String,
    pub name: String,
    /// The file the row shows: a server declared twice needs it, or the plan
    /// could edit a different file than the one pressed.
    #[serde(default)]
    pub file: Option<String>,
    pub enabled: bool,
}

/// The same shape for a removal; there is no desired state to carry.
#[derive(Debug, serde::Deserialize)]
pub struct DeleteMcpRequest {
    pub agent: String,
    pub name: String,
    #[serde(default)]
    pub file: Option<String>,
}

/// One skill path, for the plans and the two read-only requests.
#[derive(Debug, serde::Deserialize)]
pub struct SkillPathRequest {
    pub path: String,
}

/// One pending plan, for the apply step. The id came from the previewed plan.
#[derive(Debug, serde::Deserialize)]
pub struct ApplyRequest {
    pub id: String,
}

/// One applied plan to restore, or the newest when `id` is absent.
#[derive(Debug, serde::Deserialize)]
pub struct UndoRequest {
    #[serde(default)]
    pub id: Option<String>,
}

/// The plans a shell holds between the diff and the apply, once for both shells.
/// File contents never leave this process; only a redacted diff and an id do.
/// A plan kept between its preview and its apply. The timestamp expires an
/// abandoned plan: it holds full configuration contents, credentials included.
struct Held {
    plan: Plan,
    at: std::time::Instant,
}

const PLAN_TTL: std::time::Duration = std::time::Duration::from_secs(30 * 60);
const PLAN_CAP: usize = 64;

pub struct PendingPlans {
    inner: Mutex<HashMap<String, Held>>,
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
    pub fn plan(
        &self,
        agent: &str,
        name: &str,
        file: Option<&str>,
        enabled: bool,
    ) -> Result<PlanView, ShellError> {
        self.hold(plan_mcp_toggle(agent, name, file, enabled))
    }

    /// The same, for the removal of one agent's entry for a server.
    pub fn plan_delete(
        &self,
        agent: &str,
        name: &str,
        file: Option<&str>,
    ) -> Result<PlanView, ShellError> {
        self.hold(plan_mcp_delete(agent, name, file))
    }

    /// A skill file with every link that points at it, previewed the same way.
    pub fn plan_skill_delete(&self, path: &str) -> Result<PlanView, ShellError> {
        self.hold(plan_skill_delete(path))
    }

    /// One symlink to a skill, with the file left in place.
    pub fn plan_skill_unlink(&self, path: &str) -> Result<PlanView, ShellError> {
        self.hold(plan_skill_unlink(path))
    }

    fn hold(&self, plan: Result<Plan, CoreError>) -> Result<PlanView, ShellError> {
        let plan = plan?;
        let id = plan_id();
        let view = PlanView::new(id.clone(), &plan);
        let mut held = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        held.retain(|_, held| held.at.elapsed() < PLAN_TTL);
        if held.len() >= PLAN_CAP
            && let Some(oldest) = held
                .iter()
                .min_by_key(|(_, held)| held.at)
                .map(|(id, _)| id.clone())
        {
            held.remove(&oldest);
        }
        held.insert(
            id,
            Held {
                plan,
                at: std::time::Instant::now(),
            },
        );
        Ok(view)
    }

    /// Write a plan this process produced. An id is spent by its apply.
    pub fn apply(&self, id: &str) -> Result<write::Applied, ShellError> {
        let held = self
            .inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(id)
            .ok_or_else(|| ShellError::from_message("no such pending plan"))?;
        if held.at.elapsed() >= PLAN_TTL {
            return Err(ShellError::from_message(
                "that preview expired; preview the change again",
            ));
        }
        write::apply(&held.plan).map_err(ShellError::from_io)
    }
}

/// Apply a pending plan and drop the cached snapshot. Both shells do exactly
/// these two steps, in this order, after every write: keeping them together is
/// what stops one shell from forgetting the second.
pub fn apply_and_invalidate(
    plans: &PendingPlans,
    cache: &crate::cache::SnapshotCache,
    id: &str,
) -> Result<write::Applied, ShellError> {
    let applied = plans.apply(id)?;
    cache.invalidate();
    Ok(applied)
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

/// A handle for a pending plan. Microseconds plus a counter keep two previews
/// in one millisecond apart, so the second never replaces the first.
pub fn plan_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0);
    format!(
        "{micros:x}-{:x}-{:x}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write::DiffKind;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// A Vibe config with two servers, an auth block and an unrelated table, so
    /// a toggle can be checked for touching only the entry it names.
    const VIBE: &str = "[[providers]]\nname = \"mistral\"\n\n[[mcp_servers]]\nname = \"fetch\"\ntransport = \"stdio\"\ncommand = \"uvx\"\nargs = [\"mcp-server-fetch\"]\n\n[[mcp_servers]]\nname = \"linear\"\ntransport = \"streamable-http\"\nurl = \"mcp.linear.app/mcp\"\n\n[mcp_servers.auth]\ntype = \"static\"\napi_key_env = \"LINEAR_API_KEY\"\n";

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("atb-edit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch directory");
        dir
    }

    /// The gate reads the registry through the same seam a whole-scan test
    /// uses, so the row comes from the fixture home and the developer's files
    /// are unreachable.
    #[test]
    fn a_toggle_previews_from_the_registry_without_a_whole_scan() {
        let home = scratch("locate-home");
        let config = r#"{"mcpServers":{"s":{"command":"run"}}}"#;
        std::fs::write(home.join(".claude.json"), config).expect("fixture config");
        crate::paths::with_home(&home, || {
            let tables = crate::registry::tables_in(&crate::config::dir());
            let target = locate_in(&tables, "claude", "s", None, "enable or disable")
                .expect("the fixture row is locatable");
            assert_eq!(target.before, config);
            assert_eq!(target.source.key, "mcpServers");

            // The same row, named by its file: the narrowed read finds it.
            let named = locate_in(
                &tables,
                "claude",
                "s",
                Some("~/.claude.json"),
                "enable or disable",
            )
            .expect("the named file is locatable");
            assert_eq!(named.before, config);
            assert!(delegation_allowed("claude", "s", Some("~/.claude.json")));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    /// OpenCode V2 keeps its servers under `mcp.servers`; a toggle writes the
    /// switch into that entry and leaves the wrapper and `timeout` alone.
    #[test]
    fn an_opencode_v2_toggle_edits_the_server_under_servers() {
        let home = scratch("opencode-v2");
        std::fs::create_dir_all(home.join(".config/opencode")).expect("opencode dir");
        std::fs::write(
            home.join(".config/opencode/opencode.json"),
            r#"{"mcp":{"timeout":{"catalog":30000},"servers":{"playwright":{"type":"local","command":["npx","@playwright/mcp"]}}}}"#,
        )
        .expect("the V2 config");
        crate::paths::with_home(&home, || {
            let plan = plan_mcp_toggle(
                "opencode",
                "playwright",
                Some("~/.config/opencode/opencode.json"),
                true,
            )
            .expect("the V2 entry is editable");
            let crate::write::PlanBody::Text { after, .. } = &plan.body else {
                panic!("a text plan");
            };
            assert!(after.contains(r#""enabled":true"#), "{after}");
            assert!(after.contains(r#""servers""#), "{after}");
            assert!(after.contains(r#""timeout""#), "{after}");
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    /// OpenCode V1 keeps servers directly under `mcp`; a mixed file may also
    /// carry an empty V2 `servers` map. A toggle edits the V1 entry in place.
    #[test]
    fn an_opencode_v1_toggle_edits_the_flat_server() {
        let home = scratch("opencode-v1");
        std::fs::create_dir_all(home.join(".config/opencode")).expect("opencode dir");
        std::fs::write(
            home.join(".config/opencode/opencode.json"),
            r#"{"mcp":{"brave-search":{"type":"local","command":["npx","brave"]},"servers":{},"timeout":{"catalog":30000}}}"#,
        )
        .expect("the V1 config");
        crate::paths::with_home(&home, || {
            let plan = plan_mcp_toggle(
                "opencode",
                "brave-search",
                Some("~/.config/opencode/opencode.json"),
                false,
            )
            .expect("the V1 entry is editable");
            let crate::write::PlanBody::Text { after, .. } = &plan.body else {
                panic!("a text plan");
            };
            assert!(
                after.contains(
                    r#""brave-search":{"type":"local","command":["npx","brave"],"enabled":false}"#
                ),
                "{after}"
            );
            assert!(after.contains(r#""servers":{}"#), "{after}");
            assert!(after.contains(r#""timeout""#), "{after}");
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A server literally named `servers` is not a V2 wrapper: its toggle
    /// edits the flat entry under `mcp`, not a path through that server.
    #[test]
    fn a_server_named_servers_toggles_under_the_flat_key() {
        let home = scratch("opencode-server-named-servers");
        std::fs::create_dir_all(home.join(".config/opencode")).expect("opencode dir");
        std::fs::write(
            home.join(".config/opencode/opencode.json"),
            r#"{"mcp":{"servers":{"command":"run","args":["--mode","fast"]}}}"#,
        )
        .expect("the config");
        crate::paths::with_home(&home, || {
            let plan = plan_mcp_toggle(
                "opencode",
                "servers",
                Some("~/.config/opencode/opencode.json"),
                false,
            )
            .expect("the flat server is editable");
            let crate::write::PlanBody::Text { after, .. } = &plan.body else {
                panic!("a text plan");
            };
            let value: serde_json::Value = serde_json::from_str(after).expect("valid JSON");
            assert_eq!(
                value["mcp"]["servers"]["enabled"],
                serde_json::json!(false),
                "{after}"
            );
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    /// T3 Code saves each server as `{enabled, transport}` under `mcpServers`;
    /// a toggle writes the entry's `enabled` bool and a delete removes only the
    /// named entry.
    #[test]
    fn a_t3_settings_toggle_and_delete_edit_the_saved_transport_entry() {
        let home = scratch("t3-settings");
        std::fs::create_dir_all(home.join(".t3/userdata")).expect("t3 dir");
        let file = home.join(".t3/userdata/settings.json");
        std::fs::write(
            &file,
            r#"{"mcpServers":{"supabase":{"enabled":true,"transport":{"type":"stdio","command":"npx","args":["supabase-mcp"]}},"linear":{"enabled":true,"transport":{"type":"http","url":"https://mcp.linear.app/mcp"}}}}"#,
        )
        .expect("the T3 settings file");
        crate::paths::with_home(&home, || {
            let toggle = plan_mcp_toggle(
                "t3code",
                "supabase",
                Some("~/.t3/userdata/settings.json"),
                false,
            )
            .expect("the T3 entry is editable");
            let crate::write::PlanBody::Text { after, .. } = &toggle.body else {
                panic!("a text plan");
            };
            assert!(after.contains(r#""enabled":false"#), "{after}");
            assert!(after.contains(r#""transport""#), "{after}");
            assert!(after.contains(r#""linear""#), "{after}");

            let delete = plan_mcp_delete("t3code", "linear", Some("~/.t3/userdata/settings.json"))
                .expect("the T3 entry is removable");
            let crate::write::PlanBody::Text { after, .. } = &delete.body else {
                panic!("a text plan");
            };
            assert!(!after.contains(r#""linear""#), "{after}");
            assert!(after.contains(r#""supabase""#), "{after}");
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    fn server(name: &str, agent: &str, file: &str) -> McpServer {
        McpServer {
            name: name.into(),
            id: format!("stdio:test-{name}"),
            display_name: name.into(),
            subtitle: name.into(),
            agent: agent.into(),
            shared: false,
            transport: crate::model::Transport::Stdio,
            command: Some("x".into()),
            args: Vec::new(),
            env: std::collections::BTreeMap::new(),
            url: None,
            headers: std::collections::BTreeMap::new(),
            enabled: true,
            divergent: Vec::new(),
            app: None,
            source: crate::model::Provenance::new(file, Some(1)),
            snippet: format!("{{ \"{name}\": {{ \"command\": \"x\" }} }}"),
            normalised: None,
            redacted: Vec::new(),
            read_only: false,
            writable: true,
        }
    }

    /// Kilo declares one server in two files. A plan without the file names both
    /// and stops; a plan with it edits that file and no other.
    #[test]
    fn a_server_declared_twice_needs_its_file() {
        let rows = vec![
            server("brave-search", "kilo", "~/.config/kilo/kilo.json"),
            server(
                "brave-search",
                "kilo",
                "~/Library/Application Support/Code/mcp.json",
            ),
        ];
        let error = pick(&rows, "kilo", "brave-search", None).unwrap_err();
        assert!(error.to_string().contains("declared 2 times"), "{error}");
        assert!(
            error
                .to_string()
                .contains("~/Library/Application Support/Code/mcp.json")
        );

        let chosen = pick(
            &rows,
            "kilo",
            "brave-search",
            Some("~/Library/Application Support/Code/mcp.json"),
        )
        .expect("the named file");
        assert_eq!(
            chosen.source.file,
            "~/Library/Application Support/Code/mcp.json"
        );

        assert!(
            pick(
                &rows,
                "kilo",
                "brave-search",
                Some("~/.config/kilo/other.json")
            )
            .is_err()
        );
    }

    /// One row needs no file: the name is the whole request.
    #[test]
    fn a_server_declared_once_needs_no_file() {
        let rows = vec![server("fetch", "crush", "~/.config/crush/crush.json")];
        assert_eq!(pick(&rows, "crush", "fetch", None).unwrap().name, "fetch");
        assert!(pick(&rows, "crush", "other", None).is_err());
    }

    /// The row keeps the user's `~` form; a caller may send either spelling.
    #[test]
    fn a_file_is_matched_in_either_spelling() {
        assert!(same_file(
            "~/.config/kilo/kilo.json",
            "~/.config/kilo/kilo.json"
        ));
        assert!(same_file(
            "~/a.json",
            &crate::paths::expand("~/a.json").display().to_string()
        ));
        assert!(!same_file(
            "~/.config/kilo/kilo.json",
            "~/.config/kilo/other.json"
        ));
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
    fn vibe_delete_drops_only_the_named_table() {
        let after = delete_toml_sequence(VIBE, "mcp_servers", "linear")
            .expect("valid TOML")
            .expect("the Vibe shape is recognised");

        let doc: toml_edit::DocumentMut = after.parse().expect("still valid TOML");
        let tables = doc
            .get("mcp_servers")
            .and_then(|item| item.as_array_of_tables())
            .expect("still an array of tables");
        assert_eq!(tables.len(), 1);
        assert_eq!(
            tables
                .get(0)
                .and_then(|table| table.get("name"))
                .and_then(|item| item.as_str()),
            Some("fetch")
        );
        // The provider preset survives, and the auth sub-table went with the
        // entry it belonged to.
        assert!(after.contains("[[providers]]\nname = \"mistral\""));
        assert!(!after.contains("LINEAR_API_KEY"), "{after}");
    }

    #[test]
    fn vibe_delete_of_an_unknown_name_is_an_error() {
        let error =
            delete_toml_sequence(VIBE, "mcp_servers", "missing").expect_err("no such server");
        assert!(error.contains("missing"), "{error}");
    }

    #[test]
    fn two_plan_ids_in_one_instant_differ() {
        let a = plan_id();
        let b = plan_id();
        assert_ne!(a, b);
    }

    fn copy(dir: &str, real: &str, symlink: bool, removable: bool) -> SkillCopy {
        SkillCopy {
            dir: dir.into(),
            real_path: real.into(),
            hash: "h".into(),
            bytes: Some(0),
            agents: vec![],
            owners: vec![],
            is_symlink: symlink,
            place: Some(crate::model::CopyPlace::Hub),
            valid: true,
            problem: None,
            mismatch: false,
            disabled: false,
            broken: false,
            removable,
        }
    }

    fn skill_with(copies: Vec<SkillCopy>) -> Skill {
        Skill {
            name: "find-skills".into(),
            description: None,
            state: crate::model::SkillState::Shared,
            copies,
            agents: vec![],
            owners: vec![],
            disabled_in: vec![],
            installed_from: None,
            install_check: None,
            bytes: 0,
            lines: 0,
        }
    }

    /// Delete takes the file and every link that resolves to it, and only those:
    /// an independent copy with other bytes is another file and stays.
    #[cfg(unix)]
    #[test]
    fn a_delete_takes_the_file_and_its_links_only() {
        let dir = scratch("delete-paths");
        let file = dir.join(".agents/skills/find-skills");
        let link = dir.join(".claude/skills/find-skills");
        let other = dir.join(".cherry/skills/find-skills");
        for path in [&file, &other] {
            std::fs::create_dir_all(path).unwrap();
        }
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();

        let text = |path: &std::path::Path| path.display().to_string();
        let skill = skill_with(vec![
            copy(&text(&file), &text(&file), false, true),
            copy(&text(&link), &text(&file), true, true),
            copy(&text(&other), &text(&other), false, true),
        ]);

        let paths = delete_paths(&skill, &skill.copies[1]).expect("all paths are removable");
        assert_eq!(paths.len(), 2, "the file and its link: {paths:?}");
        assert_eq!(paths[0], link, "a link is listed first");
        assert_eq!(paths[1], file, "the file names the plan");
        assert!(
            !paths.iter().any(|path| path.ends_with("cherry")),
            "another file is untouched: {paths:?}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A link outside the agent's own configuration cannot be removed, so the
    /// whole delete is refused: leaving the link would point it at nothing.
    #[test]
    fn a_delete_refuses_when_any_link_is_not_removable() {
        let file = "/tmp/atb-home/.agents/skills/find-skills";
        let link = "/tmp/atb-home/.claude/skills/find-skills";
        let skill = skill_with(vec![
            copy(file, file, false, true),
            copy(link, file, true, false),
        ]);

        let error = delete_paths(&skill, &skill.copies[0]).expect_err("the link is not ours");
        assert!(error.to_string().contains(link), "{error}");
    }

    /// A link inside `$HOME` points at a checkout elsewhere. Removing the link
    /// is allowed; the checkout's files are not Agent Toolbox's to delete.
    #[cfg(unix)]
    #[test]
    fn an_external_source_loses_only_its_link() {
        let dir = scratch("delete-external");
        let link = dir.join(".claude/skills/find-skills");
        let source = dir.join("project/checkout/find-skills");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&source, &link).unwrap();

        let text = |path: &std::path::Path| path.display().to_string();
        let mut link_copy = copy(&text(&link), &text(&source), true, true);
        link_copy.place = Some(CopyPlace::Outside);
        let skill = skill_with(vec![link_copy]);

        let paths = delete_paths(&skill, &skill.copies[0]).expect("the link alone is owned");
        assert_eq!(paths, vec![link], "the checkout stays");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An external directory with no owned link has nothing delete may take.
    #[test]
    fn an_external_source_without_a_link_is_refused() {
        let dir = scratch("delete-external-only");
        let source = dir.join("project/checkout/find-skills");
        std::fs::create_dir_all(&source).unwrap();

        let text = |path: &std::path::Path| path.display().to_string();
        let mut real = copy(&text(&source), &text(&source), false, true);
        real.place = Some(CopyPlace::Outside);
        let skill = skill_with(vec![real]);

        let error = delete_paths(&skill, &skill.copies[0]).expect_err("nothing is owned here");
        assert!(error.to_string().contains("outside"), "{error}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A broken link has no file to remove, so a delete is just its own path.
    #[test]
    fn a_delete_of_a_broken_link_names_only_the_link() {
        let link = "/tmp/atb-home/.kilo/skills/handoff";
        let mut broken = copy(link, "/tmp/atb-home/.kilo/skills/gone", true, true);
        broken.broken = true;
        broken.valid = false;
        broken.place = None;
        let skill = skill_with(vec![broken]);

        let paths = delete_paths(&skill, &skill.copies[0]).expect("a link is removable");
        assert_eq!(paths, vec![PathBuf::from(link)]);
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

    /// The contract the shells share: the write lands (its backup exists) and
    /// the cached snapshot is dropped, so the next read scans the new bytes.
    #[test]
    fn an_apply_writes_then_drops_the_cached_snapshot() {
        let home = scratch("apply-invalidate");
        std::fs::write(
            home.join(".claude.json"),
            r#"{"mcpServers":{"s":{"command":"run"}}}"#,
        )
        .expect("fixture config");
        crate::paths::with_home(&home, || {
            let plans = PendingPlans::new();
            let cache = crate::cache::SnapshotCache::default();
            let before = cache.get_with(crate::scan::scan);
            let view = plans
                .plan("claude", "s", None, false)
                .expect("the fixture row plans");
            let applied = apply_and_invalidate(&plans, &cache, &view.id).expect("the plan applies");
            assert!(
                std::path::Path::new(&applied.backup).exists(),
                "the backup was taken"
            );
            let after = cache.get_with(crate::scan::scan);
            assert!(
                !Arc::ptr_eq(&before, &after),
                "the write dropped the cached snapshot"
            );
            assert!(
                apply_and_invalidate(&plans, &cache, &view.id).is_err(),
                "an id is spent by its apply"
            );
        });
        let _ = std::fs::remove_dir_all(&home);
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
        assert!(
            diff.iter()
                .any(|line| line.text.contains("disabled = true"))
        );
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
