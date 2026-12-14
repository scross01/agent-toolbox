//! The user's own additions and corrections to the registry.
//!
//! The built-in tables are compile-time facts; this file reads
//! `~/.config/agent-toolbox/registry.toml` after them, so a user can add a
//! harness or extend an agent's roots without waiting for a release. The format
//! is TOML because the file is meant to be hand-edited.
//!
//! Three rules keep the overlay from inventing facts:
//!
//! - A path is written `~/…` and stays under `$HOME`; an absolute path, a `..`
//!   segment or an empty remainder is dropped, not guessed at.
//! - A new agent is a real row: its binary or root proves it, like any other.
//! - A source names only registered agents; one unknown owner drops the whole
//!   source, because a server attached to nothing would still be reported.
//!
//! A malformed file leaves the built-ins exactly as they are: the registry is
//! not a scanned configuration, so a typo here is not a finding. The file is
//! read again on every scan, so an edit lands on Rescan without a restart.
//!
//! ```toml
//! [[agents]]
//! id = "my-agent"         # required; lowercase letters, digits, - and _
//! name = "My Agent"       # required
//! kind = "cli"            # cli | desktop | ide; default cli
//! bins = ["my-agent"]     # a name on $PATH, or a ~/… file
//! roots = ["~/.my-agent"] # configuration directories under $HOME
//! app = "My Agent"        # optional macOS bundle name
//! linux_app = ""          # optional Linux desktop entry Name=
//!
//! [[mcp]]
//! path = "~/.my-agent/mcp.json"
//! format = "json"         # json | jsonc | toml | yaml | yaml_list
//! key = "mcpServers"      # empty for a bare server map
//! owners = ["my-agent"]   # every id must name a registry row
//! label = "My Agent"      # optional; the first owner's name by default
//!
//! [[skills]]
//! path = "~/.my-agent/skills"
//! owners = ["my-agent"]
//!
//! [[plugins]]
//! path = "~/.my-agent/plugins.json"
//! format = "json_array"  # json_array | json_map | toml_table | toml_array |
//!                        # yaml_map | yaml_allow_list | toml_allow_list |
//!                        # directory
//! keys = ["plugins"]      # or one `key`
//! disabled_keys = []      # allow-list formats only
//! ignore = []             # directory children that are not plugins
//! manifest = "plugin.json" # directory child must contain this file
//! default_enabled = false # directory child state when the config is silent
//! owners = ["my-agent"]
//!
//! [[hooks]]
//! path = "~/.my-agent/hooks.json"
//! format = "json_nested"  # json_nested | json_flat | json_hook_set |
//!                        # json_directory | toml_nested | toml_flat |
//!                        # toml_array | yaml_nested | yaml_event_directory
//! keys = ["hooks"]
//! owners = ["my-agent"]
//! ```
//!
//! On a built-in id, `name` replaces the label and `bins`/`roots` are added to
//! the declared ones. A new id is a full row.

use super::{
    AgentDef, HookFormat, HookSource, McpFormat, McpSource, PluginFormat, PluginSource,
    ProviderSource, SkillSource, AGENTS, BUILTIN_MCP_SOURCES, HOOK_SOURCES, PLUGIN_SOURCES,
    PROVIDER_SOURCES, SKILL_SOURCES,
};
use crate::model::AgentKind;
use crate::platform::{self, ALL};
use std::collections::BTreeSet;
use std::path::Path;
use std::str::FromStr;
use toml_edit::{DocumentMut, Item, Table};

/// The three tables after the overlay has been applied. Every registry consumer
/// takes `&'static` facts, so the strings a build reads from the file are leaked
/// then; the table itself is dropped when a reload replaces it.
pub struct Merged {
    agents: Vec<AgentDef>,
    mcp: Vec<McpSource>,
    skills: Vec<SkillSource>,
    plugins: Vec<PluginSource>,
    hooks: Vec<HookSource>,
    providers: Vec<ProviderSource>,
}

impl Merged {
    fn built_in() -> Self {
        Self {
            agents: AGENTS.to_vec(),
            mcp: BUILTIN_MCP_SOURCES.to_vec(),
            skills: SKILL_SOURCES.to_vec(),
            plugins: PLUGIN_SOURCES.to_vec(),
            hooks: HOOK_SOURCES.to_vec(),
            providers: PROVIDER_SOURCES.to_vec(),
        }
    }

