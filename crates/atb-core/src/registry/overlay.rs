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
//! A malformed file leaves the built-ins exactly as they are, and the refusal
//! is reported to the scan as a finding. The file is read again on every scan,
//! so an edit lands on Rescan without a restart.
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
//! roles = ["harness", "orchestrator"] # optional; harness | orchestrator
//! hosts = ["opencode"]    # optional capability hosts; must name registry rows
//!
//! [[mcp]]
//! path = "~/.my-agent/mcp.json"
//! format = "json"         # json | jsonc | toml | yaml | yaml_list | hocon | t3_json | freemilk_json | zero_json | bionic_json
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
//!                        # directory | nested_directory | vscode_installed |
//!                        # paseo_json | zero_directory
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
//!                        # toml_array | yaml_nested | yaml_event_directory |
//!                        # zero_json
//! keys = ["hooks"]
//! owners = ["my-agent"]
//!
//! [[usage_aliases]]
//! from = "agents-view-name" # required; the name Agents View reports
//! to = "my-agent"           # required; a row in the merged registry
//! ```
//!
//! On a built-in id, `name` replaces the label and `bins`/`roots` are added to
//! the declared ones. A new id is a full row. A usage alias maps another
//! product's harness label onto a registry row and reads nothing; it is applied
//! after every agent is merged, so it may target one this same file adds.

use super::shared_sources::{
    SHARED_HOOKS, SHARED_MCP, SHARED_PLUGINS, SHARED_PROVIDERS, SHARED_SKILLS,
};
use super::{
    HARNESSES, Harness, HookFormat, HookSource, McpFormat, McpSource, PluginFormat, PluginSource,
    ProviderSource, SkillSource,
};
use crate::model::{AgentKind, AgentRole};
use crate::platform::{self, ALL};
use std::collections::BTreeSet;
use std::path::Path;
use std::str::FromStr;
use toml_edit::{DocumentMut, Item, Table};

/// The three tables after the overlay has been applied. Every registry consumer
/// takes `&'static` facts, so the strings a build reads from the file are leaked
/// then; the table itself is dropped when a reload replaces it.
pub struct Merged {
    agents: Vec<Harness>,
    usage_aliases: Vec<(&'static str, &'static str)>,
    mcp: Vec<McpSource>,
    skills: Vec<SkillSource>,
    plugins: Vec<PluginSource>,
    hooks: Vec<HookSource>,
    providers: Vec<ProviderSource>,
    problems: Vec<OverlayProblem>,
}

/// One thing `registry.toml` said that this build could not use. Surfaced as a
/// finding: a user edit that silently did nothing is the failure this type
/// exists to prevent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayProblem {
    /// Which finding it becomes: a whole file that did not parse, or one entry.
    pub kind: ProblemKind,
    /// 1-based line, when the parser can name it.
    pub line: Option<usize>,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    Unparseable,
    EntryRefused,
}

/// Built-in sources, assembled in deterministic order: each harness's owned
/// rows in `HARNESSES` order, then the shared rows.
fn assemble_mcp() -> Vec<McpSource> {
    let mut v = Vec::new();
    for h in HARNESSES {
        v.extend_from_slice(h.mcp_owned);
    }
    v.extend_from_slice(SHARED_MCP);
    v
}

fn assemble_skills() -> Vec<SkillSource> {
    let mut v = Vec::new();
    for h in HARNESSES {
        v.extend_from_slice(h.skill_owned);
    }
    v.extend_from_slice(SHARED_SKILLS);
    v
}

fn assemble_providers() -> Vec<ProviderSource> {
    let mut v = Vec::new();
    for h in HARNESSES {
        v.extend_from_slice(h.provider_owned);
    }
    v.extend_from_slice(SHARED_PROVIDERS);
    v
}

fn assemble_plugins() -> Vec<PluginSource> {
    let mut v = Vec::new();
    for h in HARNESSES {
        v.extend_from_slice(h.plugin_owned);
    }
    v.extend_from_slice(SHARED_PLUGINS);
    v
}

fn assemble_hooks() -> Vec<HookSource> {
    let mut v = Vec::new();
    for h in HARNESSES {
        v.extend_from_slice(h.hook_owned);
    }
    v.extend_from_slice(SHARED_HOOKS);
    v
}

impl Merged {
    pub(super) fn built_in() -> Self {
        Self {
            agents: HARNESSES.to_vec(),
            usage_aliases: HARNESSES
                .iter()
                .flat_map(|h| h.usage_aliases.iter().copied())
                .collect(),
            mcp: assemble_mcp(),
            skills: assemble_skills(),
            plugins: assemble_plugins(),
            hooks: assemble_hooks(),
            providers: assemble_providers(),
            problems: Vec::new(),
        }
    }

    /// Every agent row, built-ins and overlay alike.
    pub fn agents(&self) -> &[Harness] {
        &self.agents
    }

    /// The effective Agents View name → registry id list, user aliases first.
    pub fn usage_aliases(&self) -> &[(&'static str, &'static str)] {
        &self.usage_aliases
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

    /// What `registry.toml` said that could not be used, in file order. One
    /// entry per refused table or unreadable file; the scan turns each into a
    /// finding.
    pub fn problems(&self) -> &[OverlayProblem] {
        &self.problems
    }
}

#[derive(Default)]
struct Overlay {
    agents: Vec<OverlayAgent>,
    mcp: Vec<OverlayMcp>,
    skills: Vec<OverlaySkill>,
    plugins: Vec<OverlayPlugin>,
    hooks: Vec<OverlayHook>,
    usage_aliases: Vec<OverlayAlias>,
}

struct OverlayAlias {
    from: String,
    to: String,
    /// The `[[usage_aliases]]` header's line, kept so `apply` can name it.
    line: Option<usize>,
}

struct OverlayAgent {
    id: String,
    name: String,
    kind: Option<AgentKind>,
    bins: Vec<String>,
    roots: Vec<String>,
    app: Option<String>,
    linux_app: Option<String>,
    roles: Option<Vec<AgentRole>>,
    hosts: Vec<String>,
    /// The `[[agents]]` header's line, kept so `apply` can name it.
    line: Option<usize>,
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
    let text = match std::fs::read_to_string(dir.join("registry.toml")) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Merged::built_in();
        }
        Err(error) => {
            let mut merged = Merged::built_in();
            merged.problems.push(OverlayProblem {
                kind: ProblemKind::Unparseable,
                line: None,
                message: format!("registry.toml could not be read: {error}"),
            });
            return merged;
        }
    };
    let parsed = parse(&text);
    let mut problems = parsed.problems;
    let mut merged = apply(Merged::built_in(), parsed.overlay, &mut problems);
    merged.problems = problems;
    merged
}