    /// Every agent row, built-ins and overlay alike.
    pub fn agents(&self) -> &[AgentDef] {
        &self.agents
    }

    /// Every MCP source, built-ins and overlay alike.
    pub fn mcp(&self) -> &[McpSource] {
        &self.mcp
    }

    /// Every skills source, built-ins and overlay alike.
    pub fn skills(&self) -> &[SkillSource] {
        &self.skills
    }

    /// Every plugin source, built-ins and overlay alike.
    pub fn plugins(&self) -> &[PluginSource] {
        &self.plugins
    }

    /// Every hook source, built-ins and overlay alike.
    pub fn hooks(&self) -> &[HookSource] {
        &self.hooks
    }

    /// Every provider source. The overlay does not add provider sources yet;
    /// the table exists so every reader takes the scan's registry, not a global.
    pub fn providers(&self) -> &[ProviderSource] {
        &self.providers
    }
}

#[derive(Default)]
struct Overlay {
    agents: Vec<OverlayAgent>,
    mcp: Vec<OverlayMcp>,
    skills: Vec<OverlaySkill>,
    plugins: Vec<OverlayPlugin>,
    hooks: Vec<OverlayHook>,
}

struct OverlayAgent {
    id: String,
    name: String,
    kind: Option<AgentKind>,
    bins: Vec<String>,
    roots: Vec<String>,
    app: Option<String>,
    linux_app: Option<String>,
}

struct OverlayMcp {
    path: String,
    format: McpFormat,
    key: String,
    owners: Vec<String>,
    label: Option<String>,
}

struct OverlaySkill {
    path: String,
    owners: Vec<String>,
    label: Option<String>,
}

struct OverlayPlugin {
    path: String,
    format: PluginFormat,
    keys: Vec<String>,
    disabled_keys: Vec<String>,
    ignore: Vec<String>,
    manifest: Option<String>,
    default_enabled: Option<bool>,
    owners: Vec<String>,
    label: Option<String>,
}

struct OverlayHook {
    path: String,
    format: HookFormat,
    keys: Vec<String>,
    owners: Vec<String>,
    label: Option<String>,
}

/// Merge the built-ins with the overlay under `dir`, if any.
pub(super) fn merge_at(dir: &Path) -> Merged {
    let overlay = std::fs::read_to_string(dir.join("registry.toml"))
        .ok()
        .and_then(|text| parse(&text));
    match overlay {
        Some(overlay) => apply(Merged::built_in(), overlay),
        None => Merged::built_in(),
    }
}

/// Parse the file. `None` is a file this build cannot read at all, which has
/// the same result as no file: the built-ins stand.
fn parse(text: &str) -> Option<Overlay> {
    let doc = DocumentMut::from_str(text).ok()?;
    let mut overlay = Overlay::default();

    for table in tables(&doc, "agents") {
        let Some(id) = string(table, "id").filter(|id| is_id(id)) else {
            continue;
        };
        let Some(name) = string(table, "name").filter(|name| !name.trim().is_empty()) else {
            continue;
        };
        if overlay.agents.iter().any(|agent| agent.id == id) {
            continue;
        }
        overlay.agents.push(OverlayAgent {
            id,
            name,
            kind: string(table, "kind").and_then(|kind| kind_of(&kind)),
            bins: strings(table, "bins")
                .into_iter()
                .filter_map(|raw| path_or_binary(&raw))
                .collect(),
            roots: strings(table, "roots")
                .into_iter()
                .filter_map(|raw| home_path(&raw))
                .collect(),
            app: string(table, "app").filter(|value| !value.is_empty()),
            linux_app: string(table, "linux_app").filter(|value| !value.is_empty()),
        });
    }

    for table in tables(&doc, "mcp") {
        let Some(path) = string(table, "path").and_then(|raw| home_path(&raw)) else {
            continue;
        };
        let Some(format) = string(table, "format").and_then(|raw| format_of(&raw)) else {
            continue;
        };
        let owners = strings(table, "owners");
        if owners.is_empty() {
            continue;
        }
        overlay.mcp.push(OverlayMcp {
            path,
            format,
            key: string(table, "key").unwrap_or_default(),
            owners,
            label: string(table, "label").filter(|value| !value.is_empty()),
        });
    }

    for table in tables(&doc, "skills") {
        let Some(path) = string(table, "path").and_then(|raw| home_path(&raw)) else {
            continue;
        };
        let owners = strings(table, "owners");
        if owners.is_empty() {
            continue;
        }
        overlay.skills.push(OverlaySkill {
            path,
            owners,
            label: string(table, "label").filter(|value| !value.is_empty()),
        });
    }

    for table in tables(&doc, "plugins") {
        let Some(path) = string(table, "path").and_then(|raw| home_path(&raw)) else {
            continue;
        };
        let Some(format) = string(table, "format").and_then(|raw| plugin_format_of(&raw)) else {
            continue;
        };
        let owners = strings(table, "owners");
        if owners.is_empty() {
            continue;
        }
        let mut keys = strings(table, "keys");
        if keys.is_empty() {
            keys.extend(string(table, "key"));
        }
        overlay.plugins.push(OverlayPlugin {
            path,
            format,
            keys,
            disabled_keys: strings(table, "disabled_keys"),
            ignore: strings(table, "ignore"),
            manifest: string(table, "manifest").filter(|value| !value.is_empty()),
            default_enabled: boolean(table, "default_enabled"),
            owners,
            label: string(table, "label").filter(|value| !value.is_empty()),
        });
    }

    for table in tables(&doc, "hooks") {
        let Some(path) = string(table, "path").and_then(|raw| home_path(&raw)) else {
            continue;
        };
        let Some(format) = string(table, "format").and_then(|raw| hook_format_of(&raw)) else {
            continue;
        };
        let owners = strings(table, "owners");
        if owners.is_empty() {
            continue;
        }
        let mut keys = strings(table, "keys");
        if keys.is_empty() {
            keys.extend(string(table, "key"));
        }
        overlay.hooks.push(OverlayHook {
            path,
            format,
            keys,
            owners,
            label: string(table, "label").filter(|value| !value.is_empty()),
        });
    }

    Some(overlay)
}

fn apply(mut merged: Merged, overlay: Overlay) -> Merged {
    for agent in overlay.agents {
        match merged.agents.iter_mut().find(|row| row.id == agent.id) {
            // A correction: the name is replaced, the bins and roots are added.
            // The surfaces stay the built-in ones; an overlay does not turn a
            // CLI into a desktop app.
            Some(row) => {
                row.name = leak(&agent.name);
                row.bins = append(row.bins, agent.bins);
                row.roots = append_paths(row.roots, agent.roots);
            }
            None => merged.agents.push(AgentDef {
                id: leak(&agent.id),
                name: leak(&agent.name),
                kind: agent.kind.unwrap_or(AgentKind::Cli),
                bins: leak_list(agent.bins),
                roots: leak_paths(agent.roots),
                app: leak(&agent.app.unwrap_or_default()),
                linux_app: leak(&agent.linux_app.unwrap_or_default()),
            }),
        }
    }

    let known: BTreeSet<&'static str> = merged.agents.iter().map(|agent| agent.id).collect();
    let names: Vec<(&'static str, &'static str)> = merged
        .agents
        .iter()
        .map(|agent| (agent.id, agent.name))
        .collect();

    for source in overlay.mcp {
        let owners = owners(&source.owners, &known);
        let Some(owners) = owners else { continue };
        let label = match source.label {
            Some(label) => leak(&label),
            None => label_for(owners, &names),
        };
        merged.mcp.push(McpSource {
            path: common(leak(&source.path)),
            format: source.format,
            key: leak(&source.key),
            owners,
            label,
        });
    }

    for source in overlay.skills {
        let owners = owners(&source.owners, &known);
        let Some(owners) = owners else { continue };
        let label = match source.label {
            Some(label) => leak(&label),
            None => label_for(owners, &names),
        };
        merged.skills.push(SkillSource {
            path: common(leak(&source.path)),
            owners,
            label,
        });
    }

    for source in overlay.plugins {
        let owners = owners(&source.owners, &known);
        let Some(owners) = owners else { continue };
        let label = match source.label {
            Some(label) => leak(&label),
            None => label_for(owners, &names),
        };
        merged.plugins.push(PluginSource {
            path: common(leak(&source.path)),
            format: source.format,
            keys: leak_list(source.keys),
            disabled_keys: leak_list(source.disabled_keys),
            ignore: leak_list(source.ignore),
            manifest: source.manifest.as_deref().map(leak),
            default_enabled: source.default_enabled,
            owners,
            label,
        });
    }

    for source in overlay.hooks {
        let owners = owners(&source.owners, &known);
        let Some(owners) = owners else { continue };
        let label = match source.label {
            Some(label) => leak(&label),
            None => label_for(owners, &names),
        };
        merged.hooks.push(HookSource {
            path: common(leak(&source.path)),
            format: source.format,
            keys: leak_list(source.keys),
            owners,
            label,
        });
    }

    merged
}