/// One parse: the overlay it could read, and everything it had to refuse.
struct Parsed {
    overlay: Overlay,
    problems: Vec<OverlayProblem>,
}

/// 1-based line of a byte span in the file text.
fn line_of(text: &str, span: Option<std::ops::Range<usize>>) -> Option<usize> {
    let span = span?;
    let end = span.start.min(text.len());
    Some(text.get(..end)?.matches('\n').count() + 1)
}

/// 1-based line of the `index`th `[[name]]` header, when the file text has
/// that many. Parsed tables carry no usable span, so the header is found in
/// the text; a file without the standard spelling reports no line.
fn table_line(text: &str, name: &str, index: usize) -> Option<usize> {
    let needle = format!("[[{name}]]");
    let at = text.match_indices(&needle).nth(index)?.0;
    Some(text.get(..at)?.matches('\n').count() + 1)
}

/// Record one refused table, with the line its header starts on.
fn refuse(
    problems: &mut Vec<OverlayProblem>,
    text: &str,
    at: (&str, usize),
    message: impl Into<String>,
) {
    let (name, index) = at;
    problems.push(OverlayProblem {
        kind: ProblemKind::EntryRefused,
        line: table_line(text, name, index),
        message: message.into(),
    });
}

/// Parse the file. A file this build cannot read at all yields no overlay and
/// one problem: the built-ins stand, and the user is told why.
fn parse(text: &str) -> Parsed {
    let mut problems = Vec::new();
    let doc = match DocumentMut::from_str(text) {
        Ok(doc) => doc,
        Err(error) => {
            problems.push(OverlayProblem {
                kind: ProblemKind::Unparseable,
                line: line_of(text, error.span()),
                message: format!("registry.toml does not parse: {error}"),
            });
            return Parsed {
                overlay: Overlay::default(),
                problems,
            };
        }
    };
    let mut overlay = Overlay::default();

    for (index, table) in tables(&doc, "agents").enumerate() {
        let Some(id) = string(table, "id").filter(|id| is_id(id)) else {
            refuse(
                &mut problems,
                text,
                ("agents", index),
                "[[agents]] needs an `id` of letters, digits, `_` or `-`",
            );
            continue;
        };
        let Some(name) = string(table, "name").filter(|name| !name.trim().is_empty()) else {
            refuse(
                &mut problems,
                text,
                ("agents", index),
                format!("[[agents]] `{id}` needs a `name`"),
            );
            continue;
        };
        if overlay.agents.iter().any(|agent| agent.id == id) {
            // The first declaration wins; a duplicate is not an error.
            continue;
        }
        let mut bins = Vec::new();
        for raw in strings(table, "bins") {
            match path_or_binary(&raw) {
                Some(binary) => bins.push(binary),
                None => refuse(
                    &mut problems,
                    text,
                    ("agents", index),
                    format!(
                        "[[agents]] `{id}`: binary `{raw}` is not a name on PATH or a ~/… file"
                    ),
                ),
            }
        }
        let mut roots = Vec::new();
        for raw in strings(table, "roots") {
            match home_path(&raw) {
                Some(root) => roots.push(root),
                None => refuse(
                    &mut problems,
                    text,
                    ("agents", index),
                    format!("[[agents]] `{id}`: root `{raw}` is not a ~/… path"),
                ),
            }
        }
        if table.contains_key("host_sources") || table.contains_key("host_source") {
            refuse(
                &mut problems,
                text,
                ("agents", index),
                format!("[[agents]] `{id}`: host source readers are built-in only"),
            );
            continue;
        }
        let mut roles = None;
        if table.contains_key("roles") {
            let raw = strings(table, "roles");
            let mut parsed: Vec<AgentRole> = Vec::new();
            let mut ok = !raw.is_empty();
            for word in &raw {
                match role_of(word) {
                    Some(role) => {
                        if !parsed.contains(&role) {
                            parsed.push(role);
                        }
                    }
                    None => ok = false,
                }
            }
            if !ok {
                refuse(
                    &mut problems,
                    text,
                    ("agents", index),
                    format!("[[agents]] `{id}`: `roles` takes `harness` and/or `orchestrator`"),
                );
                continue;
            }
            roles = Some(parsed);
        }
        overlay.agents.push(OverlayAgent {
            id,
            name,
            kind: string(table, "kind").and_then(|kind| kind_of(&kind)),
            bins,
            roots,
            app: string(table, "app").filter(|value| !value.is_empty()),
            linux_app: string(table, "linux_app").filter(|value| !value.is_empty()),
            roles,
            hosts: strings(table, "hosts"),
            line: table_line(text, "agents", index),
        });
    }

    for (index, table) in tables(&doc, "mcp").enumerate() {
        let Some(path) = string(table, "path").and_then(|raw| home_path(&raw)) else {
            refuse(
                &mut problems,
                text,
                ("mcp", index),
                "[[mcp]] needs a `path` that is a ~/… path",
            );
            continue;
        };
        let Some(format) = string(table, "format").and_then(|raw| format_of(&raw)) else {
            refuse(
                &mut problems,
                text,
                ("mcp", index),
                "[[mcp]] needs a known `format`",
            );
            continue;
        };
        let owners = strings(table, "owners");
        if owners.is_empty() {
            refuse(
                &mut problems,
                text,
                ("mcp", index),
                "[[mcp]] names no `owners`",
            );
            continue;
        }
        let source = OverlayMcp {
            path,
            format,
            key: string(table, "key").unwrap_or_default(),
            owners,
            label: string(table, "label").filter(|value| !value.is_empty()),
        };
        // The same declaration twice is one source, not two reads.
        if overlay.mcp.iter().any(|seen| {
            seen.path == source.path
                && seen.format == source.format
                && seen.key == source.key
                && seen.owners == source.owners
        }) {
            continue;
        }
        overlay.mcp.push(source);
    }

    for (index, table) in tables(&doc, "skills").enumerate() {
        let Some(path) = string(table, "path").and_then(|raw| home_path(&raw)) else {
            refuse(
                &mut problems,
                text,
                ("skills", index),
                "[[skills]] needs a `path` that is a ~/… path",
            );
            continue;
        };
        let owners = strings(table, "owners");
        if owners.is_empty() {
            refuse(
                &mut problems,
                text,
                ("skills", index),
                "[[skills]] names no `owners`",
            );
            continue;
        }
        let source = OverlaySkill {
            path,
            owners,
            label: string(table, "label").filter(|value| !value.is_empty()),
        };
        if overlay
            .skills
            .iter()
            .any(|seen| seen.path == source.path && seen.owners == source.owners)
        {
            continue;
        }
        overlay.skills.push(source);
    }

    for (index, table) in tables(&doc, "plugins").enumerate() {
        let Some(path) = string(table, "path").and_then(|raw| home_path(&raw)) else {
            refuse(
                &mut problems,
                text,
                ("plugins", index),
                "[[plugins]] needs a `path` that is a ~/… path",
            );
            continue;
        };
        let Some(format) = string(table, "format").and_then(|raw| plugin_format_of(&raw)) else {
            refuse(
                &mut problems,
                text,
                ("plugins", index),
                "[[plugins]] needs a known `format`",
            );
            continue;
        };
        let owners = strings(table, "owners");
        if owners.is_empty() {
            refuse(
                &mut problems,
                text,
                ("plugins", index),
                "[[plugins]] names no `owners`",
            );
            continue;
        }
        let mut keys = strings(table, "keys");
        if keys.is_empty() {
            keys.extend(string(table, "key"));
        }
        let source = OverlayPlugin {
            path,
            format,
            keys,
            disabled_keys: strings(table, "disabled_keys"),
            ignore: strings(table, "ignore"),
            manifest: string(table, "manifest").filter(|value| !value.is_empty()),
            default_enabled: boolean(table, "default_enabled"),
            owners,
            label: string(table, "label").filter(|value| !value.is_empty()),
        };
        if overlay.plugins.iter().any(|seen| {
            seen.path == source.path && seen.format == source.format && seen.owners == source.owners
        }) {
            continue;
        }
        overlay.plugins.push(source);
    }

    for (index, table) in tables(&doc, "hooks").enumerate() {
        let Some(path) = string(table, "path").and_then(|raw| home_path(&raw)) else {
            refuse(
                &mut problems,
                text,
                ("hooks", index),
                "[[hooks]] needs a `path` that is a ~/… path",
            );
            continue;
        };
        let Some(format) = string(table, "format").and_then(|raw| hook_format_of(&raw)) else {
            refuse(
                &mut problems,
                text,
                ("hooks", index),
                "[[hooks]] needs a known `format`",
            );
            continue;
        };
        let owners = strings(table, "owners");
        if owners.is_empty() {
            refuse(
                &mut problems,
                text,
                ("hooks", index),
                "[[hooks]] names no `owners`",
            );
            continue;
        }
        let mut keys = strings(table, "keys");
        if keys.is_empty() {
            keys.extend(string(table, "key"));
        }
        let source = OverlayHook {
            path,
            format,
            keys,
            owners,
            label: string(table, "label").filter(|value| !value.is_empty()),
        };
        if overlay.hooks.iter().any(|seen| {
            seen.path == source.path && seen.format == source.format && seen.owners == source.owners
        }) {
            continue;
        }
        overlay.hooks.push(source);
    }

    for (index, table) in tables(&doc, "usage_aliases").enumerate() {
        let from = string(table, "from")
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let Some(from) = from else {
            refuse(
                &mut problems,
                text,
                ("usage_aliases", index),
                "[[usage_aliases]] needs a non-empty `from`",
            );
            continue;
        };
        let to = string(table, "to")
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let Some(to) = to else {
            refuse(
                &mut problems,
                text,
                ("usage_aliases", index),
                format!("[[usage_aliases]] `{from}` needs a non-empty `to`"),
            );
            continue;
        };
        overlay.usage_aliases.push(OverlayAlias {
            from,
            to,
            line: table_line(text, "usage_aliases", index),
        });
    }

    Parsed { overlay, problems }
}