/// Every owner must name a row. One unknown owner drops the source: a server or
/// skill attached to an agent that does not exist would be reported without a
/// harness to explain it.
fn owners(raw: &[String], known: &BTreeSet<&'static str>) -> Option<&'static [&'static str]> {
    let mut ids: Vec<&'static str> = Vec::new();
    for owner in raw {
        let found = known.iter().find(|id| **id == owner.as_str())?;
        if !ids.contains(found) {
            ids.push(*found);
        }
    }
    (!ids.is_empty()).then(|| leak_list_refs(ids))
}

fn label_for(
    owners: &'static [&'static str],
    names: &[(&'static str, &'static str)],
) -> &'static str {
    owners
        .first()
        .and_then(|id| {
            names
                .iter()
                .find(|(row, _)| row == id)
                .map(|(_, name)| *name)
        })
        .unwrap_or("User registry")
}

fn append(existing: &'static [&'static str], extra: Vec<String>) -> &'static [&'static str] {
    let mut out: Vec<&'static str> = existing.to_vec();
    for value in extra {
        if out.iter().any(|have| *have == value) {
            continue;
        }
        out.push(leak(&value));
    }
    out.leak()
}

fn append_paths(
    existing: &'static [platform::ScanPath],
    extra: Vec<String>,
) -> &'static [platform::ScanPath] {
    let mut out = existing.to_vec();
    for raw in extra {
        if out.iter().any(|have| have.raw == raw) {
            continue;
        }
        out.push(common(leak(&raw)));
    }
    out.leak()
}

fn leak_paths(raw: Vec<String>) -> &'static [platform::ScanPath] {
    let mut out: Vec<platform::ScanPath> = Vec::new();
    for path in raw {
        out.push(common(leak(&path)));
    }
    out.leak()
}

fn leak_list(values: Vec<String>) -> &'static [&'static str] {
    let out: Vec<&'static str> = values.iter().map(|value| leak(value)).collect();
    out.leak()
}

fn leak_list_refs(values: Vec<&'static str>) -> &'static [&'static str] {
    values.leak()
}

fn common(raw: &'static str) -> platform::ScanPath {
    platform::ScanPath { raw, os: &ALL }
}

fn leak(value: &str) -> &'static str {
    Box::leak(value.to_string().into_boxed_str())
}

// The schema is deliberately small: a field this build does not know is
// ignored, so a file written for a later build still adds what it can.

fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// A configuration path: `~/…`, with no way out and no empty tail.
fn home_path(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let rest = raw.strip_prefix("~/")?;
    if rest.is_empty() {
        return None;
    }
    if rest
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return None;
    }
    Some(raw.to_string())
}

/// A binary is a name on `$PATH` or a `~/…` file; never an absolute path, so
/// the row cannot point outside the user's home by accident.
fn path_or_binary(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if raw.starts_with("~/") {
        return home_path(raw);
    }
    if raw.contains('/') || raw.contains('\\') || raw.contains("..") {
        return None;
    }
    Some(raw.to_string())
}

fn kind_of(raw: &str) -> Option<AgentKind> {
    match raw {
        "cli" => Some(AgentKind::Cli),
        "desktop" => Some(AgentKind::Desktop),
        "ide" => Some(AgentKind::IdeExtension),
        _ => None,
    }
}

fn format_of(raw: &str) -> Option<McpFormat> {
    match raw {
        "json" => Some(McpFormat::Json),
        "jsonc" => Some(McpFormat::Jsonc),
        "toml" => Some(McpFormat::Toml),
        "yaml" => Some(McpFormat::Yaml),
        "yaml_list" => Some(McpFormat::YamlList),
        _ => None,
    }
}

fn plugin_format_of(raw: &str) -> Option<PluginFormat> {
    match raw {
        "json_array" => Some(PluginFormat::JsonArray),
        "json_map" => Some(PluginFormat::JsonMap),
        "toml_table" => Some(PluginFormat::TomlTable),
        "toml_array" => Some(PluginFormat::TomlArray),
        "yaml_map" => Some(PluginFormat::YamlMap),
        "yaml_allow_list" => Some(PluginFormat::YamlAllowList),
        "toml_allow_list" => Some(PluginFormat::TomlAllowList),
        "directory" => Some(PluginFormat::Directory),
        _ => None,
    }
}