fn apply(mut merged: Merged, overlay: Overlay, problems: &mut Vec<OverlayProblem>) -> Merged {
    // A host id may name a built-in row or one this same file adds; an
    // unknown id refuses the entry whole, never a silent drop.
    let candidates: BTreeSet<String> = merged
        .agents
        .iter()
        .map(|agent| agent.id.to_string())
        .chain(overlay.agents.iter().map(|agent| agent.id.clone()))
        .collect();
    for agent in overlay.agents {
        if let Some(bad) = agent.hosts.iter().find(|host| !candidates.contains(*host)) {
            problems.push(OverlayProblem {
                kind: ProblemKind::EntryRefused,
                line: agent.line,
                message: format!("[[agents]] `{}`: `{bad}` is not a registry row", agent.id),
            });
            continue;
        }
        match merged.agents.iter_mut().find(|row| row.id == agent.id) {
            // A correction: the name is replaced, the bins and roots are added.
            // The surfaces stay the built-in ones; an overlay does not turn a
            // CLI into a desktop app. `roles` replaces the built-in roles; `hosts`
            // is appended to the built-in capability list. Host source readers
            // never come from the overlay.
            Some(row) => {
                row.name = leak(&agent.name);
                row.bins = append(row.bins, agent.bins);
                row.roots = append_paths(row.roots, agent.roots);
                if let Some(roles) = agent.roles {
                    row.roles = leak_roles(roles);
                }
                row.hosts = append(row.hosts, agent.hosts);
            }
            None => merged.agents.push(Harness {
                id: leak(&agent.id),
                name: leak(&agent.name),
                kind: agent.kind.unwrap_or(AgentKind::Cli),
                bins: leak_list(agent.bins),
                roots: leak_paths(agent.roots),
                app: leak(&agent.app.unwrap_or_default()),
                linux_app: leak(&agent.linux_app.unwrap_or_default()),
                discontinued: false,
                roles: agent.roles.map(leak_roles).unwrap_or(&[AgentRole::Harness]),
                hosts: leak_list(agent.hosts),
                host_sources: &[],
                desktop_roots: &[],
                vendor_mcp_cli: None,
                usage_aliases: &[],
                mcp_owned: &[],
                skill_owned: &[],
                provider_owned: &[],
                plugin_owned: &[],
                hook_owned: &[],
            }),
        }
    }

    let known: BTreeSet<&'static str> = merged.agents.iter().map(|agent| agent.id).collect();
    let names: Vec<(&'static str, &'static str)> = merged
        .agents
        .iter()
        .map(|agent| (agent.id, agent.name))
        .collect();

    // A usage alias is validated after every agent is merged, so it may target
    // an agent this same file adds. The user's list is consulted before the
    // built-in one, so it is stored first.
    let mut accepted: Vec<(&'static str, &'static str)> = Vec::new();
    let builtin_aliases = merged.usage_aliases.clone();
    // Every name some alias claims as a source. A target that is one of these
    // would need a second hop, and resolution never takes one.
    let declared: BTreeSet<&str> = overlay
        .usage_aliases
        .iter()
        .map(|alias| alias.from.as_str())
        .chain(builtin_aliases.iter().map(|(from, _)| *from))
        .collect();
    for alias in &overlay.usage_aliases {
        let (from, to) = (alias.from.as_str(), alias.to.as_str());
        if let Some((_, first)) = accepted.iter().find(|(seen, _)| *seen == from) {
            // First accepted declaration wins. An identical repeat is the same
            // alias; a conflicting one is refused, never silently overridden.
            if *first != to {
                problems.push(OverlayProblem {
                    kind: ProblemKind::EntryRefused,
                    line: alias.line,
                    message: format!(
                        "[[usage_aliases]] `{from}` is already mapped to `{first}`; `{to}` is refused"
                    ),
                });
            }
            continue;
        }
        if from == to {
            // An identity alias is a no-op, except that it cancels a built-in
            // mapping: with user-first order that is the only way to undo one
            // without a release.
            let cancels = builtin_aliases
                .iter()
                .any(|(builtin, target)| *builtin == from && *target != to);
            if !cancels {
                problems.push(OverlayProblem {
                    kind: ProblemKind::EntryRefused,
                    line: alias.line,
                    message: format!(
                        "[[usage_aliases]] `{from}` -> `{to}` changes nothing; an alias must rename"
                    ),
                });
                continue;
            }
        } else if !known.contains(to) {
            problems.push(OverlayProblem {
                kind: ProblemKind::EntryRefused,
                line: alias.line,
                message: format!(
                    "[[usage_aliases]] `{from}` -> `{to}`: `{to}` is not a registry row"
                ),
            });
            continue;
        } else if declared.contains(to) {
            problems.push(OverlayProblem {
                kind: ProblemKind::EntryRefused,
                line: alias.line,
                message: format!(
                    "[[usage_aliases]] `{from}` -> `{to}`: `{to}` is itself an alias source; name the final registry id"
                ),
            });
            continue;
        }
        accepted.push((leak(from), leak(to)));
    }
    accepted.extend(std::mem::take(&mut merged.usage_aliases));
    merged.usage_aliases = accepted;

    for source in overlay.mcp {
        let Some(owners) = owners(&source.owners, &known) else {
            refused_owners(problems, "mcp", &source.owners);
            continue;
        };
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
        let Some(owners) = owners(&source.owners, &known) else {
            refused_owners(problems, "skills", &source.owners);
            continue;
        };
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
        let Some(owners) = owners(&source.owners, &known) else {
            refused_owners(problems, "plugins", &source.owners);
            continue;
        };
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
        let Some(owners) = owners(&source.owners, &known) else {
            refused_owners(problems, "hooks", &source.owners);
            continue;
        };
        let label = match source.label {
            Some(label) => leak(&label),
            None => label_for(owners, &names),
        };
        merged.hooks.push(HookSource {
            path: common(leak(&source.path)),
            format: source.format,
            keys: leak_list(source.keys),
            ignore: &[],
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

/// Record a source whose `owners` names something that is not a registry row.
/// The source is refused whole and the refusal is reported, never silent.
fn refused_owners(problems: &mut Vec<OverlayProblem>, table: &str, owners: &[String]) {
    problems.push(OverlayProblem {
        kind: ProblemKind::EntryRefused,
        line: None,
        message: format!(
            "a [[{table}]] source names an owner that is not a registry row: {}",
            owners.join(", ")
        ),
    });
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

fn leak_roles(values: Vec<AgentRole>) -> &'static [AgentRole] {
    Box::leak(values.into_boxed_slice())
}

fn common(raw: &'static str) -> platform::ScanPath {
    platform::ScanPath { raw, os: &ALL }
}

fn leak(value: &str) -> &'static str {
    Box::leak(value.to_string().into_boxed_str())
}

// The schema is deliberately small: a field this build does not know is
// ignored, so a file written for a later build still adds what it can.

fn role_of(raw: &str) -> Option<AgentRole> {
    match raw.trim() {
        "harness" => Some(AgentRole::Harness),
        "orchestrator" => Some(AgentRole::Orchestrator),
        _ => None,
    }
}

fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// A configuration path: `~/…`, with no way out and no empty tail.
fn home_path(raw: &str) -> Option<String> {
    let raw = raw.trim();
    // Registry paths are written with '/' on every platform (see platform.rs);
    // a backslash is never a separator here, only a way to smuggle `..\`.
    if raw.contains('\\') {
        return None;
    }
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
        "hocon" => Some(McpFormat::Hocon),
        "t3_json" => Some(McpFormat::T3Json),
        "freemilk_json" => Some(McpFormat::FreeMilkJson),
        "zero_json" => Some(McpFormat::ZeroJson),
        "bionic_json" => Some(McpFormat::BionicJson),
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
        "nested_directory" => Some(PluginFormat::NestedDirectory),
        "vscode_installed" => Some(PluginFormat::VsCodeInstalled),
        "paseo_json" => Some(PluginFormat::PaseoJson),
        "zero_directory" => Some(PluginFormat::ZeroDirectory),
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
        "zero_json" => Some(HookFormat::ZeroJson),
        _ => None,
    }
}

fn tables<'a>(doc: &'a DocumentMut, key: &str) -> impl Iterator<Item = &'a Table> + use<'a> {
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
    use crate::registry::usage_agent_id_in;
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

    /// Every owned and shared row names real harness ids, and single-owner rows
    /// sit on their owning harness rather than in `shared_sources.rs`.
    #[test]
    fn every_assembled_source_is_on_its_declared_owner() {
        let known: std::collections::BTreeSet<&str> = HARNESSES.iter().map(|h| h.id).collect();
        for h in HARNESSES {
            for s in h.mcp_owned {
                assert_eq!(s.owners, [h.id], "MCP source on the wrong harness");
            }
            for s in h.skill_owned {
                assert_eq!(s.owners, [h.id], "skill source on the wrong harness");
            }
            for s in h.plugin_owned {
                assert_eq!(s.owners, [h.id], "plugin source on the wrong harness");
            }
            for s in h.hook_owned {
                assert_eq!(s.owners, [h.id], "hook source on the wrong harness");
            }
            for s in h.provider_owned {
                assert_eq!(s.agent, h.id, "provider source on the wrong harness");
            }
        }
        let check_shared = |name: &str, owners: &[&str]| {
            assert!(
                owners.is_empty() || owners.len() > 1,
                "single-owner {name} source sits in shared_sources.rs"
            );
            for id in owners {
                assert!(known.contains(id), "{name} source names unknown id {id:?}");
            }
        };
        for s in SHARED_MCP {
            check_shared("MCP", s.owners);
        }
        for s in SHARED_SKILLS {
            check_shared("skill", s.owners);
        }
        for s in SHARED_PLUGINS {
            check_shared("plugin", s.owners);
        }
        for s in SHARED_HOOKS {
            check_shared("hook", s.owners);
        }
        // Provider sources carry one `agent` each, so none are shared.
        assert!(SHARED_PROVIDERS.is_empty());
    }

    /// Pin the assembled table counts and deterministic order (`HARNESSES`
    /// order, then `SHARED_*` order), keying every field so no duplicate path
    /// can hide a dropped or re-owned row.
    #[test]
    fn assembled_sources_keep_their_counts_and_deterministic_order() {
        fn mcp_key(s: &McpSource) -> String {
            format!(
                "{:?}|{:?}|{:?}|{:?}|{:?}",
                s.path, s.format, s.key, s.owners, s.label
            )
        }
        fn skill_key(s: &SkillSource) -> String {
            format!("{:?}|{:?}|{:?}", s.path, s.owners, s.label)
        }
        fn provider_key(s: &ProviderSource) -> String {
            format!(
                "{:?}|{:?}|{:?}|{:?}|{:?}",
                s.path, s.format, s.agent, s.auth_path, s.label
            )
        }
        fn plugin_key(s: &PluginSource) -> String {
            format!(
                "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
                s.path,
                s.format,
                s.keys,
                s.disabled_keys,
                s.ignore,
                s.manifest,
                s.default_enabled,
                s.owners,
                s.label
            )
        }
        fn hook_key(s: &HookSource) -> String {
            format!(
                "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
                s.path, s.format, s.keys, s.ignore, s.owners, s.label
            )
        }

        let mcp = assemble_mcp();
        assert_eq!(
            mcp.iter().map(mcp_key).collect::<Vec<_>>(),
            HARNESSES
                .iter()
                .flat_map(|h| h.mcp_owned.iter().map(mcp_key))
                .chain(SHARED_MCP.iter().map(mcp_key))
                .collect::<Vec<_>>()
        );
        assert_eq!(mcp.len(), 107);

        let skills = assemble_skills();
        assert_eq!(
            skills.iter().map(skill_key).collect::<Vec<_>>(),
            HARNESSES
                .iter()
                .flat_map(|h| h.skill_owned.iter().map(skill_key))
                .chain(SHARED_SKILLS.iter().map(skill_key))
                .collect::<Vec<_>>()
        );
        assert_eq!(skills.len(), 87);

        let providers = assemble_providers();
        assert_eq!(
            providers.iter().map(provider_key).collect::<Vec<_>>(),
            HARNESSES
                .iter()
                .flat_map(|h| h.provider_owned.iter().map(provider_key))
                .collect::<Vec<_>>()
        );
        assert_eq!(providers.len(), 108);

        let plugins = assemble_plugins();
        assert_eq!(
            plugins.iter().map(plugin_key).collect::<Vec<_>>(),
            HARNESSES
                .iter()
                .flat_map(|h| h.plugin_owned.iter().map(plugin_key))
                .chain(SHARED_PLUGINS.iter().map(plugin_key))
                .collect::<Vec<_>>()
        );
        assert_eq!(plugins.len(), 46);

        let hooks = assemble_hooks();
        assert_eq!(
            hooks.iter().map(hook_key).collect::<Vec<_>>(),
            HARNESSES
                .iter()
                .flat_map(|h| h.hook_owned.iter().map(hook_key))
                .chain(SHARED_HOOKS.iter().map(hook_key))
                .collect::<Vec<_>>()
        );
        assert_eq!(hooks.len(), 30);
    }

    /// Every reader takes the scan's table: the provider table mirrors the
    /// built-ins even when the overlay adds no provider source.
    #[test]
    fn the_provider_table_mirrors_the_built_ins() {
        let merged = with_overlay("providers", "");
        assert_eq!(
            merged.providers().len(),
            Merged::built_in().providers().len()
        );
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
    fn an_overlay_sets_roles_and_capability_hosts() {
        let merged = with_overlay(
            "roles",
            r#"
[[agents]]
id = "my-orch"
name = "My Orchestrator"
roots = ["~/.my-orch"]
roles = ["orchestrator"]
hosts = ["opencode"]
"#,
        );
        assert!(merged.problems.is_empty(), "{:?}", merged.problems);
        let row = merged
            .agents
            .iter()
            .find(|agent| agent.id == "my-orch")
            .expect("the overlay orchestrator");
        assert_eq!(row.roles, [AgentRole::Orchestrator]);
        assert_eq!(row.hosts, ["opencode"]);
        assert!(row.host_sources.is_empty());

        // A new row without roles is a harness.
        let plain = with_overlay(
            "plain",
            "[[agents]]\nid = \"plain\"\nname = \"Plain\"\nroots = [\"~/.plain\"]\n",
        );
        let row = plain
            .agents
            .iter()
            .find(|agent| agent.id == "plain")
            .expect("the plain row");
        assert_eq!(row.roles, [AgentRole::Harness]);
        assert!(row.hosts.is_empty());

        // A built-in override replaces roles and appends hosts.
        let extended = with_overlay(
            "extend-roles",
            r#"
[[agents]]
id = "t3code"
name = "T3 Code"
roles = ["harness", "orchestrator"]
hosts = ["opencode"]
"#,
        );
        let row = extended
            .agents
            .iter()
            .find(|agent| agent.id == "t3code")
            .expect("the built-in row");
        assert_eq!(row.roles, [AgentRole::Harness, AgentRole::Orchestrator]);
        // The built-in capability hosts stay and an added one is appended.
        assert!(row.hosts.contains(&"opencode"));
        assert!(row.hosts.contains(&"claude"));
    }

    #[test]
    fn bad_overlay_roles_hosts_and_host_sources_are_refused() {
        for (tag, body, needle) in [
            (
                "bad-role",
                "[[agents]]\nid = \"a\"\nname = \"A\"\nroles = [\"host\"]\n",
                "roles",
            ),
            (
                "empty-role",
                "[[agents]]\nid = \"a\"\nname = \"A\"\nroles = []\n",
                "roles",
            ),
            (
                "bad-host",
                "[[agents]]\nid = \"a\"\nname = \"A\"\nroles = [\"orchestrator\"]\nhosts = [\"nope\"]\n",
                "not a registry row",
            ),
            (
                "host-source",
                "[[agents]]\nid = \"a\"\nname = \"A\"\nhost_sources = [\"x\"]\n",
                "built-in only",
            ),
        ] {
            let merged = with_overlay(tag, body);
            assert!(
                merged
                    .problems
                    .iter()
                    .any(|problem| problem.message.contains(needle)),
                "{tag}: {:?}",
                merged.problems
            );
        }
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
        HARNESSES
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
        assert!(
            merged
                .skills
                .iter()
                .all(|source| source.owners != ["nobody"])
        );

        let refused: Vec<&OverlayProblem> = merged
            .problems
            .iter()
            .filter(|problem| {
                problem.kind == ProblemKind::EntryRefused
                    && problem.message.contains("not a registry row")
            })
            .collect();
        assert_eq!(refused.len(), 2, "one per refused source: {refused:?}");
        assert!(
            refused
                .iter()
                .all(|problem| problem.message.contains("nobody"))
        );
    }

    #[test]
    fn new_plugin_formats_are_available_to_the_overlay() {
        use super::PluginFormat;
        assert_eq!(
            plugin_format_of("nested_directory"),
            Some(PluginFormat::NestedDirectory)
        );
        assert_eq!(
            plugin_format_of("vscode_installed"),
            Some(PluginFormat::VsCodeInstalled)
        );
        assert_eq!(
            plugin_format_of("paseo_json"),
            Some(PluginFormat::PaseoJson)
        );
    }

    #[test]
    fn a_malformed_file_leaves_the_built_ins_alone() {
        let merged = with_overlay("broken", "[[agents]\nid = ");
        assert_eq!(merged.agents.len(), HARNESSES.len());
        assert_eq!(merged.mcp.len(), Merged::built_in().mcp().len());
        assert_eq!(merged.skills.len(), Merged::built_in().skills().len());
    }

    /// An overlay that exists but cannot be read is a problem, not an absence.
    #[test]
    fn an_unreadable_overlay_is_reported() {
        let dir = dir("unreadable");
        fs::create_dir(dir.join("registry.toml")).unwrap();
        let merged = merge_at(&dir);
        assert_eq!(merged.agents.len(), HARNESSES.len(), "the built-ins stand");
        assert!(
            merged
                .problems
                .iter()
                .any(|problem| problem.kind == ProblemKind::Unparseable
                    && problem.message.contains("could not be read")),
            "{:?}",
            merged.problems
        );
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
        assert_eq!(merged.agents.len(), HARNESSES.len());
        assert_eq!(merged.mcp.len(), Merged::built_in().mcp().len());
        assert_eq!(merged.skills.len(), Merged::built_in().skills().len());
    }

    #[test]
    fn a_backslash_cannot_escape_home() {
        for raw in ["~\\..\\evil", "~/ok\\..\\x", "~/ok\\x"] {
            assert_eq!(home_path(raw), None, "{raw}");
        }
        assert_eq!(home_path("~/ok/x").as_deref(), Some("~/ok/x"));
    }

    #[test]
    fn a_registry_file_that_does_not_parse_is_reported() {
        let merged = with_overlay("broken-skills", "[[skills]\npath = ");
        let problems = merged.problems();
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].kind, ProblemKind::Unparseable);
        assert!(problems[0].line.is_some(), "the parser names a line");
        assert!(
            problems[0].message.contains("does not parse"),
            "{}",
            problems[0].message
        );
        // The built-ins still stand.
        assert!(!merged.agents().is_empty());
    }

    #[test]
    fn an_overlay_can_declare_a_read_only_hocon_source() {
        let merged = with_overlay(
            "hocon",
            "[[mcp]]\npath = \"~/.demo/cody.hocon\"\nformat = \"hocon\"\nkey = \"cody.mcpServers\"\nowners = [\"cody\"]\n",
        );
        assert!(merged.problems().is_empty(), "{:?}", merged.problems());
        let source = merged
            .mcp()
            .iter()
            .find(|source| source.path.raw == "~/.demo/cody.hocon")
            .expect("the overlay hocon source");
        assert_eq!(source.format, McpFormat::Hocon);
        assert!(!source.format.writable_under(source.key));
    }

    #[test]
    fn an_overlay_can_declare_a_t3_json_source() {
        let merged = with_overlay(
            "t3json",
            "[[mcp]]\npath = \"~/.demo/t3.json\"\nformat = \"t3_json\"\nkey = \"mcpServers\"\nowners = [\"t3code\"]\n",
        );
        assert!(merged.problems().is_empty(), "{:?}", merged.problems());
        let source = merged
            .mcp()
            .iter()
            .find(|source| source.path.raw == "~/.demo/t3.json")
            .expect("the overlay t3_json source");
        assert_eq!(source.format, McpFormat::T3Json);
        assert!(source.format.writable_under(source.key));
    }

    #[test]
    fn an_overlay_can_declare_a_freemilk_json_source() {
        let merged = with_overlay(
            "freemilkjson",
            "[[mcp]]\npath = \"~/.demo/integrations.json\"\nformat = \"freemilk_json\"\nkey = \"\"\nowners = [\"t3code\"]\n",
        );
        assert!(merged.problems().is_empty(), "{:?}", merged.problems());
        let source = merged
            .mcp()
            .iter()
            .find(|source| source.path.raw == "~/.demo/integrations.json")
            .expect("the overlay freemilk_json source");
        assert_eq!(source.format, McpFormat::FreeMilkJson);
        assert!(!source.format.writable_under(source.key));
    }

    #[test]
    fn an_overlay_can_declare_a_zero_json_source() {
        let merged = with_overlay(
            "zerojson",
            "[[mcp]]\npath = \"~/.demo/zero.json\"\nformat = \"zero_json\"\nkey = \"mcp.servers\"\nowners = [\"zero\"]\n",
        );
        assert!(merged.problems().is_empty(), "{:?}", merged.problems());
        let source = merged
            .mcp()
            .iter()
            .find(|source| source.path.raw == "~/.demo/zero.json")
            .expect("the overlay zero_json mcp source");
        assert_eq!(source.format, McpFormat::ZeroJson);
        assert!(!source.format.writable_under(source.key));

        let merged = with_overlay(
            "zerohookjson",
            "[[hooks]]\npath = \"~/.demo/hooks.json\"\nformat = \"zero_json\"\nkey = \"hooks\"\nowners = [\"zero\"]\n",
        );
        assert!(merged.problems().is_empty(), "{:?}", merged.problems());
        let source = merged
            .hooks()
            .iter()
            .find(|source| source.path.raw == "~/.demo/hooks.json")
            .expect("the overlay zero_json hook source");
        assert_eq!(source.format, HookFormat::ZeroJson);
    }

    #[test]
    fn an_overlay_can_declare_a_zero_directory_source() {
        let merged = with_overlay(
            "zerodir",
            "[[plugins]]\npath = \"~/.demo/plugins\"\nformat = \"zero_directory\"\nowners = [\"zero\"]\n",
        );
        assert!(merged.problems().is_empty(), "{:?}", merged.problems());
        let source = merged
            .plugins()
            .iter()
            .find(|source| source.path.raw == "~/.demo/plugins")
            .expect("the overlay zero_directory source");
        assert_eq!(source.format, PluginFormat::ZeroDirectory);
    }

    #[test]
    fn an_overlay_can_declare_a_bionic_json_source() {
        let merged = with_overlay(
            "bionicjson",
            "[[mcp]]\npath = \"~/.demo/ng-mcp.json\"\nformat = \"bionic_json\"\nkey = \"servers\"\nowners = [\"bionic\"]\n",
        );
        assert!(merged.problems().is_empty(), "{:?}", merged.problems());
        let source = merged
            .mcp()
            .iter()
            .find(|source| source.path.raw == "~/.demo/ng-mcp.json")
            .expect("the overlay bionic_json source");
        assert_eq!(source.format, McpFormat::BionicJson);
        assert!(!source.format.writable_under(source.key));
    }

    #[test]
    fn a_refused_entry_is_reported_with_its_line() {
        let merged = with_overlay(
            "refused-entry",
            "[[skills]]\npath = \"/etc/skills\"\nowners = [\"claude\"]\n",
        );
        let problems = merged.problems();
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].kind, ProblemKind::EntryRefused);
        assert_eq!(problems[0].line, Some(1));
        assert!(
            problems[0].message.contains("[[skills]]"),
            "{}",
            problems[0].message
        );
    }

    #[test]
    fn a_source_declared_twice_is_read_once() {
        let merged = with_overlay(
            "twice",
            "[[skills]]\npath = \"~/.demo/dup\"\nowners = [\"claude\"]\n\n[[skills]]\npath = \"~/.demo/dup\"\nowners = [\"claude\"]\n",
        );
        let seen = merged
            .skills()
            .iter()
            .filter(|source| source.path.raw == "~/.demo/dup")
            .count();
        assert_eq!(seen, 1, "the same declaration is one source");
    }

    fn refused<'a>(merged: &'a Merged, needle: &str) -> Vec<&'a OverlayProblem> {
        merged
            .problems()
            .iter()
            .filter(|problem| {
                problem.kind == ProblemKind::EntryRefused && problem.message.contains(needle)
            })
            .collect()
    }

    #[test]
    fn an_overlay_adds_a_usage_alias() {
        let merged = with_overlay(
            "usage-alias",
            r#"
[[usage_aliases]]
from = "view-name"
to = "claude"
"#,
        );
        // User aliases come first: they are consulted before the built-in table.
        assert_eq!(
            merged.usage_aliases().first(),
            Some(&("view-name", "claude"))
        );
        let builtin_count: usize = HARNESSES.iter().map(|h| h.usage_aliases.len()).sum();
        assert!(merged.usage_aliases().len() > builtin_count);
        assert_eq!(usage_agent_id_in("view-name", &merged), Some("claude"));
        assert!(merged.problems().is_empty(), "{:?}", merged.problems());
    }

    #[test]
    fn a_usage_alias_may_target_an_agent_in_the_same_file() {
        // The alias is written before the agent it names: validation runs after
        // every agent is merged, so file order does not matter.
        let merged = with_overlay(
            "usage-alias-same-file",
            r#"
[[usage_aliases]]
from = "view-name"
to = "demo"

[[agents]]
id = "demo"
name = "Demo Agent"
"#,
        );
        assert!(merged.problems().is_empty(), "{:?}", merged.problems());
        assert_eq!(usage_agent_id_in("view-name", &merged), Some("demo"));
    }

    #[test]
    fn a_usage_alias_with_an_unknown_target_is_refused() {
        let merged = with_overlay(
            "usage-alias-unknown",
            r#"
[[usage_aliases]]
from = "view-name"
to = "nobody"

[[usage_aliases]]
from = "other-name"
to = "claude"
"#,
        );
        let refused = refused(&merged, "not a registry row");
        assert_eq!(refused.len(), 1, "{:?}", merged.problems());
        assert_eq!(refused[0].line, Some(2));
        assert_eq!(usage_agent_id_in("view-name", &merged), None);
        // One refused entry does not drop the rest of the file.
        assert_eq!(usage_agent_id_in("other-name", &merged), Some("claude"));
    }

    #[test]
    fn a_duplicate_usage_alias_keeps_the_first() {
        let merged = with_overlay(
            "usage-alias-duplicate",
            r#"
[[usage_aliases]]
from = "view-name"
to = "claude"

[[usage_aliases]]
from = "view-name"
to = "codex"

[[usage_aliases]]
from = "view-name"
to = "claude"
"#,
        );
        let mapped: Vec<&(&str, &str)> = merged
            .usage_aliases()
            .iter()
            .filter(|(from, _)| *from == "view-name")
            .collect();
        assert_eq!(
            mapped,
            [&("view-name", "claude")],
            "first wins, identical repeat is one"
        );
        assert_eq!(usage_agent_id_in("view-name", &merged), Some("claude"));

        let refused = refused(&merged, "already mapped");
        assert_eq!(refused.len(), 1, "{:?}", merged.problems());
        assert_eq!(refused[0].line, Some(6), "the conflicting entry's line");
    }

    #[test]
    fn an_identity_usage_alias_cancels_a_built_in_only() {
        let merged = with_overlay(
            "usage-alias-identity",
            r#"
[[usage_aliases]]
from = "freebuff"
to = "freebuff"

[[usage_aliases]]
from = "claude"
to = "claude"
"#,
        );
        // `freebuff` is a built-in alias source: the identity entry cancels it
        // and resolves to the registry row of that name.
        assert_eq!(usage_agent_id_in("freebuff", &merged), Some("freebuff"));

        // Without a built-in mapping the entry would change nothing.
        let refused = refused(&merged, "changes nothing");
        assert_eq!(refused.len(), 1, "{:?}", merged.problems());
        assert_eq!(refused[0].line, Some(6));
        assert_eq!(usage_agent_id_in("claude", &merged), Some("claude"));
    }

    #[test]
    fn a_usage_alias_chain_is_refused() {
        // `claude` is a registry row and an alias source: `a -> claude` would
        // need a second hop to reach codex, and resolution never takes one.
        let merged = with_overlay(
            "usage-alias-chain",
            r#"
[[usage_aliases]]
from = "a"
to = "claude"

[[usage_aliases]]
from = "claude"
to = "codex"
"#,
        );
        let refused = refused(&merged, "itself an alias source");
        assert_eq!(refused.len(), 1, "{:?}", merged.problems());
        assert_eq!(refused[0].line, Some(2));
        assert_eq!(usage_agent_id_in("a", &merged), None);
        assert_eq!(usage_agent_id_in("claude", &merged), Some("codex"));
    }

    #[test]
    fn an_incomplete_usage_alias_is_refused() {
        let merged = with_overlay(
            "usage-alias-incomplete",
            r#"
[[usage_aliases]]
from = "no-target"

[[usage_aliases]]
to = "claude"

[[usage_aliases]]
from = "good"
to = "claude"
"#,
        );
        let lines: Vec<Option<usize>> = merged
            .problems()
            .iter()
            .filter(|problem| problem.kind == ProblemKind::EntryRefused)
            .map(|problem| problem.line)
            .collect();
        assert_eq!(lines, [Some(2), Some(5)], "{:?}", merged.problems());
        // The valid entry after the two refusals still applies.
        assert_eq!(usage_agent_id_in("good", &merged), Some("claude"));
    }

    #[test]
    fn a_usage_alias_match_is_exact_after_trimming() {
        let merged = with_overlay(
            "usage-alias-exact",
            r#"
[[usage_aliases]]
from = "  View-Name  "
to = "  claude  "
"#,
        );
        assert!(merged.problems().is_empty(), "{:?}", merged.problems());
        assert_eq!(usage_agent_id_in("View-Name", &merged), Some("claude"));
        // A label is exact: case is not normalised.
        assert_eq!(usage_agent_id_in("view-name", &merged), None);
    }

    #[test]
    fn every_effective_alias_points_at_a_registry_row() {
        let merged = with_overlay(
            "usage-alias-effective",
            r#"
[[usage_aliases]]
from = "view-name"
to = "claude"

[[agents]]
id = "demo"
name = "Demo Agent"

[[usage_aliases]]
from = "other-name"
to = "demo"

[[usage_aliases]]
from = "freebuff"
to = "freebuff"
"#,
        );
        let ids: Vec<&str> = merged.agents().iter().map(|agent| agent.id).collect();
        for (from, to) in merged.usage_aliases() {
            assert!(ids.contains(to), "alias {from} points at unknown id {to}");
        }
    }
}