fn hook_format_of(raw: &str) -> Option<HookFormat> {
    match raw {
        "json_nested" => Some(HookFormat::JsonNested),
        "json_flat" => Some(HookFormat::JsonFlat),
        "json_hook_set" => Some(HookFormat::JsonHookSet),
        "json_directory" => Some(HookFormat::JsonDirectory),
        "toml_nested" => Some(HookFormat::TomlNested),
        "toml_flat" => Some(HookFormat::TomlFlat),
        "toml_array" => Some(HookFormat::TomlArray),
        "yaml_nested" => Some(HookFormat::YamlNested),
        "yaml_event_directory" => Some(HookFormat::YamlEventDirectory),
        _ => None,
    }
}

fn tables<'a>(doc: &'a DocumentMut, key: &str) -> impl Iterator<Item = &'a Table> {
    doc.get(key)
        .and_then(Item::as_array_of_tables)
        .map(|tables| tables.iter())
        .into_iter()
        .flatten()
}

fn string(table: &Table, key: &str) -> Option<String> {
    table.get(key).and_then(Item::as_str).map(str::to_string)
}

fn strings(table: &Table, key: &str) -> Vec<String> {
    table
        .get(key)
        .and_then(Item::as_array)
        .map(|array| {
            array
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn boolean(table: &Table, key: &str) -> Option<bool> {
    table.get(key).and_then(Item::as_bool)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("atb-registry-overlay-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch directory");
        dir
    }

    fn with_overlay(tag: &str, body: &str) -> Merged {
        let dir = dir(tag);
        fs::write(dir.join("registry.toml"), body).expect("overlay file");
        merge_at(&dir)
    }

    /// Every reader takes the scan's table: the provider table mirrors the
    /// built-ins even when the overlay adds no provider source.
    #[test]
    fn the_provider_table_mirrors_the_built_ins() {
        let merged = with_overlay("providers", "");
        assert_eq!(merged.providers().len(), PROVIDER_SOURCES.len());
    }

    #[test]
    fn an_overlay_adds_a_harness_and_its_sources() {
        let merged = with_overlay(
            "add",
            r#"
[[agents]]
id = "demo"
name = "Demo Agent"
kind = "cli"
bins = ["demo"]
roots = ["~/.demo"]

[[mcp]]
path = "~/.demo/mcp.json"
format = "json"
key = "mcpServers"
owners = ["demo"]

[[skills]]
path = "~/.demo/skills"
owners = ["demo"]
"#,
        );

        let agent = merged
            .agents
            .iter()
            .find(|agent| agent.id == "demo")
            .expect("the overlay agent is in the table");
        assert_eq!(agent.name, "Demo Agent");
        assert_eq!(agent.bins, ["demo"]);
        assert_eq!(agent.roots[0].raw, "~/.demo");
        assert!(agent.roots[0].applies_here());

        let mcp = merged
            .mcp
            .iter()
            .find(|source| source.path.raw == "~/.demo/mcp.json")
            .expect("the overlay source is in the table");
        assert_eq!(mcp.owners, ["demo"]);
        assert_eq!(mcp.key, "mcpServers");
        assert_eq!(mcp.label, "Demo Agent");

        let skills = merged
            .skills
            .iter()
            .find(|source| source.path.raw == "~/.demo/skills")
            .expect("the overlay skills directory is in the table");
        assert_eq!(skills.owners, ["demo"]);
    }

    #[test]
    fn an_overlay_adds_plugin_and_hook_sources() {
        let merged = with_overlay(
            "extensions",
            r#"
[[agents]]
id = "demo"
name = "Demo Agent"
roots = ["~/.demo"]

[[plugins]]
path = "~/.demo/plugins.json"
format = "json_array"
keys = ["plugins"]
owners = ["demo"]

[[hooks]]
path = "~/.demo/hooks.json"
format = "json_flat"
key = "hooks"
owners = ["demo"]

[[plugins]]
path = "~/.demo/other.json"
format = "json_map"
keys = ["plugins"]
owners = ["nobody"]
"#,
        );

        let plugin = merged
            .plugins
            .iter()
            .find(|source| source.path.raw == "~/.demo/plugins.json")
            .expect("the overlay plugin source is in the table");
        assert_eq!(plugin.owners, ["demo"]);
        assert_eq!(plugin.keys, ["plugins"]);
        assert_eq!(plugin.format, PluginFormat::JsonArray);
        assert_eq!(plugin.label, "Demo Agent");

        let hook = merged
            .hooks
            .iter()
            .find(|source| source.path.raw == "~/.demo/hooks.json")
            .expect("the overlay hook source is in the table");
        assert_eq!(hook.owners, ["demo"]);
        assert_eq!(hook.keys, ["hooks"]);
        assert_eq!(hook.format, HookFormat::JsonFlat);

        assert!(
            !merged
                .plugins
                .iter()
                .any(|source| source.path.raw == "~/.demo/other.json"),
            "a source with an unknown owner is dropped"
        );
    }

    #[test]
    fn an_overlay_extends_a_built_in_agent_and_keeps_its_other_fields() {
        let built = merged_agent("claude");
        let merged = with_overlay(
            "extend",
            r#"
[[agents]]
id = "claude"
name = "Claude Code"
roots = ["~/.claude-extra"]
"#,
        );
        let agent = merged
            .agents
            .iter()
            .find(|agent| agent.id == "claude")
            .expect("the built-in stays");
        assert!(
            agent.roots.iter().any(|root| root.raw == "~/.claude-extra"),
            "the added root is present"
        );
        assert!(
            agent.roots.iter().any(|root| root.raw == built[0]),
            "the built-in roots stay"
        );
        assert_eq!(agent.app, "Claude", "the desktop surface is unchanged");
    }

    /// The built-in roots of Claude, read from the static table so the test does
    /// not depend on the merged table it is checking.
    fn merged_agent(id: &str) -> Vec<&'static str> {
        AGENTS
            .iter()
            .find(|agent| agent.id == id)
            .expect("a built-in agent")
            .roots
            .iter()
            .map(|root| root.raw)
            .collect()
    }

    #[test]
    fn unsafe_paths_and_unknown_owners_are_refused() {
        let merged = with_overlay(
            "refuse",
            r#"
[[agents]]
id = "demo"
name = "Demo"
roots = ["/etc/demo", "~/.demo/../escape", "~/.demo"]

[[mcp]]
path = "/etc/passwd"
format = "json"
owners = ["demo"]

[[mcp]]
path = "~/.demo/mcp.json"
format = "json"
owners = ["nobody"]

[[skills]]
path = "~/.demo/skills"
owners = ["nobody"]
"#,
        );

        let agent = merged
            .agents
            .iter()
            .find(|agent| agent.id == "demo")
            .expect("the agent survives its bad roots");
        assert_eq!(
            agent.roots.iter().map(|root| root.raw).collect::<Vec<_>>(),
            ["~/.demo"]
        );
        assert!(
            !merged.mcp.iter().any(|source| source.owners == ["nobody"]),
            "a source with an unknown owner is dropped"
        );
        assert!(
            !merged
                .mcp
                .iter()
                .any(|source| source.path.raw == "/etc/passwd"),
            "an absolute path is refused"
        );
        assert!(merged
            .skills
            .iter()
            .all(|source| source.owners != ["nobody"]));
    }

    #[test]
    fn a_malformed_file_leaves_the_built_ins_alone() {
        let merged = with_overlay("broken", "[[agents]\nid = ");
        assert_eq!(merged.agents.len(), AGENTS.len());
        assert_eq!(merged.mcp.len(), BUILTIN_MCP_SOURCES.len());
        assert_eq!(merged.skills.len(), SKILL_SOURCES.len());
    }

    #[test]
    fn a_duplicate_id_is_added_once() {
        let merged = with_overlay(
            "duplicate",
            r#"
[[agents]]
id = "demo"
name = "Demo"

[[agents]]
id = "demo"
name = "Demo Again"
"#,
        );
        let count = merged
            .agents
            .iter()
            .filter(|agent| agent.id == "demo")
            .count();
        assert_eq!(count, 1);
        assert_eq!(
            merged
                .agents
                .iter()
                .find(|agent| agent.id == "demo")
                .map(|agent| agent.name),
            Some("Demo")
        );
    }

    #[test]
    fn a_missing_file_keeps_the_built_ins() {
        let merged = merge_at(&dir("missing"));
        assert_eq!(merged.agents.len(), AGENTS.len());
        assert_eq!(merged.mcp.len(), BUILTIN_MCP_SOURCES.len());
        assert_eq!(merged.skills.len(), SKILL_SOURCES.len());
    }
}
