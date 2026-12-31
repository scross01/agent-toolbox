//! Declarative registry of harnesses and the locations they read.
//!
//! Detection is deliberately three independent signals (binary on PATH, config
//! root present, app bundle present), so a stale config directory never reads as
//! an installation. A path that does not exist is simply absent — never a false
//! positive.
//!
//! Every path names the platforms it exists on; `platform::ScanPath` carries
//! that list and resolution drops the rest, so only the current platform's
//! locations are probed.
//!
//! Paths starting with `~/` expand against `$HOME`. Sources may be shared by
//! several agents (`~/.agents/...`), which is why ownership lives on the source
//! rather than on the agent.
//!
//! The tables are built in. A user overlay, `~/.config/agent-toolbox/registry.toml`,
//! adds a harness or extends an agent's bins and roots without a release; see
//! `overlay` for the schema. `tables()` is the process's merged registry, and
//! `reload()` rebuilds it only when the file changes. A scan takes one table and
//! passes it to every reader, so two versions cannot mix mid-scan; `tables_in()`
//! builds a table from one directory for the test seam.

use crate::platform::ScanPath;
use std::sync::{Arc, OnceLock, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpFormat {
    Json,
    Jsonc,
    Toml,
    /// A YAML mapping of server name to entry.
    Yaml,
    /// A YAML sequence of entries that name themselves; Continue writes this.
    YamlList,
    /// HOCON, a JSON superset; read-only (Typesafe Config syntax).
    Hocon,
    /// T3 Code `settings.json`: `mcpServers` entries saved as
    /// `{enabled, transport: {type: "stdio" | "http", ...}}`, and also the
    /// flat docs-style entry (`{command, args, env}` / `{url, headers}`) T3
    /// accepts on read. Writable: a toggle sets the entry's `enabled` bool.
    T3Json,
    /// FreeMilk `PCIntegrations/integrations.json`: a JSON **array** of
    /// integrations whose `kind` is an object of one member — `mcp`, `http` or
    /// `device`. An MCP entry is `{name, isOn, kind: {mcp: {server: {url, …}}}}`
    /// and has no server map, so the source key is empty and the file is
    /// read-only: the editor's member-by-name writer cannot address an element
    /// of a mixed list.
    FreeMilkJson,
    /// Zero `config.json` `mcp.servers`: a server map merged over two
    /// compiled-in defaults (`exa` enabled, `aimlapi` disabled). A partial
    /// config entry merges onto the default. Read-only: the file is an
    /// override layer and the editor cannot address built-in defaults.
    ZeroJson,
    /// Bionic `ng-mcp.json`: a JSON object with a `servers` array of
    /// `{id, name, enabled, connection: {type, url, headers, command, args,
    /// env, auth}}` entries; read-only.
    BionicJson,
}

impl McpFormat {
    /// Whether `edit` can plan a toggle for a file of this format whose server
    /// map sits under `key`. The YAML readers are read-only: rewriting YAML
    /// without a comment- and order-preserving editor would break the write
    /// contract. A bare map (AiderDesk) has no key to upsert under, so it stays
    /// read-only too: the UI must not offer an edit the editor would refuse.
    /// The JSON/JSONC writer follows a dotted key to the nested map; the TOML
    /// writer does not, so a TOML path stays read-only.
    pub fn writable_under(self, key: &str) -> bool {
        if key.is_empty() {
            return false;
        }
        match self {
            McpFormat::Json | McpFormat::Jsonc | McpFormat::T3Json => true,
            McpFormat::Toml => !key.contains('.'),
            McpFormat::Yaml
            | McpFormat::YamlList
            | McpFormat::Hocon
            | McpFormat::FreeMilkJson
            | McpFormat::ZeroJson
            | McpFormat::BionicJson => false,
        }
    }
}

#[derive(Clone)]
pub struct McpSource {
    pub path: ScanPath,
    pub format: McpFormat,
    /// Key holding the server map, in that vendor's spelling. A dotted key is a
    /// path into a nested map (`mcp.servers`); an empty key means the file is
    /// the server map itself (AiderDesk).
    pub key: &'static str,
    pub owners: &'static [&'static str],
    pub label: &'static str,
}

/// How an application database is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpDbKind {
    /// A SQLite file, opened read-only. One row per server.
    Sqlite,
    /// A PostgreSQL data directory. The app's own server listens on a loopback
    /// port while the app runs; the reader queries it and starts nothing.
    Postgres,
}

/// Vendors that keep their server list in a database instead of a file.
#[derive(Debug)]
pub struct McpDbSource {
    /// The SQLite file, or the PostgreSQL data directory.
    pub path: ScanPath,
    /// Table holding one row per server; see `mcp::read_db` and `mcp::read_nod`.
    pub table: &'static str,
    pub kind: McpDbKind,
    pub owners: &'static [&'static str],
    pub label: &'static str,
}

#[derive(Clone)]
pub struct SkillSource {
    pub path: ScanPath,
    pub owners: &'static [&'static str],
    pub label: &'static str,
}

impl SkillSource {
    /// Whether this source groups skills into category folders rather than
    /// holding one directory per skill. See `skill_sources::CATALOG_SKILL_SOURCES`.
    pub fn is_catalog(&self) -> bool {
        CATALOG_SKILL_SOURCES.contains(&self.path.raw)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginFormat {
    /// A JSON array of plugin specifiers, under one or more keys.
    JsonArray,
    /// A JSON object mapping a plugin name to an entry (bool or object).
    JsonMap,
    /// TOML tables named `[<key>."name@marketplace"]`.
    TomlTable,
    /// A TOML array of specifiers or tables with a `name`/`package` field.
    TomlArray,
    /// A YAML object mapping a plugin name to an entry (bool or object).
    YamlMap,
    /// YAML arrays of names: `keys` are enabled, `disabled_keys` are excluded.
    /// Hermes uses this allow-list rather than a map.
    YamlAllowList,
    /// The same allow-list schema, in TOML: Vibe
    /// (`enabled_plugins` / `disabled_plugins`) and gptme (`plugins.enabled`).
    TomlAllowList,
    /// A directory: each immediate child is one installed plugin.
    Directory,
    /// A directory of bucket directories, each holding plugin directories:
    /// `~/.copilot/installed-plugins/<marketplace>/<plugin>` and
    /// `installed-plugins/_direct/<plugin>`.
    NestedDirectory,
    /// VS Code `agent-plugins/installed.json`: an object whose `installed`
    /// array lists installed plugins. Enablement is not in this file.
    VsCodeInstalled,
    /// Paseo `config.json`: a `plugins` map whose entries are enabled only
    /// while the root `pluginsEnabled` switch is true and the entry's own
    /// `enabled` is not `false`.
    PaseoJson,
    /// Zero `~/.config/zero/plugins/<id>/plugin.json`: each directory with a
    /// manifest is one plugin, and the manifest's `enabled` bool (default
    /// true) is its state. Lockfiles are ignored.
    ZeroDirectory,
}

#[derive(Clone)]
pub struct PluginSource {
    pub path: ScanPath,
    pub format: PluginFormat,
    /// Keys holding the entries; empty when the document is the map itself.
    /// Several keys are alternatives (`plugin` and `plugins`): read all of
    /// them and let the reader dedupe.
    pub keys: &'static [&'static str],
    /// Array keys whose entries are explicitly disabled. Only the allow-list
    /// formats (`YamlAllowList`, `TomlAllowList`) read these; the deny-list
    /// wins over the allow-list.
    pub disabled_keys: &'static [&'static str],
    /// Directory children that are not plugins: reserved sub-categories,
    /// caches or index files.
    pub ignore: &'static [&'static str],
    /// For a directory source, a file that must exist inside a child directory
    /// for that child to count as a plugin. `None` accepts the current reader's
    /// files and directories.
    pub manifest: Option<&'static str>,
    /// The state of a directory child the agent's config does not name.
    /// Hermes discovers plugins but loads only its allow-list, so its
    /// directory rows default to disabled.
    pub default_enabled: Option<bool>,
    pub owners: &'static [&'static str],
    pub label: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookFormat {
    /// event -> [ { matcher?, hooks: [ { type, command, timeout? } ] } ]
    JsonNested,
    /// event -> [ { type?, command, timeout? } ]
    JsonFlat,
    /// { "<hook set>": { event: [ … ] } }, Antigravity's `hooks.json`.
    JsonHookSet,
    /// A directory of JSON files, each `keys` -> event map (`Grok`, `Copilot`).
    JsonDirectory,
    /// The same event schema as `JsonNested`, in TOML.
    TomlNested,
    /// The same event schema as `JsonFlat`, in TOML.
    TomlFlat,
    /// A TOML array of hook tables, event named by an `event`/`type` field.
    TomlArray,
    /// The same event schema as `JsonNested`, in YAML.
    YamlNested,
    /// A directory of `<name>/HOOK.yaml` manifests whose `keys` array names
    /// the events (Hermes gateway hooks). The handler is code, not a command.
    YamlEventDirectory,
    /// Zero `hooks.json`: a top-level `enabled` master switch and a `hooks`
    /// array whose entries name an `event` and their own `enabled` bool.
    ZeroJson,
}

#[derive(Clone)]
pub struct HookSource {
    pub path: ScanPath,
    pub format: HookFormat,
    pub keys: &'static [&'static str],
    /// Keys under the hook map that are metadata, not events. Codex writes
    /// `[hooks.state]` trust records beside its inline hooks.
    pub ignore: &'static [&'static str],
    pub owners: &'static [&'static str],
    pub label: &'static str,
}

mod agents;
mod hook_sources;
pub mod host_sources;
mod ide_extensions;
mod mcp_sources;
mod overlay;
mod plugin_sources;
mod provider_sources;
mod shared_sources;
mod skill_sources;

use skill_sources::CATALOG_SKILL_SOURCES;

// The vendor tables, grouped by what they describe. Callers use these names, so
// the modules behind them stay private to this one.
pub use agents::{HARNESSES, Harness};
pub use ide_extensions::{IDE_EXTENSIONS, IdeExtension, matched as ide_extension_matches};
pub use mcp_sources::{MCP_DB_SOURCES, MCP_GATES, McpGate, OPAQUE_MCP_SOURCES};
pub use overlay::{Merged, OverlayProblem, ProblemKind};
pub use provider_sources::{ProviderFormat, ProviderSource, queryable};
pub use skill_sources::{BUILTIN_SKILL_SOURCES, SKILL_TOGGLE_SOURCES};

/// Every root the registry declares for an agent, CLI and desktop alike: the
/// directories that hold its own data, which a copy resolving into them belongs
/// to. One list, so no caller re-derives it from a different source. A scan
/// passes the table it already holds, so every reader in that scan sees one
/// registry version.
pub fn declared_roots_of(tables: &Merged, id: &str, os: crate::platform::Os) -> Vec<&'static str> {
    let mut roots: Vec<&'static str> = tables
        .agents()
        .iter()
        .find(|def| def.id == id)
        .map(|def| {
            def.roots
                .iter()
                .filter(|root| root.applies_to(os))
                .map(|root| root.raw)
                .collect()
        })
        .unwrap_or_default();
    for root in desktop_roots(id) {
        if root.applies_to(os) && !roots.contains(&root.raw) {
            roots.push(root.raw);
        }
    }
    roots
}

/// Configuration owned by a desktop app rather than its CLI: the locations that
/// differ between the two surfaces, carried on each `Harness` row and held to
/// `HARNESSES` so an id cannot detach data with nothing to show for it.
pub fn desktop_roots(id: &str) -> &'static [ScanPath] {
    HARNESSES
        .iter()
        .find(|h| h.id == id)
        .map(|h| h.desktop_roots)
        .unwrap_or(&[])
}

/// Agents that load a file they do not own. The file belongs to one vendor (or
/// to no one, for the shared conventions), but these tools read it too, and what
/// they read is reported as shared rather than as their own configuration.
///
/// A table rather than a match so both sides can be checked: every path against
/// the declared sources, every reader against the registry. A path that matches
/// nothing attaches no readers, and nothing reports it.
/// How a toggle file spells the skills it switches off.
#[derive(Clone, Copy)]
pub enum SkillToggleFormat {
    /// A YAML list of skill names, e.g. Augure's and Hermes' `skills.disabled`.
    YamlNames,
    /// A JSON list of skill names, e.g. Gemini's `skills.disabled`.
    JsonNames,
    /// A JSON object mapping a skill name to a visibility word, e.g. Claude
    /// Code's `skillOverrides`. Only `"off"` switches a skill off.
    JsonSkillOverrides,
    /// Codex's `[[skills.config]]`: one table per skill, with `name` or `path`
    /// pointing at it and `enabled = false` switching it off. The tables are
    /// ordered rules: when several match, the last one wins.
    TomlSkillConfig,
    /// Mistral Vibe's `disabled_skills` and `enabled_skills`: TOML lists of
    /// filters, each an exact name, a glob or a `re:` regex. A non-empty
    /// `enabled_skills` is an allow-list. The agent `default_agent` selects can
    /// override both lists in its own `agents/<name>.toml`.
    TomlSkillFilters,
    /// FreeMilk's `skills.json`: a JSON object whose key holds a list of skill
    /// ids, each `<source>/<path>` or a bare name. A `claude` or `codex` id is
    /// a home-relative path to one copy; anything else names a skill by its
    /// last path component.
    JsonOffPaths,
    /// UserDefaults switches in a property list (macOS keeps them as
    /// `~/Library/Preferences/<bundle id>.plist`): each key under the source's
    /// `key` prefix names whole skill directories it switches off when false.
    /// A switch that is absent is on.
    PlistSwitches,
    /// Bionic's `skills.enabledOtherHarnessDirectories`: a JSON list of the
    /// other apps' skill directories the user opted into. Every directory the
    /// app knows that is absent from the list is switched off; a missing key
    /// means the default empty list, so all of them are off.
    JsonEnabledHubs,
}

/// A file that records, beside the skill directories, which skills an agent has
/// switched off in its own settings. The copy stays on disk; only that agent
/// skips it. The setting belongs to the app, so it also applies to a skill the
/// app reads from the shared hub and does not own.
pub struct SkillToggleSource {
    pub path: ScanPath,
    pub agent: &'static str,
    /// Dotted key in the file that holds the entries.
    pub key: &'static str,
    pub format: SkillToggleFormat,
    /// The app matches a name in any letter case (Copilot CLI, Qwen Code).
    pub ignore_case: bool,
    pub label: &'static str,
    /// Every skill directory a `JsonEnabledHubs` source can opt into; other
    /// formats leave this empty and derive their hubs from the file.
    pub hubs: &'static [&'static str],
}

const SHARED_READERS: &[(&str, &[&str])] = &[
    // The Agent Skills convention: read by most tools without any setting.
    (
        "~/.agents/skills",
        &[
            "codex",
            "commandcode",
            "cursor",
            "antigravity-cli",
            "antigravity",
            "kilo",
            "augure-cli",
            // MiMoCode loads the open-standard hub by default; only
            // MIMOCODE_DISABLE_AGENTS_SKILLS turns it off.
            "mimocode",
            "roocode",
            "cline",
            "augment",
            "kiro",
            "zencoder",
            "opencode",
            "crush",
            "vibe",
            "zcode",
            "omp",
            "poolside",
            "qwen",
            "amp",
            "goose",
            "factory",
            "openhands",
            "pi",
            "kimi",
            "unsloth",
            "smallcode",
            "freebuff-cli",
            "qoder",
            "zot",
            // Copilot CLI and Warp recommend the hub, Cherry Studio scans it as
            // a system source, and Junie and Hanzo document it as a shared root.
            "copilot",
            "warp",
            "cherry",
            "junie",
            "hanzo",
            // Devin, Open Interpreter and OpenClaw document the hub as their
            // personal skill root.
            "devin",
            "openinterpreter",
            "openclaw",
            // Also documented as hub readers: MiniMax Code, Tabnine, Rovo Dev,
            // Zed, gptme, Jcode, Trae, Grok and Codebuff.
            "minimax",
            "tabnine",
            "rovodev",
            "zed",
            "gptme",
            "jcode",
            "trae",
            "grok",
            "codebuff",
            // Raycast documents the hub as one of its default skill folders.
            "raycast",
            // FreeMilk reads the shared hub and Codex's skills behind its own
            // switch (freemilk.skills.usesCodexSkills) in its Integrations tab.
            "freemilk",
            // Zero's `zero skills list` searches the shared hub read-only.
            "zero",
            // Bionic can opt into other apps' skill directories in its settings;
            // the directories are all off until selected in Bionic.
            "bionic",
            // Intent reads the shared hub as a user skill tier.
            "intent",
        ],
    ),
    // Claude Code's own directory, read by its compatibility layer.
    (
        "~/.claude/skills",
        &[
            "opencode",
            "crush",
            "goose",
            "amp",
            "unsloth",
            "freebuff-cli",
            "zot",
            "cursor",
            "augment",
            "warp",
            "cherry",
            "kimi",
            // Claude-compat is a setting in these, but on by default or
            // documented as a supported directory: Kilo, gptme, MiniMax Code,
            // Grok and Codebuff.
            "kilo",
            "gptme",
            "minimax",
            "grok",
            "codebuff",
            // Raycast documents this as a default skill folder.
            "raycast",
            // FreeMilk reads Claude Code's skills behind its
            // freemilk.skills.usesClaudeSkills switch in its Integrations tab.
            "freemilk",
            "bionic",
            // Intent reads Claude Code's skills as a compatibility tier.
            "intent",
        ],
    ),
    // Intent reads Augment's skills folder as a compatibility tier.
    ("~/.augment/skills", &["intent"]),
    (
        "~/.codex/skills",
        &[
            // Cursor, Kimi and MiniMax Code also scan Codex's skill directory.
            "cursor", "kimi", "minimax",
            // FreeMilk reads Codex's skills behind freemilk.skills.usesCodexSkills.
            "freemilk", "bionic",
        ],
    ),
    ("~/.agent/skills", &["factory", "omp"]),
    (
        "~/.config/agents/skills",
        &[
            "amp", "crush", "kimi", "goose", "cherry", "raycast", "bionic",
        ],
    ),
    // The Antigravity App, IDE and CLI share this personal customization
    // folder; the CLI owns the sources, the IDE and legacy Gemini CLI read
    // them too. Gemini CLI also reads `~/.gemini/skills`.
    (
        "~/.gemini/config/skills",
        &["antigravity", "gemini", "bionic"],
    ),
    ("~/.gemini/skills", &["gemini", "bionic"]),
    // Bionic's other-harness skill catalog can opt into these app directories.
    ("~/.cursor/skills", &["bionic"]),
    ("~/.copilot/skills", &["bionic"]),
    ("~/.codeium/windsurf/skills", &["bionic"]),
    ("~/.config/opencode/skills", &["bionic"]),
    ("~/.cline/skills", &["bionic"]),
    ("~/.roo/skills", &["bionic"]),
    ("~/.kiro/skills", &["bionic"]),
    ("~/.config/amp/skills", &["bionic"]),
    ("~/.pi/agent/skills", &["bionic"]),
    ("~/.gemini/config/mcp_config.json", &["antigravity"]),
    // MCP is rarely cross-read: the ChatGPT app shares Codex's, and
    // Freebuff/ZCode read the shared file. Oh-My-Pi is deliberately not a
    // reader here: since 19.3.0 it imports only project-level Claude, Codex and
    // OpenCode MCP config, never another tool's home-directory file.
    // Warp reads Codex's file too, once "Auto-spawn servers from third-party
    // agents" is on.
    ("~/.codex/config.toml", &["chatgpt", "warp", "gptme"]),
    // MiMoCode's Claude Code MCP compatibility is on by default: it survives
    // MIMOCODE_MIMO_ONLY, and only MIMOCODE_DISABLE_CLAUDE_CODE or
    // MIMOCODE_DISABLE_CLAUDE_CODE_MCP turns it off. It merges home
    // `~/.claude.json`'s `mcpServers` into its own `mcp` map, so those servers
    // load there too. gptme and Jcode also import this file.
    ("~/.claude.json", &["mimocode", "warp", "gptme", "jcode"]),
    // Warp also reads the cross-agent `mcp.json` convention from this file.
    ("~/.agents/.mcp.json", &["warp"]),
    // gptme imports Cursor's server list as well.
    ("~/.cursor/mcp.json", &["gptme"]),
    (
        "~/.agents/mcp.json",
        &[
            // These read it; the rest of the `.agents` readers take the
            // adjacent skills/ convention and nothing else. Freebuff Desktop
            // reads its definitions here too; `~/.freebuff/mcp.json` holds
            // only its approvals and connection state.
            "freebuff",
            "freebuff-cli",
            "zcode",
            "codebuff",
        ],
    ),
    // Bionic's user-global skill folder is the shared LM Studio home skills/;
    // LM Studio owns the directory and Bionic reads and installs into it too.
    ("~/.lmstudio/skills", &["bionic"]),
];

pub fn shared_readers(path: &str) -> &'static [&'static str] {
    SHARED_READERS
        .iter()
        .find(|(declared, _)| *declared == path)
        .map(|(_, readers)| *readers)
        .unwrap_or(&[])
}

/// Products their vendor has retired. The row stays in the registry so a machine
/// that still carries the configuration is told what it belongs to, but a scan
/// reports one only while that configuration exists — see `detect_all`.
pub fn discontinued(id: &str) -> bool {
    HARNESSES.iter().any(|h| h.id == id && h.discontinued)
}

/// The row, cloned: a reload can replace the table, so the caller keeps its own
/// copy rather than a borrow.
pub fn agent(id: &str) -> Option<Harness> {
    agent_in(id, &tables())
}

/// The body against one table: overlay tests pass a scratch merge so they
/// never install a global table.
fn agent_in(id: &str, tables: &Merged) -> Option<Harness> {
    tables.agents().iter().find(|h| h.id == id).cloned()
}

/// The built-in tables with the user overlay applied.
struct Tables {
    /// The file the tables were built from: its modification time and length, or
    /// `None` when there was no file.
    stamp: Option<(u128, u64)>,
    /// The one merged table in use. A reload replaces it; the old table drops
    /// when its last reader lets go.
    merged: Arc<Merged>,
}

impl Tables {
    fn new(dir: &std::path::Path) -> Self {
        let stamp = stamp_of(&dir.join("registry.toml"));
        Self {
            stamp,
            merged: Arc::new(overlay::merge_at(dir)),
        }
    }

    /// Rebuild the table only when the file changed. Returns true when it did.
    fn refresh(&mut self, dir: &std::path::Path) -> bool {
        let stamp = stamp_of(&dir.join("registry.toml"));
        if stamp == self.stamp {
            return false;
        }
        self.merged = Arc::new(overlay::merge_at(dir));
        self.stamp = stamp;
        true
    }
}

/// The overlay is read once per process, and again whenever its stamp changes.
static CURRENT: OnceLock<RwLock<Tables>> = OnceLock::new();

fn stamp_of(path: &std::path::Path) -> Option<(u128, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    Some((modified, meta.len()))
}

fn registry_cell() -> &'static RwLock<Tables> {
    CURRENT.get_or_init(|| RwLock::new(Tables::new(&crate::config::dir())))
}

/// One snapshot of the merged registry. The `Arc` keeps this table alive while a
/// caller reads it; a reload replaces the one copy, and the old table drops when
/// its last reader is done.
pub fn tables() -> Arc<Merged> {
    registry_cell()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .merged
        .clone()
}

/// The table set for one directory, without touching the process cache. A test
/// scan passes its scratch home's config directory, so it reads that home's
/// overlay and leaves the running process's table alone.
#[cfg(test)]
pub(crate) fn tables_in(dir: &std::path::Path) -> Arc<Merged> {
    Arc::new(overlay::merge_at(dir))
}

/// Re-read the overlay if the file changed since the last read. A scan calls
/// this before it walks the tables, so an edit lands without a restart. The
/// table is rebuilt at most once per change, never per scan.
pub fn reload() {
    let dir = crate::config::dir();
    registry_cell()
        .write()
        .unwrap_or_else(|error| error.into_inner())
        .refresh(&dir);
}

/// Agents View parses more than one registry row under a single provider: the
/// Codebuff archive holds Codebuff and Freebuff CLI sessions. This is coverage,
/// not attribution: the sessions still land on the row their own name maps to.
pub const USAGE_PROVIDER_ROWS: &[(&str, &[&str])] = &[("codebuff", &["freebuff-cli"])];

/// Registry ids the Agents View provider `name` also covers.
pub fn usage_provider_rows(name: &str) -> &'static [&'static str] {
    USAGE_PROVIDER_ROWS
        .iter()
        .find(|(provider, _)| *provider == name)
        .map(|(_, ids)| *ids)
        .unwrap_or(&[])
}

/// Resolve an Agents View agent name to the id of the registry row that should
/// carry its usage. The user overlay's aliases are consulted first, then the
/// built-in `usage_aliases` declared on `HARNESSES`, then the registry id
/// itself, so a shadowing alias must be declared on purpose. A name that
/// matches neither stays unmapped rather than being guessed onto a neighbour.
pub fn usage_agent_id(name: &str) -> Option<&'static str> {
    let tables = tables();
    resolve_usage(name, &tables)
}

/// The body against one table: overlay tests pass a scratch merge so they
/// never install a global table.
fn resolve_usage(name: &str, tables: &Merged) -> Option<&'static str> {
    tables
        .usage_aliases()
        .iter()
        .find(|(from, _)| *from == name)
        .map(|(_, to)| *to)
        .or_else(|| {
            tables
                .agents()
                .iter()
                .find(|agent| agent.id == name)
                .map(|agent| agent.id)
        })
}

#[cfg(test)]
pub(crate) fn usage_agent_id_in(name: &str, tables: &Merged) -> Option<&'static str> {
    resolve_usage(name, tables)
}

/// Vendors whose CLI can own an MCP verb, used before native editing is chosen.
///
/// The value is the binary to run, which need not equal the harness id. A
/// vendor whose remove verb and scope are not proven is added back only with
/// its exact remove argv (the CLI's `remove_argv` is the one table for that).
pub fn vendor_mcp_cli(id: &str) -> Option<&'static str> {
    HARNESSES
        .iter()
        .find(|h| h.id == id)
        .and_then(|h| h.vendor_mcp_cli)
}

#[cfg(test)]
mod tests {
    use super::{
        BUILTIN_SKILL_SOURCES, HARNESSES, USAGE_PROVIDER_ROWS, agent, agent_in, declared_roots_of,
        discontinued, usage_agent_id, vendor_mcp_cli,
    };

    /// The assembled built-in tables, shared across tests only.
    fn builtin_tables() -> &'static super::Merged {
        static BUILTIN: std::sync::OnceLock<super::Merged> = std::sync::OnceLock::new();
        BUILTIN.get_or_init(super::Merged::built_in)
    }

    /// The built-in alias pairs, flattened from the harness descriptors in
    /// registry order.
    fn builtin_alias_pairs() -> Vec<(&'static str, &'static str)> {
        HARNESSES
            .iter()
            .flat_map(|h| h.usage_aliases.iter().copied())
            .collect()
    }
    use crate::paths;
    use crate::platform::Os;

    /// The symlink-place rule decides whether a link points inside the agent's
    /// own configuration by testing its target against that agent's roots. A
    /// skill source the roots omit would make every link inside it look outside,
    /// so the roots must cover what the scanner reads for the agent.
    #[test]
    fn every_skill_plugin_and_hook_source_sits_under_an_owner_root() {
        let sources = builtin_tables()
            .skills()
            .iter()
            .map(|source| (&source.path, source.owners))
            .chain(
                builtin_tables()
                    .plugins()
                    .iter()
                    .map(|source| (&source.path, source.owners)),
            )
            .chain(
                builtin_tables()
                    .hooks()
                    .iter()
                    .map(|source| (&source.path, source.owners)),
            )
            .chain(
                BUILTIN_SKILL_SOURCES
                    .iter()
                    .map(|source| (&source.path, source.owners)),
            );
        let mut outside = Vec::new();
        for (source, owners) in sources {
            for os in source.os {
                let path = paths::root(source.raw);
                for owner in owners {
                    if agent(owner).is_none() {
                        outside.push(format!("{} names unknown agent `{owner}`", source.raw));
                        continue;
                    }
                    let roots: Vec<std::path::PathBuf> =
                        declared_roots_of(&super::tables(), owner, *os)
                            .into_iter()
                            .map(paths::root)
                            .collect();
                    if !roots.iter().any(|root| path.starts_with(root)) {
                        // A binary-only legacy row (`gemini`) declares no root
                        // of its own and shares a home owned by another row
                        // (`antigravity-cli`'s `~/.gemini`); its settings file
                        // and extensions directory may sit under that root.
                        let under_shared_home = roots.is_empty()
                            && super::tables().agents().iter().any(|other| {
                                other.id != *owner
                                    && declared_roots_of(&super::tables(), other.id, *os)
                                        .into_iter()
                                        .map(paths::root)
                                        .any(|root| path.starts_with(root))
                            });
                        if under_shared_home {
                            continue;
                        }
                        outside.push(format!(
                            "`{owner}` on {} scans {}, which is outside {:?}",
                            os.label(),
                            source.raw,
                            roots
                                .iter()
                                .map(|root| paths::display(root))
                                .collect::<Vec<_>>()
                        ));
                    }
                }
            }
        }
        assert!(
            outside.is_empty(),
            "a skill, plugin or hook source must sit under a declared root of its owner:\n{}",
            outside.join("\n")
        );
    }

    /// A macOS directory must not be reported as an absent probe on Linux or
    /// Windows, and a `%APPDATA%` directory must not be probed on Unix. The
    /// registry is the only list of paths, so it is the place to hold them.
    #[test]
    fn paths_do_not_leak_across_platforms() {
        for os in [Os::Linux, Os::Windows] {
            for h in HARNESSES {
                let id = h.id;
                for root in declared_roots_of(&super::tables(), id, os) {
                    assert!(
                        !root.starts_with("Library/Application Support")
                            && !root.starts_with("~/Library/"),
                        "{id} resolves the macOS path {root} on {}",
                        os.label()
                    );
                    if os != Os::Windows {
                        assert!(
                            !root.starts_with("AppData/"),
                            "{id} resolves the Windows path {root} on {}",
                            os.label()
                        );
                    }
                }
            }
        }

        assert!(
            declared_roots_of(&super::tables(), "cherry", Os::Macos)
                .iter()
                .any(|root| root.starts_with("Library/Application Support"))
        );
        assert!(
            declared_roots_of(&super::tables(), "cherry", Os::Linux)
                .contains(&".config/CherryStudio")
        );
        assert!(
            declared_roots_of(&super::tables(), "cherry", Os::Linux)
                .contains(&".var/app/com.cherry_ai.CherryStudio/config/CherryStudio")
        );
        assert!(
            declared_roots_of(&super::tables(), "cherry", Os::Windows)
                .contains(&"AppData/Roaming/CherryStudio")
        );
    }

    #[test]
    fn sources_are_scoped_to_the_platforms_they_belong_to() {
        let specs: Vec<&crate::platform::ScanPath> = HARNESSES
            .iter()
            .flat_map(|agent| agent.roots.iter())
            .chain(HARNESSES.iter().flat_map(|h| h.desktop_roots.iter()))
            .chain(builtin_tables().mcp().iter().map(|source| &source.path))
            .chain(super::MCP_DB_SOURCES.iter().map(|source| &source.path))
            .chain(builtin_tables().skills().iter().map(|source| &source.path))
            .chain(
                builtin_tables()
                    .providers()
                    .iter()
                    .map(|source| &source.path),
            )
            .collect();
        assert!(
            specs.iter().all(|spec| !spec.os.is_empty()),
            "a path must name at least one platform"
        );

        let on = |os: Os| -> Vec<&str> {
            specs
                .iter()
                .filter(|spec| spec.applies_to(os))
                .map(|spec| spec.raw)
                .collect()
        };
        let linux = on(Os::Linux);
        let windows = on(Os::Windows);
        assert!(linux.contains(&"~/.config/Code/User/mcp.json"));
        assert!(windows.contains(&"AppData/Roaming/Code/User/mcp.json"));
        assert!(windows.contains(&"~/.claude/skills"));
        assert!(linux.contains(&"~/.local/state/zot/mcp.json"));
        assert!(windows.contains(&"AppData/Local/zot/mcp.json"));

        for platform in [linux, windows] {
            assert!(
                !platform
                    .iter()
                    .any(|path| path.starts_with("~/Library/Application Support"))
            );
            assert!(!platform.iter().any(|path| path.starts_with("Library/")));
        }
    }

    /// One vendor's `~/.config/<name>` locations must agree on the platforms
    /// they exist on. A root or MCP file that applies on Windows while the same
    /// vendor's skills directory does not is two different guesses, not one
    /// decision: `~/.config` is Unix-only unless the vendor documents
    /// `%USERPROFILE%\.config` on Windows.
    #[test]
    fn config_paths_of_one_vendor_agree_on_their_platforms() {
        fn vendor(raw: &str) -> Option<&str> {
            raw.strip_prefix("~/")
                .unwrap_or(raw)
                .strip_prefix(".config/")?
                .split('/')
                .next()
        }

        let specs: Vec<&crate::platform::ScanPath> = HARNESSES
            .iter()
            .flat_map(|agent| agent.roots.iter())
            .chain(HARNESSES.iter().flat_map(|h| h.desktop_roots.iter()))
            .chain(builtin_tables().mcp().iter().map(|source| &source.path))
            .chain(super::MCP_DB_SOURCES.iter().map(|source| &source.path))
            .chain(builtin_tables().skills().iter().map(|source| &source.path))
            .collect();

        let mut by_vendor: std::collections::BTreeMap<&str, Vec<&crate::platform::ScanPath>> =
            std::collections::BTreeMap::new();
        for spec in specs {
            if let Some(vendor) = vendor(spec.raw) {
                by_vendor.entry(vendor).or_default().push(spec);
            }
        }

        let mut mismatched = Vec::new();
        for (vendor, group) in &by_vendor {
            let first = group[0];
            for spec in group.iter().skip(1) {
                if spec.os != first.os {
                    mismatched.push(format!(
                        "`{vendor}`: {} applies to {:?} but {} to {:?}",
                        first.raw, first.os, spec.raw, spec.os
                    ));
                }
            }
        }
        assert!(mismatched.is_empty(), "{mismatched:#?}");
    }

    /// A reload rebuilds only when the overlay file changed, and it keeps one
    /// table: the replaced one is dropped, not leaked, so repeated Rescans do
    /// not grow the process.
    #[test]
    fn a_reload_rebuilds_only_when_the_file_changes() {
        let dir = std::env::temp_dir().join(format!(
            "atb-registry-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let file = dir.join("registry.toml");
        std::fs::write(&file, "[[agents]]\nid = \"one\"\nname = \"One\"\n").expect("first overlay");

        let mut tables = super::Tables::new(&dir);
        let first = tables.merged.clone();
        assert!(!tables.refresh(&dir), "an unchanged file rebuilds nothing");
        assert!(
            std::sync::Arc::ptr_eq(&first, &tables.merged),
            "an unchanged reload keeps the same table"
        );

        std::fs::write(
            &file,
            "[[agents]]\nid = \"one\"\nname = \"One\"\n\n[[agents]]\nid = \"two\"\nname = \"Two\"\n",
        )
        .expect("second overlay");
        assert!(tables.refresh(&dir), "an edited file rebuilds once");
        assert!(
            !std::sync::Arc::ptr_eq(&first, &tables.merged),
            "the edited file gets a new table"
        );
        assert!(tables.merged.agents().iter().any(|agent| agent.id == "two"));
        assert_eq!(
            std::sync::Arc::strong_count(&first),
            1,
            "the old table is dropped, not kept"
        );
        assert!(
            !tables.refresh(&dir),
            "the rebuilt table is not rebuilt again"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn usage_names_resolve_to_registry_rows() {
        assert_eq!(usage_agent_id("codex"), Some("codex"));
        assert_eq!(usage_agent_id("kilo-legacy"), Some("kilo"));
        assert_eq!(usage_agent_id("augure-code"), Some("augure-cli"));
        assert_eq!(usage_agent_id("augure-desktop"), Some("augure-desktop"));
        assert_eq!(usage_agent_id("freebuff-desktop"), Some("freebuff"));
        // The IDE harnesses are the same product as the agent binary's row.
        assert_eq!(usage_agent_id("vscode-copilot"), Some("vscode"));
        assert_eq!(usage_agent_id("cursor-ide"), Some("cursor"));
        // These harness names are the registry ids themselves.
        assert_eq!(usage_agent_id("forge"), Some("forge"));
        assert_eq!(usage_agent_id("deepseek-harness"), Some("deepseek-harness"));
    }

    /// Augure's CLI and desktop app are different engines and different config
    /// trees, so one row cannot describe both: the CLI keeps a binary and the
    /// Codex-style state, the app keeps a bundle, Application Support data and
    /// its own home-level skill library, and neither inherits the other's
    /// surface.
    /// Zot keeps everything in one state directory, so its MCP list and skills
    /// are declared there rather than under a dot-directory in `$HOME`.
    #[test]
    fn zot_declares_its_state_directory_sources() {
        let def = agent("zot").expect("zot is a registry agent");
        assert!(def.roots.iter().any(
            |root| root.raw == "Library/Application Support/zot" && root.applies_to(Os::Macos)
        ));

        let mcp: Vec<&super::McpSource> = builtin_tables()
            .mcp()
            .iter()
            .filter(|source| source.owners == ["zot"])
            .collect();
        assert!(
            mcp.iter()
                .any(|source| source.path.raw.ends_with("zot/mcp.json"))
        );

        let skills: Vec<&super::SkillSource> = builtin_tables()
            .skills()
            .iter()
            .filter(|source| source.owners == ["zot"])
            .collect();
        assert!(
            skills
                .iter()
                .any(|source| source.path.raw.ends_with("zot/skills"))
        );
    }

    /// Linux desktop apps ship both natively and as Flatpaks, and the sandbox
    /// gives the Flatpak its own XDG tree under `~/.var/app`. Both are real
    /// installs, so both are declared: Cherry's app database (MCP servers and
    /// providers) and Jan's data folder (servers and skills).
    #[test]
    fn flatpak_installs_are_declared_beside_native_ones() {
        let cherry_flatpak =
            "~/.var/app/com.cherry_ai.CherryStudio/config/CherryStudio/Data/cherrystudio.sqlite";
        assert!(super::MCP_DB_SOURCES.iter().any(|source| {
            source.path.raw == cherry_flatpak && source.owners.contains(&"cherry")
        }));
        assert!(
            builtin_tables()
                .providers()
                .iter()
                .any(|source| { source.path.raw == cherry_flatpak && source.agent == "cherry" })
        );
        assert!(
            builtin_tables().skills().iter().any(|source| source.path.raw == "~/.var/app/com.cherry_ai.CherryStudio/config/CherryStudio/Data/Agents/.claude/skills"),
            "the Flatpak's skill library is declared"
        );

        let jan_flatpak = "~/.var/app/ai.jan.Jan/data/Jan/data/mcp_config.json";
        assert!(
            builtin_tables()
                .mcp()
                .iter()
                .any(|source| { source.path.raw == jan_flatpak && source.owners.contains(&"jan") })
        );
        assert!(
            builtin_tables()
                .skills()
                .iter()
                .any(|source| source.path.raw
                    == "~/.var/app/ai.jan.Jan/data/Jan/data/agent-workspace/skills")
        );
        assert!(
            declared_roots_of(&super::tables(), "jan", Os::Linux)
                .contains(&".var/app/ai.jan.Jan/data/Jan")
        );
    }

    /// Grok Build and MiniMax Code each keep their server list and skill links
    /// Nod has one local profile, always named `local`; the id under
    /// `~/.nod-desktop` names its VM, not another profile. This pins the three
    /// documented locations, including Linux, where the app is a Flatpak.
    #[test]
    fn nod_declares_one_local_profile_on_each_platform() {
        let nod: Vec<_> = super::MCP_DB_SOURCES
            .iter()
            .filter(|source| source.owners.contains(&"nod"))
            .collect();
        assert_eq!(nod.len(), 3, "one database per platform");
        for source in &nod {
            assert_eq!(source.table, "discovered_connections");
            assert!(matches!(source.kind, super::McpDbKind::Postgres));
            assert_eq!(source.owners, ["nod"]);
            assert!(
                source.path.raw.ends_with("/profiles/local/database/data"),
                "{}",
                source.path.raw
            );
        }
        let raws: Vec<&str> = nod.iter().map(|source| source.path.raw).collect();
        assert!(raws.contains(&"~/Library/Application Support/nod/profiles/local/database/data"));
        assert!(raws.contains(&"~/.var/app/io.n8n.Nod/config/nod/profiles/local/database/data"));
        assert!(raws.contains(&"AppData/Roaming/nod/profiles/local/database/data"));
    }

    /// in one data directory, and neither vendor documents a Windows location
    /// for them, so both are home-relative on every platform.
    #[test]
    fn grok_and_minimax_declare_their_config_and_skills() {
        let grok_mcp = builtin_tables()
            .mcp()
            .iter()
            .find(|source| source.label == "Grok Build")
            .expect("Grok Build declares its server file");
        assert_eq!(grok_mcp.path.raw, "~/.grok/config.toml");
        assert_eq!(grok_mcp.key, "mcp_servers");
        assert!(matches!(grok_mcp.format, super::McpFormat::Toml));
        assert_eq!(grok_mcp.owners, ["grok"]);

        let minimax_mcp = builtin_tables()
            .mcp()
            .iter()
            .find(|source| source.label == "MiniMax Code")
            .expect("MiniMax Code declares its server file");
        assert_eq!(minimax_mcp.path.raw, "~/.minimax/mcp.json");
        assert_eq!(minimax_mcp.key, "mcpServers");
        assert!(matches!(minimax_mcp.format, super::McpFormat::Json));
        assert_eq!(minimax_mcp.owners, ["minimax"]);

        for (id, root, skills) in [
            ("grok", ".grok", "~/.grok/skills"),
            ("minimax", ".minimax", "~/.minimax/skills"),
        ] {
            let def = agent(id).unwrap_or_else(|| panic!("{id} is a registry agent"));
            assert!(
                def.roots.iter().any(|declared| declared.raw == root),
                "{id} declares {root}"
            );
            let source = builtin_tables()
                .skills()
                .iter()
                .find(|source| source.path.raw == skills)
                .unwrap_or_else(|| panic!("{id} declares {skills}"));
            assert!(source.owners.contains(&id), "{skills} belongs to {id}");
        }

        assert!(agent("minimax").is_some_and(|def| def.bins.contains(&"mcode")));
    }

    /// Antigravity's App, IDE and CLI share one personal config directory; the
    /// CLI owns its sources and the IDE reads them. Its MCP file is the
    /// dedicated profile, not the legacy inline `settings.json`. Jan's Cowork
    /// store is the documented data path, not a plain `<data>/skills`.
    #[test]
    fn the_shared_antigravity_and_jan_sources_are_the_documented_ones() {
        let mcp: Vec<&str> = builtin_tables()
            .mcp()
            .iter()
            .filter(|source| source.owners == ["antigravity-cli"])
            .map(|source| source.path.raw)
            .collect();
        assert!(mcp.contains(&"~/.gemini/config/mcp_config.json"), "{mcp:?}");
        assert!(
            mcp.contains(&"~/.gemini/antigravity/mcp_config.json"),
            "{mcp:?}"
        );
        assert!(!mcp.contains(&"~/.gemini/settings.json"), "{mcp:?}");
        assert!(super::shared_readers("~/.gemini/config/mcp_config.json").contains(&"antigravity"));
        let gemini_mcp: Vec<&str> = builtin_tables()
            .mcp()
            .iter()
            .filter(|source| source.owners == ["gemini"])
            .map(|source| source.path.raw)
            .collect();
        assert_eq!(gemini_mcp, ["~/.gemini/settings.json"]);

        let jan: Vec<&str> = builtin_tables()
            .skills()
            .iter()
            .filter(|source| source.owners == ["jan"])
            .map(|source| source.path.raw)
            .collect();
        assert!(
            jan.iter().all(|path| !path.ends_with("/Jan/data/skills")),
            "{jan:?}"
        );
        assert!(
            jan.iter()
                .any(|path| path.ends_with("Jan/data/agent-workspace/skills")),
            "{jan:?}"
        );
    }

    /// Issue #8: Claude Desktop's own MCP file is read on all three platforms
    /// on the existing `claude` row, and the Linux beta's desktop entry and
    /// config root give the app a detection signal and declared root.
    #[test]
    fn claude_desktop_sources_and_signals_are_declared_on_claude_row() {
        let rows: Vec<&super::Harness> = HARNESSES.iter().filter(|h| h.id == "claude").collect();
        assert_eq!(rows.len(), 1, "one claude row");
        let def = rows[0];
        assert_eq!(def.name, "Claude Code");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert!(def.bins.contains(&"claude"));
        assert!(!def.discontinued);
        assert_eq!(def.app, "Claude");
        assert_eq!(def.linux_app, "Claude");
        assert!(
            !HARNESSES.iter().any(|h| h.id == "claude-desktop"),
            "the Desktop app must not get a second agent row"
        );
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|other| other.app == def.app)
                .count(),
            1,
            "only claude claims the Claude bundle"
        );
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|other| other.linux_app == def.linux_app)
                .count(),
            1,
            "only claude claims the Claude desktop entry"
        );

        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".claude");
        for os in [Os::Macos, Os::Linux, Os::Windows] {
            assert!(
                def.roots[0].applies_to(os),
                "~/.claude applies on {}",
                os.label()
            );
        }

        let desktop: Vec<&str> = def.desktop_roots.iter().map(|root| root.raw).collect();
        assert_eq!(desktop.len(), 3);
        let expected = [
            (Os::Macos, "Library/Application Support/Claude"),
            (Os::Windows, "AppData/Roaming/Claude"),
            (Os::Linux, ".config/Claude"),
        ];
        for (os, raw) in expected {
            let spec = def
                .desktop_roots
                .iter()
                .find(|spec| spec.raw == raw)
                .unwrap_or_else(|| panic!("missing Claude desktop root for {}", os.label()));
            assert!(spec.applies_to(os));
            for other in [Os::Macos, Os::Linux, Os::Windows] {
                if other != os {
                    assert!(!spec.applies_to(other));
                }
            }
            assert_eq!(
                crate::platform::resolve_on(spec, os),
                Some(paths::root(raw))
            );
            assert!(
                spec.raw != ".claude",
                "the CLI root and the desktop root are separate"
            );
        }

        let owned = def.mcp_owned;
        assert_eq!(owned.len(), 4);
        let sources = [
            (None, "~/.claude.json", "Claude Code"),
            (
                Some(Os::Macos),
                "~/Library/Application Support/Claude/claude_desktop_config.json",
                "Claude Desktop",
            ),
            (
                Some(Os::Windows),
                "AppData/Roaming/Claude/claude_desktop_config.json",
                "Claude Desktop",
            ),
            (
                Some(Os::Linux),
                "~/.config/Claude/claude_desktop_config.json",
                "Claude Desktop",
            ),
        ];
        let mut seen: Vec<&str> = Vec::new();
        for (os, raw, label) in sources {
            let source = owned
                .iter()
                .find(|source| source.path.raw == raw)
                .unwrap_or_else(|| panic!("claude declares {raw}"));
            assert_eq!(source.format, super::McpFormat::Json);
            assert_eq!(source.key, "mcpServers");
            assert_eq!(source.owners, ["claude"]);
            assert_eq!(source.label, label);
            assert!(!seen.contains(&raw), "{raw} declared twice");
            seen.push(raw);
            if let Some(os) = os {
                assert!(
                    source.path.applies_to(os),
                    "{raw} applies on {}",
                    os.label()
                );
                for other in [Os::Macos, Os::Linux, Os::Windows] {
                    if other != os {
                        assert!(
                            !source.path.applies_to(other),
                            "{raw} leaks onto {}",
                            other.label()
                        );
                    }
                }
                let file = paths::root(raw);
                assert!(
                    declared_roots_of(builtin_tables(), "claude", os)
                        .into_iter()
                        .map(paths::root)
                        .any(|root| file.starts_with(root)),
                    "{raw} is not under a declared claude root on {}",
                    os.label()
                );
            }
        }
    }

    /// Both installs are called Freebuff, so the labels have to carry the
    /// surface; otherwise two rows in the list read as the same product twice.
    #[test]
    fn the_two_freebuff_installs_are_named_apart() {
        assert_eq!(
            agent("freebuff").map(|def| def.name),
            Some("Freebuff Desktop")
        );
        assert_eq!(
            agent("freebuff-cli").map(|def| def.name),
            Some("Freebuff CLI")
        );
    }

    /// Augure's two libraries and MiMoCode's are category trees, not one
    /// directory per skill: Augure's CLI built-ins live under `.system` and its
    /// app's under named categories, and MiMoCode globs `{skill,skills}/**`.
    /// Reading any of them flat found no skills at all.
    #[test]
    fn nested_skill_libraries_are_catalogs() {
        let mut catalogs: Vec<&str> = builtin_tables()
            .skills()
            .iter()
            .filter(|source| source.is_catalog())
            .map(|source| source.path.raw)
            .collect();
        catalogs.sort_unstable();
        let mut expected = [
            "~/.config/mimocode/skills",
            "~/.augure/skills",
            "~/.augure-desktop/skills",
            "~/.hermes/skills",
        ];
        expected.sort_unstable();
        assert_eq!(catalogs, expected);
    }

    /// MiMoCode discovers `~/.agents/skills` unless its agents root is turned
    /// off, so a skill installed there belongs to it as well as to the others.
    #[test]
    fn mimocode_reads_the_shared_skills_hub() {
        assert!(super::shared_readers("~/.agents/skills").contains(&"mimocode"));
    }

    /// Claude Code's MCP servers are merged into MiMoCode's own `mcp` map on
    /// every ordinary run — the compatibility is on by default and stays on in
    /// mimo-only mode — so the shared home file has a reader besides Claude.
    #[test]
    fn mimocode_reads_claude_code_mcp_by_default() {
        assert!(super::shared_readers("~/.claude.json").contains(&"mimocode"));
    }

    /// The shared hubs are read by agents whose vendor does not own them, so a
    /// reader dropped from a list silently hides that agent's skills.
    #[test]
    fn shared_hubs_keep_their_documented_readers() {
        for reader in [
            "copilot", "warp", "cherry", "junie", "hanzo", "minimax", "tabnine", "rovodev", "zed",
            "gptme", "jcode", "trae", "grok", "codebuff", "freemilk", "zero",
        ] {
            assert!(
                super::shared_readers("~/.agents/skills").contains(&reader),
                "{reader} reads the .agents skills hub"
            );
        }
        for reader in [
            "cursor", "augment", "warp", "cherry", "kimi", "kilo", "gptme", "minimax", "grok",
            "codebuff", "freemilk",
        ] {
            assert!(
                super::shared_readers("~/.claude/skills").contains(&reader),
                "{reader} reads Claude Code's skills directory"
            );
        }
        for reader in ["cursor", "kimi", "minimax", "freemilk"] {
            assert!(
                super::shared_readers("~/.codex/skills").contains(&reader),
                "{reader} scans Codex's skills directory"
            );
        }
        assert!(super::shared_readers("~/.config/agents/skills").contains(&"goose"));
        assert!(super::shared_readers("~/.config/agents/skills").contains(&"raycast"));
        // Only the products that read the shared MCP file back are named; the
        // rest of the `.agents` readers take the skills convention alone.
        assert_eq!(
            super::shared_readers("~/.agents/mcp.json"),
            ["freebuff", "freebuff-cli", "zcode", "codebuff"]
        );
        assert!(super::shared_readers("~/.lmstudio/skills").contains(&"bionic"));
    }

    /// A provider source naming no registry agent would drop every provider
    /// in its file with nothing to show, and a duplicated (agent, path)
    /// would read one file twice. Both are registry typos, held here.
    #[test]
    fn provider_sources_name_real_agents_once_each() {
        let mut seen: Vec<(String, String)> = Vec::new();
        for source in builtin_tables().providers() {
            assert!(
                agent(source.agent).is_some(),
                "{} names unknown agent {}",
                source.path.raw,
                source.agent
            );
            let key = (source.agent.to_string(), source.path.raw.to_string());
            assert!(
                !seen.contains(&key),
                "provider source {} declared twice for {}",
                source.path.raw,
                source.agent
            );
            seen.push(key);
            if let Some(auth) = source.auth_path {
                assert!(
                    std::path::Path::new(auth.raw).extension().is_some()
                        || auth.raw.ends_with(".json"),
                    "auth store {} for {} does not name a file",
                    auth.raw,
                    source.agent
                );
            }
        }
        // The queryable set is a deliberate, surveyed list: an agent gaining
        // a source here should also gain a row in docs/model-providers.md.
        for id in [
            "codex",
            "opencode",
            "claude",
            "vibe",
            "zed",
            "goose",
            "pi",
            "kimi",
            "hermes",
            "minimax",
            "copilot",
            "cherry",
            "grok",
            "openclaw",
            "augure-desktop",
            "chatgpt",
            "freebuff",
            "freebuff-cli",
            "codebuff",
            "ollama",
            "unsloth",
            "crush",
            "roocode",
            "trae",
            "qoder",
            "nod",
            "openworker",
            "warp",
            "commandcode",
            "hanzo",
            "augment",
            "devin",
            "tabnine",
            "rovodev",
            "muse",
            "gemini",
            "bionic",
        ] {
            assert!(super::queryable(id), "{id} is queryable for providers");
        }
        let settings = builtin_tables()
            .providers()
            .iter()
            .find(|source| source.path.raw == "~/.gemini/settings.json")
            .expect("Gemini CLI's settings file is a provider source");
        assert_eq!(settings.agent, "gemini");
        assert!(
            builtin_tables()
                .providers()
                .iter()
                .any(|source| source.agent == "antigravity-cli"
                    && source.path.raw == "~/.gemini/antigravity-cli/settings.json"),
            "Antigravity keeps its own settings provider source"
        );
        assert!(!super::queryable("amp"), "amp connections are cloud-side");
        assert!(
            !super::queryable("windsurf"),
            "windsurf has no local provider file"
        );
        assert!(
            !super::queryable("antigravity"),
            "antigravity IDE models are cloud-side"
        );
        assert!(
            !super::queryable("lmstudio"),
            "LM Studio is the local provider, not a provider consumer"
        );
    }

    /// OpenCode declares the `mcp` container: V1 keeps servers directly under
    /// it, V2 nests them under `mcp.servers` with `timeout` beside them.
    #[test]
    fn opencode_declares_the_mcp_container() {
        let source = builtin_tables()
            .mcp()
            .iter()
            .find(|source| source.path.raw == "~/.config/opencode/opencode.json")
            .expect("OpenCode declares its server file");
        assert_eq!(source.key, "mcp");
    }

    /// Sourcegraph Cody reaches EOL on 31 January 2027. The row stays active
    /// until then; from 1 February 2027 the only registry change needed to
    /// hide a Cody row with no `~/.sourcegraph` directory is
    /// `discontinued: true` (pinned by detect's discontinued-row test).
    #[test]
    fn t3code_row_declares_settings_mcp_and_desktop_signals() {
        let rows: Vec<&super::Harness> = HARNESSES.iter().filter(|h| h.id == "t3code").collect();
        assert_eq!(rows.len(), 1, "exactly one t3code row");
        let def = rows[0];
        assert_eq!(def.name, "T3 Code");
        assert_eq!(def.kind, crate::model::AgentKind::Desktop);
        assert!(def.bins.is_empty());
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".t3");
        assert!(def.roots[0].applies_to(Os::Macos));
        assert!(def.roots[0].applies_to(Os::Linux));
        assert!(def.roots[0].applies_to(Os::Windows));
        assert_eq!(def.app, "T3 Code (Beta)");
        assert_eq!(def.linux_app, "T3 Code (Beta)");
        assert!(!def.discontinued);
        assert_eq!(def.desktop_roots.len(), 2);
        let desktop: Vec<&str> = def.desktop_roots.iter().map(|root| root.raw).collect();
        assert_eq!(
            desktop,
            [
                "Library/Application Support/t3code-v2",
                "Library/Application Support/T3 Code (Beta)",
            ]
        );
        for root in def.desktop_roots {
            assert!(root.applies_to(Os::Macos));
            assert!(!root.applies_to(Os::Linux));
            assert!(!root.applies_to(Os::Windows));
        }
        assert!(def.vendor_mcp_cli.is_none());
        assert!(def.usage_aliases.is_empty());
        assert!(def.skill_owned.is_empty());
        assert!(def.provider_owned.is_empty());
        assert!(def.plugin_owned.is_empty());
        assert!(def.hook_owned.is_empty());
        assert!(!super::discontinued("t3code"));
        assert!(!super::queryable("t3code"));
        for hub in [
            "~/.agents/skills",
            "~/.claude/skills",
            "~/.gemini/config/skills",
        ] {
            assert!(!super::shared_readers(hub).contains(&"t3code"), "{hub}");
        }

        assert_eq!(def.mcp_owned.len(), 1);
        let source = &def.mcp_owned[0];
        assert_eq!(source.path.raw, "~/.t3/userdata/settings.json");
        assert!(source.path.applies_to(Os::Macos));
        assert!(source.path.applies_to(Os::Linux));
        assert!(source.path.applies_to(Os::Windows));
        assert_eq!(source.format, super::McpFormat::T3Json);
        assert_eq!(source.key, "mcpServers");
        assert_eq!(source.owners, ["t3code"]);
        assert_eq!(source.label, "T3 Code");
        assert!(source.format.writable_under(source.key));
    }

    #[test]
    fn cody_row_declares_documented_mcp_and_is_not_discontinued_yet() {
        let rows: Vec<&super::Harness> = HARNESSES.iter().filter(|h| h.id == "cody").collect();
        assert_eq!(rows.len(), 1, "exactly one cody row");
        let def = rows[0];
        assert_eq!(def.name, "Sourcegraph Cody");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert_eq!(def.bins, ["cody"]);
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".sourcegraph");
        assert!(def.roots[0].applies_to(Os::Macos));
        assert!(def.roots[0].applies_to(Os::Linux));
        assert!(def.roots[0].applies_to(Os::Windows));
        assert_eq!(def.app, "");
        assert_eq!(def.linux_app, "");
        assert!(!def.discontinued);
        assert!(def.desktop_roots.is_empty());
        assert!(def.vendor_mcp_cli.is_none());
        assert!(def.usage_aliases.is_empty());
        assert!(def.skill_owned.is_empty());
        assert!(def.provider_owned.is_empty());
        assert!(def.plugin_owned.is_empty());
        assert!(def.hook_owned.is_empty());
        assert!(!super::discontinued("cody"));
        assert!(!super::queryable("cody"));
        assert!(!super::shared_readers("~/.agents/skills").contains(&"cody"));

        assert_eq!(def.mcp_owned.len(), 4);
        for source in def.mcp_owned {
            assert_eq!(source.owners, ["cody"]);
            assert_eq!(source.key, "cody.mcpServers");
            assert!(!source.path.raw.contains("cody/mcp.json"));
        }
        let hocon: Vec<&super::McpSource> = def
            .mcp_owned
            .iter()
            .filter(|source| matches!(source.format, super::McpFormat::Hocon))
            .collect();
        assert_eq!(hocon.len(), 1);
        assert_eq!(hocon[0].path.raw, "~/.sourcegraph/cody_settings.json");
        assert_eq!(hocon[0].path.os, &[Os::Macos, Os::Linux, Os::Windows]);

        let expected = [
            (
                Os::Macos,
                "~/Library/Application Support/Code/User/settings.json",
            ),
            (Os::Linux, "~/.config/Code/User/settings.json"),
            (Os::Windows, "AppData/Roaming/Code/User/settings.json"),
        ];
        for (os, raw) in expected {
            let source = def
                .mcp_owned
                .iter()
                .find(|source| source.path.raw == raw)
                .unwrap_or_else(|| panic!("cody declares {raw}"));
            assert!(matches!(source.format, super::McpFormat::Jsonc));
            assert_eq!(source.path.os, &[os]);
        }
    }

    /// FreeMilk: one Mac Catalyst app, an integrations-list MCP file that is
    /// read-only, one own skill directory, the three skill hubs as readers, and
    /// no provider source (the Keychain holds the sign-ins).
    #[test]
    fn freemilk_row_declares_its_integrations_and_skills() {
        let rows: Vec<&super::Harness> = HARNESSES.iter().filter(|h| h.id == "freemilk").collect();
        assert_eq!(rows.len(), 1, "exactly one freemilk row");
        let def = rows[0];
        assert_eq!(def.name, "FreeMilk");
        assert_eq!(def.kind, crate::model::AgentKind::Desktop);
        assert!(def.bins.is_empty(), "FreeMilk ships no CLI binary");
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, "Library/Application Support/FreeMilk");
        assert_eq!(def.roots[0].os, &[Os::Macos]);
        assert_eq!(def.app, "FreeMilk");
        assert_eq!(def.linux_app, "");
        assert!(!def.discontinued);
        let desktop: Vec<&str> = def.desktop_roots.iter().map(|root| root.raw).collect();
        assert_eq!(
            desktop,
            [
                "Library/Application Support/FreeMilk",
                "/Applications/FreeMilk.app",
            ]
        );
        for root in def.desktop_roots {
            assert_eq!(root.os, &[Os::Macos]);
        }
        assert!(def.vendor_mcp_cli.is_none());
        assert!(def.usage_aliases.is_empty());
        assert!(def.provider_owned.is_empty());
        assert!(def.plugin_owned.is_empty());
        assert!(def.hook_owned.is_empty());
        assert!(!super::discontinued("freemilk"));
        assert!(!super::queryable("freemilk"));

        assert_eq!(def.mcp_owned.len(), 1);
        let source = &def.mcp_owned[0];
        assert_eq!(
            source.path.raw,
            "~/Library/Application Support/FreeMilk/PCIntegrations/integrations.json"
        );
        assert_eq!(source.path.os, &[Os::Macos]);
        assert_eq!(source.format, super::McpFormat::FreeMilkJson);
        assert_eq!(source.key, "");
        assert_eq!(source.owners, ["freemilk"]);
        assert!(!source.format.writable_under(source.key));

        assert_eq!(def.skill_owned.len(), 1);
        let skills = &def.skill_owned[0];
        assert_eq!(
            skills.path.raw,
            "~/Library/Application Support/FreeMilk/PCSkills"
        );
        assert_eq!(skills.path.os, &[Os::Macos]);
        assert_eq!(skills.owners, ["freemilk"]);

        let bundled: Vec<&super::SkillSource> = BUILTIN_SKILL_SOURCES
            .iter()
            .filter(|source| source.owners == ["freemilk"])
            .collect();
        assert_eq!(bundled.len(), 3, "one built-in source per project kind");
        assert_eq!(
            bundled
                .iter()
                .map(|source| source.path.raw)
                .collect::<Vec<_>>(),
            [
                "/Applications/FreeMilk.app/Contents/Resources/Skills/game",
                "/Applications/FreeMilk.app/Contents/Resources/Skills/game3d",
                "/Applications/FreeMilk.app/Contents/Resources/Skills/ios",
            ]
        );
        for source in bundled {
            assert_eq!(source.label, "FreeMilk");
            assert_eq!(source.path.os, &[Os::Macos]);
            assert!(
                !source.is_catalog(),
                "each category folder is its own flat source"
            );
        }

        let switches: Vec<&super::SkillToggleSource> = super::SKILL_TOGGLE_SOURCES
            .iter()
            .filter(|source| source.agent == "freemilk")
            .collect();
        assert_eq!(switches.len(), 2, "per-skill and whole-hub switches");
        let off = switches
            .iter()
            .find(|source| source.path.raw.ends_with("skills.json"))
            .expect("the per-skill off-switch file");
        assert_eq!(
            off.path.raw,
            "~/Library/Application Support/FreeMilk/PCSkills/skills.json"
        );
        assert_eq!(off.path.os, &[Os::Macos]);
        assert_eq!(off.key, "off");
        assert!(matches!(off.format, super::SkillToggleFormat::JsonOffPaths));
        assert!(!off.ignore_case);
        let hubs = switches
            .iter()
            .find(|source| source.path.raw.ends_with("ai.milq.mobile.plist"))
            .expect("the whole-hub switch file");
        assert_eq!(hubs.path.raw, "~/Library/Preferences/ai.milq.mobile.plist");
        assert_eq!(hubs.path.os, &[Os::Macos]);
        assert_eq!(hubs.key, "freemilk.skills.");
        assert!(matches!(
            hubs.format,
            super::SkillToggleFormat::PlistSwitches
        ));
        assert!(!hubs.ignore_case);

        for hub in ["~/.agents/skills", "~/.claude/skills", "~/.codex/skills"] {
            assert!(
                super::shared_readers(hub).contains(&"freemilk"),
                "freemilk reads {hub}"
            );
        }
    }

    /// Zero: a Unix CLI with split config/data roots, a read-only config.json
    /// for MCP and providers, a data-directory skill source plus the shared
    /// hub, a plugin directory with manifest enablement, and one hook file.
    #[test]
    fn zero_row_declares_defaults_sources_and_readers() {
        let rows: Vec<&super::Harness> = HARNESSES.iter().filter(|h| h.id == "zero").collect();
        assert_eq!(rows.len(), 1, "exactly one zero row");
        let def = rows[0];
        assert_eq!(def.name, "Zero");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert_eq!(def.bins, ["zero"]);
        let roots: Vec<&str> = def.roots.iter().map(|root| root.raw).collect();
        assert_eq!(roots, [".config/zero", ".local/share/zero"]);
        for root in def.roots {
            assert_eq!(root.os, &[Os::Macos, Os::Linux]);
        }
        assert_eq!(def.app, "");
        assert_eq!(def.linux_app, "");
        assert!(!def.discontinued);
        assert!(def.desktop_roots.is_empty());
        assert!(def.vendor_mcp_cli.is_none());
        assert!(def.usage_aliases.is_empty());

        assert_eq!(def.mcp_owned.len(), 1);
        let mcp = &def.mcp_owned[0];
        assert_eq!(mcp.path.raw, "~/.config/zero/config.json");
        assert_eq!(mcp.path.os, &[Os::Macos, Os::Linux]);
        assert_eq!(mcp.format, super::McpFormat::ZeroJson);
        assert_eq!(mcp.key, "mcp.servers");
        assert_eq!(mcp.owners, ["zero"]);
        assert!(!mcp.format.writable_under(mcp.key));

        assert_eq!(def.skill_owned.len(), 1);
        let skill = &def.skill_owned[0];
        assert_eq!(skill.path.raw, "~/.local/share/zero/skills");
        assert_eq!(skill.owners, ["zero"]);

        assert_eq!(def.provider_owned.len(), 1);
        let provider = &def.provider_owned[0];
        assert_eq!(provider.path.raw, "~/.config/zero/config.json");
        assert_eq!(provider.format, crate::registry::ProviderFormat::ZeroJson);
        assert_eq!(provider.agent, "zero");
        assert!(provider.auth_path.is_none());

        assert_eq!(def.plugin_owned.len(), 1);
        let plugin = &def.plugin_owned[0];
        assert_eq!(plugin.path.raw, "~/.config/zero/plugins");
        assert_eq!(plugin.format, super::PluginFormat::ZeroDirectory);
        assert_eq!(plugin.manifest, Some("plugin.json"));
        assert_eq!(plugin.ignore, ["plugins.lock", ".zero-install.lock"]);
        assert_eq!(plugin.owners, ["zero"]);

        assert_eq!(def.hook_owned.len(), 1);
        let hook = &def.hook_owned[0];
        assert_eq!(hook.path.raw, "~/.config/zero/hooks.json");
        assert_eq!(hook.format, super::HookFormat::ZeroJson);
        assert_eq!(hook.keys, ["hooks"]);
        assert_eq!(hook.owners, ["zero"]);

        assert!(super::shared_readers("~/.agents/skills").contains(&"zero"));
    }

    #[test]
    fn t3code_and_paseo_are_dual_orchestrators_with_host_sources() {
        use crate::model::{AgentRole, HostFormat};
        let t3 = agent("t3code").expect("t3code row");
        assert_eq!(t3.roles, [AgentRole::Harness, AgentRole::Orchestrator]);
        assert_eq!(t3.host_sources.len(), 1);
        assert_eq!(t3.host_sources[0].format, HostFormat::ProviderInstances);
        assert_eq!(t3.host_sources[0].path.raw, "~/.t3/userdata/settings.json");
        assert!(t3.hosts.contains(&"opencode"));
        assert!(t3.hosts.contains(&"antigravity-cli"));

        let paseo = agent("paseo").expect("paseo row");
        assert_eq!(paseo.roles, [AgentRole::Harness, AgentRole::Orchestrator]);
        assert_eq!(paseo.host_sources.len(), 1);
        assert_eq!(paseo.host_sources[0].format, HostFormat::AgentProviders);
        assert_eq!(paseo.host_sources[0].path.raw, "~/.paseo/config.json");
        assert!(paseo.hosts.contains(&"omp"));
        // Own plugin source is unchanged.
        assert_eq!(paseo.plugin_owned.len(), 1);
    }

    #[test]
    fn every_row_has_a_role_and_known_host_ids() {
        use crate::model::AgentRole;
        let ids: std::collections::BTreeSet<&str> = HARNESSES.iter().map(|h| h.id).collect();
        for h in HARNESSES {
            assert!(!h.roles.is_empty(), "{} has no role", h.id);
            assert!(
                h.roles.contains(&AgentRole::Harness) || h.roles.contains(&AgentRole::Orchestrator),
                "{} has an unknown role",
                h.id
            );
            for host in h.hosts {
                assert!(ids.contains(host), "{} names unknown host {host}", h.id);
                assert_ne!(*host, h.id, "{} hosts itself", h.id);
            }
        }
    }

    #[test]
    fn openchamber_row_is_an_orchestrator_only_with_no_owned_sources() {
        use crate::model::AgentRole;
        let rows: Vec<&super::Harness> =
            HARNESSES.iter().filter(|h| h.id == "openchamber").collect();
        assert_eq!(rows.len(), 1, "exactly one openchamber row");
        let def = rows[0];
        assert_eq!(def.name, "OpenChamber");
        assert_eq!(def.kind, crate::model::AgentKind::Desktop);
        assert_eq!(def.roles, [AgentRole::Orchestrator]);
        assert_eq!(def.hosts, ["opencode"]);
        assert!(def.host_sources.is_empty());
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".config/openchamber");
        assert!(def.mcp_owned.is_empty());
        assert!(def.skill_owned.is_empty());
        assert!(def.provider_owned.is_empty());
        assert!(def.plugin_owned.is_empty());
        assert!(def.hook_owned.is_empty());
        for path in [
            "~/.config/opencode/opencode.json",
            "~/.config/opencode/opencode.jsonc",
        ] {
            assert!(!super::shared_readers(path).contains(&"openchamber"));
        }
    }

    #[test]
    fn codenomad_row_is_an_orchestrator_only_with_no_owned_sources() {
        use crate::model::AgentRole;
        let rows: Vec<&super::Harness> = HARNESSES.iter().filter(|h| h.id == "codenomad").collect();
        assert_eq!(rows.len(), 1, "exactly one codenomad row");
        let def = rows[0];
        assert_eq!(def.name, "CodeNomad");
        assert_eq!(def.kind, crate::model::AgentKind::Desktop);
        assert_eq!(def.roles, [AgentRole::Orchestrator]);
        assert_eq!(def.hosts, ["opencode"]);
        assert!(def.host_sources.is_empty());
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".config/codenomad");
        assert!(def.mcp_owned.is_empty());
        assert!(def.skill_owned.is_empty());
        assert!(def.provider_owned.is_empty());
        assert!(def.plugin_owned.is_empty());
        assert!(def.hook_owned.is_empty());
        // No Shared Readers entry on OpenCode's config paths.
        for path in [
            "~/.config/opencode/opencode.json",
            "~/.config/opencode/opencode.jsonc",
        ] {
            assert!(!super::shared_readers(path).contains(&"codenomad"));
        }
    }

    #[test]
    fn intent_row_is_an_orchestrator_with_verified_surfaces() {
        use crate::model::AgentRole;
        let rows: Vec<&super::Harness> = HARNESSES.iter().filter(|h| h.id == "intent").collect();
        assert_eq!(rows.len(), 1, "exactly one intent row");
        let def = rows[0];
        assert_eq!(def.name, "Intent");
        assert_eq!(def.kind, crate::model::AgentKind::Desktop);
        assert!(def.bins.is_empty());
        assert_eq!(def.roles, [AgentRole::Orchestrator]);
        assert_eq!(
            def.hosts,
            [
                "augment",
                "claude",
                "cursor",
                "deepseek-harness",
                "antigravity-cli",
                "grok",
                "codex",
                "opencode",
                "pi",
                "unsloth",
                "factory",
            ]
        );
        assert!(def.host_sources.is_empty());
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".intent");
        assert_eq!(def.app, "Intent");
        assert_eq!(def.linux_app, "Intent");
        assert!(def.desktop_roots.is_empty());
        assert!(def.mcp_owned.is_empty());
        assert!(def.provider_owned.is_empty());
        assert!(def.hook_owned.is_empty());
        assert_eq!(def.skill_owned.len(), 1);
        assert_eq!(def.skill_owned[0].path.raw, "~/.intent/skills");
        assert_eq!(def.skill_owned[0].owners, ["intent"]);
        assert_eq!(def.plugin_owned.len(), 1);
        let plugin = &def.plugin_owned[0];
        assert_eq!(plugin.path.raw, "~/.intent/plugins.json");
        assert_eq!(plugin.format, super::PluginFormat::JsonMap);
        assert_eq!(plugin.keys, ["plugins"]);
        assert_eq!(plugin.owners, ["intent"]);
        for hub in ["~/.agents/skills", "~/.claude/skills", "~/.augment/skills"] {
            assert!(
                super::shared_readers(hub).contains(&"intent"),
                "intent is a reader of {hub}"
            );
        }
        let opaque = super::OPAQUE_MCP_SOURCES
            .iter()
            .find(|source| source.agent == "intent")
            .expect("intent has an opaque MCP store");
        assert_eq!(opaque.path.raw, "intent/.secrets.json");
    }

    #[test]
    fn paseo_row_declares_config_plugins_and_no_shared_skill_readers() {
        let rows: Vec<&super::Harness> = HARNESSES.iter().filter(|h| h.id == "paseo").collect();
        assert_eq!(rows.len(), 1, "exactly one paseo row");
        let def = rows[0];
        assert_eq!(def.name, "Paseo");
        assert_eq!(def.kind, crate::model::AgentKind::Desktop);
        assert!(def.bins.is_empty());
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".paseo");
        assert!(def.roots[0].applies_to(Os::Macos));
        assert!(def.roots[0].applies_to(Os::Linux));
        assert!(def.roots[0].applies_to(Os::Windows));
        assert_eq!(def.app, "Paseo");
        assert_eq!(def.linux_app, "Paseo");
        assert!(!def.discontinued);
        assert!(def.desktop_roots.is_empty());
        assert!(def.vendor_mcp_cli.is_none());
        assert!(def.usage_aliases.is_empty());
        assert!(def.mcp_owned.is_empty());
        assert!(def.skill_owned.is_empty());
        assert!(def.provider_owned.is_empty());
        assert!(def.hook_owned.is_empty());
        assert!(!super::discontinued("paseo"));
        assert!(!super::queryable("paseo"));

        assert_eq!(def.plugin_owned.len(), 1);
        let plugin = &def.plugin_owned[0];
        assert_eq!(plugin.path.raw, "~/.paseo/config.json");
        assert_eq!(plugin.format, super::PluginFormat::PaseoJson);
        assert_eq!(plugin.keys, ["plugins"]);
        assert_eq!(plugin.owners, ["paseo"]);
        assert!(plugin.path.applies_to(Os::Macos));
        assert!(plugin.path.applies_to(Os::Linux));
        assert!(plugin.path.applies_to(Os::Windows));

        // Paseo installs its bundled orchestration skills into hosted agents'
        // hubs; it does not read user skills there.
        for hub in [
            "~/.agents/skills",
            "~/.claude/skills",
            "~/.gemini/config/skills",
            "~/.codex/skills",
        ] {
            assert!(
                !super::shared_readers(hub).contains(&"paseo"),
                "paseo is not a reader of {hub}"
            );
        }
    }

    /// A toggle file is only useful for the agent that owns or reads the skills
    /// it switches off: a stray id would mark copies that app never reads.
    #[test]
    fn skill_toggle_sources_name_their_owning_agent() {
        let reads_any_skill = |id: &str| {
            builtin_tables()
                .skills()
                .iter()
                .any(|s| s.owners.contains(&id) || super::shared_readers(s.path.raw).contains(&id))
        };
        for source in super::SKILL_TOGGLE_SOURCES {
            assert!(
                agent(source.agent).is_some(),
                "{} names {}",
                source.label,
                source.agent
            );
            assert!(
                reads_any_skill(source.agent),
                "{} toggles skills it neither owns nor reads",
                source.label
            );
        }
    }

    /// Antigravity's four surfaces are split across two rows: `antigravity-cli`
    /// (named Antigravity) covers the `agy` CLI and the App bundle, while
    /// `antigravity` (named Antigravity IDE) covers the IDE App bundle and the
    /// VS Code extension. Legacy Gemini CLI shares `~/.gemini` without owning it.
    #[test]
    fn antigravity_rows_split_the_four_surfaces() {
        let cli = agent("antigravity-cli").expect("the Antigravity row");
        assert_eq!(cli.name, "Antigravity");
        assert_eq!(cli.app, "Antigravity");
        assert_eq!(cli.linux_app, "Antigravity");
        assert_eq!(cli.kind, crate::model::AgentKind::Cli);
        assert_eq!(cli.bins, ["agy", "~/.local/bin/agy"]);
        assert_eq!(cli.roots.len(), 1);
        assert_eq!(cli.roots[0].raw, ".gemini");
        assert_eq!(cli.desktop_roots.len(), 1);
        assert_eq!(cli.desktop_roots[0].raw, ".gemini/antigravity");
        assert_eq!(cli.vendor_mcp_cli, Some("agy"));

        let ide = agent("antigravity").expect("the Antigravity IDE row");
        assert_eq!(ide.name, "Antigravity IDE");
        assert_eq!(ide.app, "Antigravity IDE");
        assert_eq!(ide.linux_app, "Antigravity IDE");
        assert_eq!(ide.kind, crate::model::AgentKind::Desktop);
        assert!(ide.bins.is_empty());
        assert_eq!(ide.desktop_roots.len(), 1);
        assert_eq!(ide.desktop_roots[0].raw, ".gemini/antigravity-ide");
        assert!(ide.roots.iter().any(|root| root.raw == ".antigravity-ide"));
        assert!(ide.roots.iter().any(|root| root.raw == ".agent"));

        let gemini = agent("gemini").expect("the legacy Gemini CLI row");
        assert_eq!(gemini.name, "Gemini CLI");
        assert_eq!(gemini.kind, crate::model::AgentKind::Cli);
        assert_eq!(gemini.bins, ["gemini"]);
        assert!(
            gemini.roots.is_empty(),
            "gemini shares antigravity-cli's root"
        );
        assert!(!gemini.discontinued);
        assert!(
            !HARNESSES
                .iter()
                .any(|h| h.id == "antigravity-app" || h.id == "antigravity-vscode"),
            "the App and the VS Code extension are surfaces, not rows"
        );

        let signal = super::IDE_EXTENSIONS
            .iter()
            .find(|signal| signal.agent == "antigravity")
            .expect("the VS Code extension signal");
        assert_eq!(signal.host.raw, ".vscode/extensions");
        assert_eq!(signal.prefix, "google.google-antigravity-");

        let owners = |path: &str| -> Vec<&'static str> {
            let mut owners: Vec<&'static str> = builtin_tables()
                .mcp()
                .iter()
                .filter(|source| source.path.raw == path)
                .flat_map(|source| source.owners.iter().copied())
                .collect();
            owners.sort_unstable();
            owners
        };
        assert_eq!(owners("~/.gemini/settings.json"), ["gemini"]);
        assert_eq!(
            owners("~/.gemini/config/mcp_config.json"),
            ["antigravity-cli"]
        );
        assert_eq!(
            owners("~/.gemini/antigravity/mcp_config.json"),
            ["antigravity-cli"]
        );
        assert_eq!(
            owners("~/.gemini/antigravity-ide/mcp_config.json"),
            ["antigravity"]
        );
        assert!(
            builtin_tables().skills().iter().any(|s| {
                s.path.raw == "~/.gemini/antigravity/skills" && s.owners == ["antigravity-cli"]
            }),
            "the App's per-surface skill directory is read"
        );
        for path in [
            "~/.gemini/antigravity/builtin/skills",
            "~/.gemini/antigravity/builtin/contrib/skills",
        ] {
            assert!(
                BUILTIN_SKILL_SOURCES
                    .iter()
                    .any(|s| s.path.raw == path && s.owners == ["antigravity-cli"]),
                "the App built-in skills are read at {path}"
            );
        }
        assert!(builtin_tables().plugins().iter().any(|p| {
            p.path.raw == "~/.gemini/antigravity-ide/plugins" && p.owners == ["antigravity"]
        }));
        assert!(builtin_tables().plugins().iter().any(|p| {
            p.path.raw == "~/.gemini/extensions"
                && p.owners == ["gemini"]
                && p.manifest == Some("gemini-extension.json")
        }));
        assert!(
            builtin_tables()
                .hooks()
                .iter()
                .any(|h| h.path.raw == "~/.gemini/settings.json" && h.owners == ["gemini"])
        );
        assert!(super::shared_readers("~/.gemini/config/skills").contains(&"antigravity"));
        assert!(super::shared_readers("~/.gemini/config/skills").contains(&"gemini"));
        assert!(super::shared_readers("~/.gemini/skills").contains(&"gemini"));
        let toggle = super::SKILL_TOGGLE_SOURCES
            .iter()
            .find(|s| s.path.raw == "~/.gemini/settings.json")
            .expect("Gemini CLI's skill toggle");
        assert_eq!(toggle.agent, "gemini");
        let provider = builtin_tables()
            .providers()
            .iter()
            .find(|p| p.path.raw == "~/.gemini/settings.json")
            .expect("Gemini CLI's settings provider source");
        assert_eq!(provider.agent, "gemini");
        assert!(builtin_tables().providers().iter().any(|p| {
            p.path.raw == "~/.gemini/antigravity-cli/settings.json" && p.agent == "antigravity-cli"
        }));
    }

    /// The capability the UI offers must come from the declared format and key:
    /// a YAML row is readable but its toggle would be refused, and so is a file
    /// whose server map has no key to write under or, for TOML, sits on a path.
    #[test]
    fn only_the_sources_the_editor_can_write_are_writable() {
        for source in builtin_tables().mcp() {
            let yaml = matches!(
                source.format,
                super::McpFormat::Yaml
                    | super::McpFormat::YamlList
                    | super::McpFormat::Hocon
                    | super::McpFormat::ZeroJson
                    | super::McpFormat::BionicJson
            );
            let toml_path = source.format == super::McpFormat::Toml && source.key.contains('.');
            let writable = !yaml && !toml_path && !source.key.is_empty();
            assert_eq!(
                source.format.writable_under(source.key),
                writable,
                "{} ({})",
                source.label,
                source.path.raw
            );
        }

        for path in [
            "~/.zcode/cli/config.json",
            "~/.config/amp/settings.json",
            "~/.openclaw/openclaw.json",
        ] {
            let source = builtin_tables()
                .mcp()
                .iter()
                .find(|source| source.path.raw == path)
                .unwrap_or_else(|| panic!("a source is declared for {path}"));
            assert!(
                source.format.writable_under(source.key),
                "{path} holds a JSON dotted key the writer follows"
            );
        }

        for path in [
            "~/.aider-desk/mcp-servers.json",
            "~/.config/gptme/config.toml",
        ] {
            let source = builtin_tables()
                .mcp()
                .iter()
                .find(|source| source.path.raw == path)
                .unwrap_or_else(|| panic!("a source is declared for {path}"));
            assert!(
                !source.format.writable_under(source.key),
                "{path} must not offer an edit"
            );
        }
    }

    /// Each surveyed CLI names its own binary, its data directory, its server
    /// file and its skill library, so a dropped or renamed path fails here
    /// rather than as a missing row on the user's machine.
    #[test]
    fn the_surveyed_clis_declare_their_files() {
        for (id, bin, mcp, key, skills) in [
            (
                "devin",
                "devin",
                "~/.config/devin/mcp_config.json",
                "mcpServers",
                "~/.config/devin/skills",
            ),
            (
                "tabnine",
                "tabnine",
                "~/.tabnine/agent/settings.json",
                "mcpServers",
                "~/.tabnine/agent/skills",
            ),
            (
                "rovodev",
                "acli",
                "~/.rovodev/mcp.json",
                "mcpServers",
                "~/.rovodev/skills",
            ),
            (
                "aider-desk",
                "",
                "~/.aider-desk/mcp-servers.json",
                "",
                "~/.aider-desk/skills",
            ),
            (
                "openinterpreter",
                "interpreter",
                "~/.openinterpreter/config.toml",
                "mcp_servers",
                "~/.openinterpreter/skills",
            ),
            (
                "gptme",
                "gptme",
                "~/.config/gptme/config.toml",
                "mcp.servers",
                "~/.config/gptme/skills",
            ),
            (
                "openclaw",
                "openclaw",
                "~/.openclaw/openclaw.json",
                "mcp.servers",
                "~/.openclaw/skills",
            ),
        ] {
            let def = agent(id).unwrap_or_else(|| panic!("{id} is a registry agent"));
            if !bin.is_empty() {
                assert!(def.bins.contains(&bin), "{id} declares the {bin} binary");
            }

            let source = builtin_tables()
                .mcp()
                .iter()
                .find(|source| source.path.raw == mcp)
                .unwrap_or_else(|| panic!("{id} declares {mcp}"));
            assert!(source.owners.contains(&id), "{mcp} belongs to {id}");
            assert_eq!(source.key, key, "{mcp} key");

            let library = builtin_tables()
                .skills()
                .iter()
                .find(|source| source.path.raw == skills)
                .unwrap_or_else(|| panic!("{id} declares {skills}"));
            assert!(library.owners.contains(&id), "{skills} belongs to {id}");
        }
    }

    /// Warp's provider table lists every third-party home file it reads, and the
    /// cross-agent `.agents/.mcp.json` is one of them.
    #[test]
    fn warp_reads_third_party_mcp_files() {
        for path in [
            "~/.agents/.mcp.json",
            "~/.claude.json",
            "~/.codex/config.toml",
        ] {
            assert!(
                super::shared_readers(path).contains(&"warp"),
                "warp reads {path}"
            );
        }
    }

    /// Zed resolves its configuration directory through XDG on macOS as well as
    /// Linux, so a home-level `~/.zed/settings.json` was the wrong file there.
    #[test]
    fn zed_settings_are_xdg_on_macos_and_linux() {
        let zed: Vec<&str> = builtin_tables()
            .mcp()
            .iter()
            .filter(|source| source.label == "Zed")
            .map(|source| source.path.raw)
            .collect();
        assert!(
            zed.contains(&"~/.config/zed/settings.json"),
            "Zed's user settings are XDG on macOS and Linux: {zed:?}"
        );
        assert!(!zed.contains(&"~/.zed/settings.json"));
    }

    #[test]
    fn augure_is_two_agents_with_their_own_surfaces() {
        let cli = agent("augure-cli").expect("the CLI is a registry agent");
        assert!(cli.bins.contains(&"augure"));
        assert!(cli.roots.iter().any(|root| root.raw == ".augure"));
        assert!(cli.app.is_empty(), "the CLI declares no desktop bundle");
        assert!(
            super::shared_readers("~/.agents/skills").contains(&"augure-cli"),
            "the CLI loads the shared skills hub"
        );

        let desktop = agent("augure-desktop").expect("the desktop app is a registry agent");
        assert_eq!(desktop.app, "Augure");
        assert!(desktop.bins.is_empty(), "the app is not a CLI surface");
        assert!(!desktop.roots.iter().any(|root| root.raw == ".augure"));
        assert!(
            desktop
                .roots
                .iter()
                .any(|root| root.raw == ".augure-desktop")
        );
    }

    #[test]
    fn alias_wins_over_a_same_named_registry_id() {
        // Agents View's `freebuff` is the CLI; the registry id is the desktop app.
        assert_eq!(usage_agent_id("freebuff"), Some("freebuff-cli"));
        assert_eq!(agent("freebuff").map(|def| def.id), Some("freebuff"));
    }

    #[test]
    fn only_declared_aliases_shadow_a_registry_id() {
        // Alias-first lookup can redirect a harness that shares a registry id.
        // Pin the collisions so a new alias cannot silently steal usage.
        let shadowing: Vec<&str> = builtin_alias_pairs()
            .iter()
            .filter(|(from, _)| agent(from).is_some())
            .map(|(from, _)| *from)
            .collect();
        assert_eq!(shadowing, vec!["freebuff"]);
    }

    #[test]
    fn provider_coverage_points_at_real_agents() {
        for (provider, ids) in USAGE_PROVIDER_ROWS {
            for id in *ids {
                assert!(
                    agent(id).is_some(),
                    "provider {provider} covers unknown id {id}"
                );
            }
        }
    }

    #[test]
    fn every_alias_points_at_a_real_agent() {
        for (from, to) in builtin_alias_pairs() {
            assert!(
                agent(to).is_some(),
                "alias {from} points at unknown id {to}"
            );
        }
    }

    #[test]
    fn every_declared_owner_and_reader_is_a_registry_id() {
        // An owner that names no registry row silently drops every server and
        // skill in its source, which is how `roo` never attributed to `roocode`.
        let lists = builtin_tables()
            .mcp()
            .iter()
            .map(|source| source.owners)
            .chain(super::MCP_DB_SOURCES.iter().map(|source| source.owners))
            .chain(builtin_tables().skills().iter().map(|source| source.owners))
            .chain(
                builtin_tables()
                    .plugins()
                    .iter()
                    .map(|source| source.owners),
            )
            .chain(builtin_tables().hooks().iter().map(|source| source.owners))
            // Every arm, not only the paths some source happens to declare.
            .chain(super::SHARED_READERS.iter().map(|(_, readers)| *readers));

        let mut unknown: Vec<&str> = lists
            .flatten()
            .copied()
            .filter(|id| agent(id).is_none())
            .collect();
        unknown.sort_unstable();
        unknown.dedup();
        assert!(unknown.is_empty(), "unknown agent ids: {unknown:?}");
    }

    /// Two agents claiming one entry would report the same installation twice.
    #[test]
    fn every_linux_app_entry_is_declared_once() {
        let mut seen: Vec<&str> = Vec::new();
        for agent in HARNESSES.iter().filter(|agent| !agent.linux_app.is_empty()) {
            assert!(
                !seen.contains(&agent.linux_app),
                "two agents claim the desktop entry {}",
                agent.linux_app
            );
            seen.push(agent.linux_app);
        }
    }

    #[test]
    fn every_desktop_root_belongs_to_a_registry_agent() {
        let mut with_desktop: Vec<&str> = HARNESSES
            .iter()
            .filter(|h| !h.desktop_roots.is_empty())
            .map(|h| h.id)
            .collect();
        with_desktop.sort_unstable();
        assert_eq!(
            with_desktop,
            [
                "amp",
                "antigravity",
                "antigravity-cli",
                "bionic",
                "chatgpt",
                "cherry",
                "claude",
                "codenomad",
                "commandcode",
                "copilot",
                "factory",
                "freebuff",
                "freemilk",
                "goose",
                "gptme",
                "jan",
                "kilo",
                "kimi",
                "lmstudio",
                "mimocode",
                "openchamber",
                "openclaw",
                "t3code",
                "unsloth",
                "vibe",
            ]
        );
        for id in with_desktop {
            assert!(
                agent(id).is_some() && !super::desktop_roots(id).is_empty(),
                "desktop_roots names unknown agent id {id:?}"
            );
        }
    }

    /// The Amp desktop app shares ~/.config/amp and ~/.local/share/amp with
    /// the CLI. The row declares the macOS app and Linux entry, plus the
    /// verified Linux app-only root.
    #[test]
    fn amp_desktop_app_is_declared_on_the_amp_row() {
        let rows: Vec<_> = HARNESSES.iter().filter(|def| def.id == "amp").collect();
        assert_eq!(rows.len(), 1, "one amp row, no separate desktop row");
        let def = rows[0];
        assert_eq!(def.name, "Amp");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert!(def.bins.contains(&"amp"));
        assert_eq!(def.app, "Amp");
        assert_eq!(def.linux_app, "Amp");
        assert!(!def.discontinued);
        assert!(
            !HARNESSES.iter().any(|def| def.id == "amp-desktop"),
            "the desktop app must not get a second agent row"
        );
        assert_eq!(HARNESSES.iter().filter(|def| def.app == "Amp").count(), 1);
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|def| def.linux_app == "Amp")
                .count(),
            1
        );

        for raw in [".local/share/amp", ".config/amp"] {
            let shared = def
                .roots
                .iter()
                .find(|root| root.raw == raw)
                .unwrap_or_else(|| panic!("the shared {raw} root stays on the row"));
            assert!(shared.applies_to(Os::Linux));
        }
        assert_eq!(def.roots.len(), 2, "two shared roots");

        let desktop = super::desktop_roots("amp");
        assert_eq!(desktop.len(), 1);
        let spec = &desktop[0];
        assert_eq!(spec.raw, ".config/amp-desktop");
        assert!(spec.applies_to(Os::Linux));
        assert!(!spec.applies_to(Os::Macos));
        assert!(!spec.applies_to(Os::Windows));
        assert!(
            !def.roots.iter().any(|root| root.raw == spec.raw),
            "the app-only root belongs only to the desktop surface"
        );

        assert_eq!(def.mcp_owned.len(), 1);
        let source = &def.mcp_owned[0];
        assert_eq!(source.path.raw, "~/.config/amp/settings.json");
        assert_eq!(source.key, "amp.mcpServers");
        assert_eq!(source.owners, ["amp"]);
    }

    /// The Factory desktop app shares ~/.factory with the Droid CLI. The row
    /// declares the macOS app and Linux entry, plus the verified app-only roots.
    #[test]
    fn factory_desktop_app_is_declared_on_the_factory_row() {
        let rows: Vec<_> = HARNESSES.iter().filter(|def| def.id == "factory").collect();
        assert_eq!(rows.len(), 1, "one factory row, no separate desktop row");
        let def = rows[0];
        assert_eq!(def.name, "Factory Droid");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert!(def.bins.contains(&"droid"));
        assert_eq!(def.app, "Factory");
        assert_eq!(def.linux_app, "Factory");
        assert!(!def.discontinued);
        assert!(
            !HARNESSES.iter().any(|def| def.id == "factory-desktop"),
            "the desktop app must not get a second agent row"
        );
        assert_eq!(
            HARNESSES.iter().filter(|def| def.app == "Factory").count(),
            1
        );
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|def| def.linux_app == "Factory")
                .count(),
            1
        );

        let shared = def
            .roots
            .iter()
            .find(|root| root.raw == ".factory")
            .expect("the shared ~/.factory root stays on the row");
        assert!(shared.applies_to(Os::Macos));
        assert!(shared.applies_to(Os::Linux));
        assert!(shared.applies_to(Os::Windows));
        assert_eq!(def.roots.len(), 1, "one shared config root");

        let desktop = super::desktop_roots("factory");
        assert_eq!(desktop.len(), 3);
        let expected = [
            (Os::Macos, "Library/Application Support/ai.factory.desktop"),
            (Os::Macos, "Library/Application Support/Factory"),
            (Os::Linux, ".config/Factory"),
        ];
        for (os, raw) in expected {
            let spec = desktop
                .iter()
                .find(|spec| spec.raw == raw)
                .unwrap_or_else(|| panic!("missing factory desktop root for {}", os.label()));
            assert!(spec.applies_to(os));
            assert!(
                !def.roots.iter().any(|root| root.raw == raw),
                "{raw} belongs only to the desktop surface"
            );
        }
        assert!(
            !desktop.iter().any(|root| root.applies_to(Os::Windows)),
            "no Windows app-only root is verified"
        );

        assert_eq!(def.mcp_owned.len(), 1);
        let source = &def.mcp_owned[0];
        assert_eq!(source.path.raw, "~/.factory/mcp.json");
        assert_eq!(source.key, "mcpServers");
        assert_eq!(source.owners, ["factory"]);
    }

    /// OpenClaw desktop companions share ~/.openclaw with the CLI. The row
    /// declares the macOS app and Linux entry, plus the app-only data roots.
    #[test]
    fn openclaw_desktop_apps_are_declared_on_the_openclaw_row() {
        let rows: Vec<_> = HARNESSES
            .iter()
            .filter(|def| def.id == "openclaw")
            .collect();
        assert_eq!(rows.len(), 1, "one openclaw row, no separate desktop row");
        let def = rows[0];
        assert_eq!(def.name, "OpenClaw");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert!(def.bins.contains(&"openclaw"));
        assert_eq!(def.app, "OpenClaw");
        assert_eq!(def.linux_app, "OpenClaw");
        assert!(!def.discontinued);
        assert!(
            !HARNESSES.iter().any(|def| def.id == "openclaw-desktop"),
            "the desktop apps must not get a second agent row"
        );
        assert_eq!(
            HARNESSES.iter().filter(|def| def.app == "OpenClaw").count(),
            1
        );
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|def| def.linux_app == "OpenClaw")
                .count(),
            1
        );

        let shared = def
            .roots
            .iter()
            .find(|root| root.raw == ".openclaw")
            .expect("the shared ~/.openclaw root stays on the row");
        assert!(shared.applies_to(Os::Macos));
        assert!(shared.applies_to(Os::Linux));
        assert!(shared.applies_to(Os::Windows));
        assert_eq!(def.roots.len(), 1, "one shared config root");

        let desktop = super::desktop_roots("openclaw");
        assert_eq!(desktop.len(), 4);
        let expected = [
            (Os::Macos, "Library/Application Support/OpenClaw"),
            (Os::Linux, ".config/ai.openclaw.linux"),
            (Os::Linux, ".local/share/ai.openclaw.linux"),
            (Os::Windows, "AppData/Roaming/OpenClawTray"),
        ];
        for (os, raw) in expected {
            let spec = desktop
                .iter()
                .find(|spec| spec.raw == raw)
                .unwrap_or_else(|| panic!("missing openclaw desktop root for {}", os.label()));
            assert!(spec.applies_to(os));
            assert!(
                !def.roots.iter().any(|root| root.raw == raw),
                "{raw} belongs only to the desktop surface"
            );
        }

        assert_eq!(def.mcp_owned.len(), 1);
        let source = &def.mcp_owned[0];
        assert_eq!(source.path.raw, "~/.openclaw/openclaw.json");
        assert_eq!(source.key, "mcp.servers");
        assert_eq!(source.owners, ["openclaw"]);
    }

    /// Windsurf was renamed Devin Desktop. The row keeps its stable id and
    /// shared config, declares both new and legacy IDE data roots, and keeps
    /// the `devin` terminal CLI as a separate CLI-only row.
    #[test]
    fn windsurf_row_is_devin_desktop_and_declares_new_and_legacy_roots() {
        let rows: Vec<_> = HARNESSES
            .iter()
            .filter(|def| def.id == "windsurf")
            .collect();
        assert_eq!(
            rows.len(),
            1,
            "one windsurf row, no separate devin-desktop row"
        );
        let def = rows[0];
        assert_eq!(def.name, "Devin Desktop");
        assert_eq!(def.kind, crate::model::AgentKind::IdeExtension);
        assert_eq!(def.app, "Devin");
        assert_eq!(def.linux_app, "Devin");
        assert!(!def.discontinued);
        assert!(!HARNESSES.iter().any(|def| def.id == "devin-desktop"));

        for (raw, os) in [
            (".codeium/windsurf", Os::Macos),
            (".codeium/windsurf", Os::Linux),
            (".codeium/windsurf", Os::Windows),
            (".config/devin", Os::Macos),
            (".config/devin", Os::Linux),
            ("Library/Application Support/Windsurf", Os::Macos),
            ("Library/Application Support/Devin", Os::Macos),
            (".config/Windsurf", Os::Linux),
            (".config/Devin", Os::Linux),
            ("AppData/Roaming/Windsurf", Os::Windows),
            ("AppData/Roaming/devin", Os::Windows),
        ] {
            assert!(
                def.roots
                    .iter()
                    .any(|spec| spec.raw == raw && spec.applies_to(os)),
                "windsurf declares {raw} on {}",
                os.label()
            );
        }

        let legacy_mcp = builtin_tables()
            .mcp()
            .iter()
            .find(|source| source.path.raw == "~/.codeium/windsurf/mcp_config.json")
            .expect("the legacy Codeium MCP file is declared");
        assert_eq!(legacy_mcp.owners, ["windsurf"]);
        assert_eq!(legacy_mcp.label, "Devin Desktop (legacy layout)");

        let shared_mcp = builtin_tables()
            .mcp()
            .iter()
            .find(|source| source.path.raw == "~/.config/devin/mcp_config.json")
            .expect("the shared Devin MCP file is declared");
        assert_eq!(shared_mcp.owners, ["devin", "windsurf"]);
        assert_eq!(shared_mcp.label, "Devin · Devin Desktop");

        let devin = agent("devin").expect("devin is a registry agent");
        assert_eq!(devin.name, "Devin for Terminal");
        assert_eq!(devin.kind, crate::model::AgentKind::Cli);
        assert!(devin.bins.contains(&"devin"));
        assert!(devin.app.is_empty(), "the devin CLI has no desktop bundle");
        assert!(
            devin.linux_app.is_empty(),
            "the devin CLI has no desktop entry"
        );
    }

    /// The GitHub Copilot app shares Copilot CLI's `~/.copilot` configuration,
    /// so it is one `copilot` row with an app data root, not a second agent.
    #[test]
    fn copilot_app_shares_the_copilot_row_and_declares_its_data_root() {
        let rows: Vec<_> = HARNESSES.iter().filter(|def| def.id == "copilot").collect();
        assert_eq!(rows.len(), 1, "one copilot row, no separate app row");
        let def = rows[0];
        assert_eq!(def.name, "GitHub Copilot");
        assert_eq!(def.app, "GitHub Copilot");
        assert_eq!(def.linux_app, "GitHub Copilot");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert!(def.roots.iter().any(|root| root.raw == ".copilot"));
        assert!(
            !HARNESSES.iter().any(|def| def.id == "copilot-app"),
            "the app must not get a second agent row"
        );

        let expected = [
            (
                Os::Macos,
                "Library/Application Support/com.github.githubapp",
            ),
            (Os::Linux, ".local/share/com.github.githubapp"),
            (Os::Windows, "AppData/Roaming/com.github.githubapp"),
        ];
        let desktop = super::desktop_roots("copilot");
        assert_eq!(desktop.len(), 3);
        for (os, raw) in expected {
            let spec = desktop
                .iter()
                .find(|spec| spec.raw == raw)
                .unwrap_or_else(|| panic!("missing copilot desktop root for {}", os.label()));
            assert!(spec.applies_to(os));
            for other in [Os::Macos, Os::Linux, Os::Windows] {
                if other != os {
                    assert!(!spec.applies_to(other));
                }
            }
            assert_eq!(
                crate::platform::resolve_on(spec, os),
                Some(paths::root(raw))
            );
        }

        let builtins: Vec<_> = BUILTIN_SKILL_SOURCES
            .iter()
            .filter(|source| source.owners == ["copilot"])
            .collect();
        assert_eq!(builtins.len(), 3);
        for (os, root) in expected {
            let matching: Vec<_> = builtins
                .iter()
                .filter(|source| source.path.applies_to(os))
                .collect();
            assert_eq!(matching.len(), 1, "one app-skills source on {}", os.label());
            let source = matching[0];
            assert_eq!(source.label, "GitHub Copilot app");
            assert!(source.path.raw.ends_with("/app-skills"));
            assert!(
                paths::root(source.path.raw).starts_with(paths::root(root)),
                "{} is not under the copilot desktop root",
                source.path.raw
            );
            for other in [Os::Macos, Os::Linux, Os::Windows] {
                if other != os {
                    assert!(!source.path.applies_to(other));
                }
            }
        }

        let mcp: Vec<_> = builtin_tables()
            .mcp()
            .iter()
            .filter(|source| source.path.raw == "~/.copilot/mcp-config.json")
            .collect();
        assert_eq!(mcp.len(), 1, "the shared Copilot MCP source stays single");
        assert_eq!(mcp[0].owners, ["copilot"]);
        assert!(super::shared_readers("~/.agents/skills").contains(&"copilot"));
    }

    /// The Goose desktop app shares `~/.config/goose` with the CLI, so it is
    /// the desktop surface of the single `goose` row, not a second agent.
    #[test]
    fn goose_desktop_app_is_declared_on_the_goose_row() {
        let rows: Vec<_> = HARNESSES.iter().filter(|def| def.id == "goose").collect();
        assert_eq!(rows.len(), 1, "one goose row, no separate desktop row");
        let def = rows[0];
        assert_eq!(def.name, "Goose");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert_eq!(def.app, "Goose");
        assert_eq!(def.linux_app, "Goose");
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|other| other.app == def.app)
                .count(),
            1,
            "only goose claims the Goose bundle"
        );
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|other| other.linux_app == def.linux_app)
                .count(),
            1,
            "only goose claims the Goose desktop entry"
        );
        assert!(def.bins.contains(&"goose"));
        let shared = def
            .roots
            .iter()
            .find(|root| root.raw == ".config/goose")
            .expect("the shared ~/.config/goose root stays on the row");
        assert!(shared.applies_to(Os::Macos));
        assert!(shared.applies_to(Os::Linux));
        assert!(!shared.applies_to(Os::Windows));
        assert!(
            def.roots
                .iter()
                .any(|root| root.raw == "AppData/Roaming/Block/goose"
                    && root.applies_to(Os::Windows)),
            "the Windows config root stays declared"
        );

        let desktop = super::desktop_roots("goose");
        assert_eq!(desktop.len(), 2);
        for raw in [".local/share/goose", ".local/state/goose"] {
            let spec = desktop
                .iter()
                .find(|spec| spec.raw == raw)
                .unwrap_or_else(|| panic!("missing goose desktop root {raw}"));
            assert!(spec.applies_to(Os::Macos));
            assert!(spec.applies_to(Os::Linux));
            assert!(!spec.applies_to(Os::Windows));
            assert!(
                !def.roots.iter().any(|root| root.raw == raw),
                "{raw} belongs only to the desktop surface"
            );
        }
        assert!(
            !desktop.iter().any(|spec| spec.raw == ".config/goose"),
            "the shared config root stays on the agent, not in `desktop_roots`"
        );
        assert!(
            !HARNESSES.iter().any(|def| def.id == "goose-desktop"),
            "the app must not get a second agent row"
        );
    }

    /// The gptme desktop app shares the CLI config but adds its own Tauri
    /// app-config directory, so the row declares both install signals and the
    /// app-only data root without duplicating ~/.config/gptme.
    #[test]
    fn gptme_desktop_app_is_declared_on_the_gptme_row() {
        let rows: Vec<_> = HARNESSES.iter().filter(|def| def.id == "gptme").collect();
        assert_eq!(rows.len(), 1, "one gptme row, no separate app row");
        let def = rows[0];
        assert_eq!(def.name, "gptme");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert_eq!(def.app, "gptme");
        assert_eq!(def.linux_app, "gptme");
        assert!(def.bins.contains(&"gptme"));
        assert!(
            !HARNESSES.iter().any(|def| def.id == "gptme-desktop"),
            "the app must not get a second agent row"
        );
        assert_eq!(HARNESSES.iter().filter(|def| def.app == "gptme").count(), 1);
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|def| def.linux_app == "gptme")
                .count(),
            1
        );

        let cli = def
            .roots
            .iter()
            .find(|root| root.raw == ".config/gptme")
            .expect("the shared gptme config root");
        assert!(cli.applies_to(Os::Macos));
        assert!(cli.applies_to(Os::Linux));
        assert!(!cli.applies_to(Os::Windows));

        let desktop = super::desktop_roots("gptme");
        assert_eq!(desktop.len(), 2);
        assert!(
            !desktop.iter().any(|root| root.raw == ".config/gptme"),
            "the shared config root stays on the agent, not in `desktop_roots`"
        );
        assert!(
            !desktop.iter().any(|root| root.applies_to(Os::Windows)),
            "a crash-log-only directory is not a Windows install signal"
        );
        let expected = [
            (Os::Macos, "Library/Application Support/org.gptme.tauri"),
            (Os::Linux, ".config/org.gptme.tauri"),
        ];
        for (os, raw) in expected {
            let spec = desktop
                .iter()
                .find(|spec| spec.raw == raw)
                .unwrap_or_else(|| panic!("missing gptme desktop root for {}", os.label()));
            assert!(spec.applies_to(os));
            for other in [Os::Macos, Os::Linux, Os::Windows] {
                if other != os {
                    assert!(!spec.applies_to(other));
                }
            }
            assert_eq!(
                crate::platform::resolve_on(spec, os),
                Some(paths::root(raw))
            );
        }
    }

    /// The Mistral Vibe Desktop app is the desktop surface of the shared
    /// `vibe` row: the macOS `Vibe.app` bundle and Linux `Name=Vibe` entry
    /// install it, and its app-only Electron settings folders are desktop
    /// roots without duplicating `~/.vibe`.
    #[test]
    fn vibe_desktop_app_is_declared_on_the_vibe_row() {
        let rows: Vec<&super::Harness> = HARNESSES.iter().filter(|def| def.id == "vibe").collect();
        assert_eq!(rows.len(), 1, "one vibe row, no separate desktop row");
        let def = rows[0];
        assert_eq!(def.name, "Mistral Vibe");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert!(def.bins.contains(&"vibe"));
        assert!(!def.discontinued);
        assert!(
            !HARNESSES.iter().any(|def| def.id == "vibe-desktop"),
            "the app must not get a second agent row"
        );
        assert_eq!(def.app, "Vibe");
        assert_eq!(def.linux_app, "Vibe");
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|other| other.app == def.app)
                .count(),
            1,
            "only vibe claims the Vibe bundle"
        );
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|other| other.linux_app == def.linux_app)
                .count(),
            1,
            "only vibe claims the Vibe desktop entry"
        );

        let shared = def
            .roots
            .iter()
            .find(|root| root.raw == ".vibe")
            .expect("the shared ~/.vibe root stays on the row");
        assert!(shared.applies_to(Os::Macos));
        assert!(shared.applies_to(Os::Linux));
        assert!(shared.applies_to(Os::Windows));
        assert_eq!(def.roots.len(), 1, "one shared config root");

        let desktop = super::desktop_roots("vibe");
        assert_eq!(desktop.len(), 2);
        let expected = [
            (Os::Macos, "Library/Application Support/le-chat-desktop"),
            (Os::Linux, ".config/le-chat-desktop"),
        ];
        for (os, raw) in expected {
            let spec = desktop
                .iter()
                .find(|spec| spec.raw == raw)
                .unwrap_or_else(|| panic!("missing vibe desktop root for {}", os.label()));
            assert!(spec.applies_to(os));
            for other in [Os::Macos, Os::Linux, Os::Windows] {
                if other != os {
                    assert!(!spec.applies_to(other));
                }
            }
            assert_eq!(
                crate::platform::resolve_on(spec, os),
                Some(paths::root(raw))
            );
            assert!(
                !def.roots.iter().any(|root| root.raw == raw),
                "{raw} belongs only to the desktop surface"
            );
        }

        assert_eq!(def.mcp_owned.len(), 1);
        let source = &def.mcp_owned[0];
        assert_eq!(source.path.raw, "~/.vibe/config.toml");
        assert_eq!(source.key, "mcp_servers");
        assert_eq!(source.owners, ["vibe"]);
    }

    /// A global MCP gate names a real agent and config layers under one of its
    /// declared roots; otherwise the gate could silence another agent or miss.
    #[test]
    fn every_mcp_gate_names_a_registry_agent_and_its_config_layers() {
        assert!(!super::MCP_GATES.is_empty());
        for gate in super::MCP_GATES {
            let def = agent(gate.agent)
                .unwrap_or_else(|| panic!("gate names unknown agent {:?}", gate.agent));
            for layer in gate.layers {
                let root = paths::root(layer.raw);
                assert!(
                    def.roots
                        .iter()
                        .any(|declared| root.starts_with(paths::root(declared.raw))),
                    "{} is not under a root of {}",
                    layer.raw,
                    gate.agent
                );
            }
            assert!(!gate.default_enabled, "gptme's MCP gate defaults off");
        }
    }

    /// `BRAND_FOR_AGENT` in the UI is keyed by agent id, so a typo there leaves an
    /// agent with a generated mark and no error anywhere. Its values name a glyph
    /// in `agent-marks.ts`, and a typo there is just as silent. Both are read out
    /// of the source and held to the registry, which is the only id list.
    #[test]
    fn every_brand_mark_belongs_to_a_registry_agent_and_a_real_mark() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let map = std::fs::read_to_string(repo.join("ui/src/agent-mark.tsx"))
            .expect("read ui/src/agent-mark.tsx");
        let marks = std::fs::read_to_string(repo.join("ui/src/agent-marks.ts"))
            .expect("read ui/src/agent-marks.ts");

        let pairs = brand_mark_pairs(&map);
        assert!(!pairs.is_empty(), "BRAND_FOR_AGENT parsed as empty");
        // Completeness: every registry agent wears a real mark now, so a
        // missing entry is a gap to fill, not a fallback to accept silently.
        for def in HARNESSES {
            assert!(
                pairs.iter().any(|(id, _)| id == def.id),
                "agent {:?} has no brand mark in BRAND_FOR_AGENT",
                def.id
            );
        }
        for (id, mark) in pairs {
            assert!(
                agent(&id).is_some(),
                "brand mark for unknown agent id {id:?}"
            );
            let declared = marks.contains(&format!("\n  {mark}:"))
                || marks.contains(&format!("\n  \"{mark}\":"));
            assert!(
                declared,
                "agent {id:?} points at mark {mark:?}, which agent-marks.ts does not declare"
            );
        }
    }

    /// Goose's Windows plugin config sits under `config/`, inside the
    /// declared Windows root, and matches the provider and MCP sources.
    #[test]
    fn goose_windows_plugin_source_is_under_the_config_directory() {
        let sources: Vec<_> = builtin_tables()
            .plugins()
            .iter()
            .filter(|source| source.owners == ["goose"] && source.path.applies_to(Os::Windows))
            .collect();
        assert_eq!(sources.len(), 1, "one Goose plugin source on Windows");
        assert_eq!(
            sources[0].path.raw,
            "AppData/Roaming/Block/goose/config/config.yaml"
        );
        assert!(
            declared_roots_of(&super::tables(), "goose", Os::Windows)
                .iter()
                .any(|root| paths::root(sources[0].path.raw).starts_with(paths::root(root))),
            "the plugin path is under a declared goose root"
        );
        let provider = builtin_tables()
            .providers()
            .iter()
            .find(|source| source.path.applies_to(Os::Windows) && source.agent == "goose")
            .expect("the Goose Windows provider source");
        assert_eq!(provider.path.raw, sources[0].path.raw);
    }

    /// The shared Copilot plugin store stays owned by `copilot`; `vscode` owns
    /// only its own plugin manifest and is not a shared reader of Copilot files.
    #[test]
    fn vscode_copilot_sources_keep_their_owner() {
        for os in [Os::Macos, Os::Linux, Os::Windows] {
            assert!(
                declared_roots_of(&super::tables(), "vscode", os).contains(&".vscode"),
                "vscode declares ~/.vscode on {}",
                os.label()
            );
        }
        let copilot = builtin_tables()
            .plugins()
            .iter()
            .find(|source| source.path.raw == "~/.copilot/installed-plugins")
            .expect("the shared Copilot plugin source");
        assert_eq!(copilot.format, super::PluginFormat::NestedDirectory);
        assert_eq!(copilot.owners, ["copilot"]);
        assert_eq!(copilot.label, "GitHub Copilot");

        let vscode = builtin_tables()
            .plugins()
            .iter()
            .find(|source| source.path.raw == "~/.vscode/agent-plugins/installed.json")
            .expect("the VS Code installed plugin source");
        assert_eq!(vscode.format, super::PluginFormat::VsCodeInstalled);
        assert_eq!(vscode.owners, ["vscode"]);
        assert_eq!(vscode.label, "VS Code");

        for path in [
            "~/.copilot/mcp-config.json",
            "~/.copilot/skills",
            "~/.copilot/hooks",
            "~/.copilot/settings.json",
            "~/.copilot/installed-plugins",
            "~/.agents/skills",
        ] {
            assert!(
                !super::shared_readers(path).contains(&"vscode"),
                "vscode must not be a shared reader of {path}"
            );
        }
        assert!(super::shared_readers("~/.agents/skills").contains(&"copilot"));
    }

    /// The entries of the UI's `BRAND_FOR_AGENT` map, as (agent id, mark) pairs.
    fn brand_mark_pairs(source: &str) -> Vec<(String, String)> {
        let head = source
            .find("const BRAND_FOR_AGENT")
            .expect("BRAND_FOR_AGENT map");
        let body_start = source[head..].find('{').expect("map opening brace") + head;
        let body_end = source[body_start..]
            .find("\n};")
            .expect("map closing brace")
            + body_start;

        source[body_start + 1..body_end]
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                if line.is_empty() || line.starts_with("//") {
                    return None;
                }
                let (key, value) = line.split_once(':')?;
                let key = key.trim().trim_matches('"').to_string();
                let value = value
                    .trim()
                    .trim_end_matches(',')
                    .trim_matches('"')
                    .to_string();
                Some((key, value))
            })
            .collect()
    }

    #[test]
    fn every_discontinued_id_is_a_registry_agent() {
        let mut ids: Vec<&str> = HARNESSES
            .iter()
            .filter(|h| h.discontinued)
            .map(|h| h.id)
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, ["codebuff", "continue", "roocode"]);
        for id in ids {
            assert!(
                agent(id).is_some() && discontinued(id),
                "discontinued names unknown agent id {id:?}"
            );
        }
    }

    #[test]
    fn every_shared_reader_path_is_a_declared_source() {
        let declared: Vec<&str> = builtin_tables()
            .mcp()
            .iter()
            .map(|source| source.path.raw)
            .chain(super::MCP_DB_SOURCES.iter().map(|source| source.path.raw))
            .chain(
                builtin_tables()
                    .skills()
                    .iter()
                    .map(|source| source.path.raw),
            )
            .collect();

        for (path, _) in super::SHARED_READERS {
            assert!(
                declared.contains(path),
                "shared_readers names {path:?}, which no MCP or skill source declares"
            );
        }
    }

    #[test]
    fn every_opaque_mcp_source_names_a_registry_agent() {
        for source in super::OPAQUE_MCP_SOURCES {
            assert!(
                agent(source.agent).is_some(),
                "opaque MCP source names unknown agent {:?}",
                source.agent
            );
        }
    }

    #[test]
    fn every_vendor_cli_names_a_registry_agent() {
        // The key typo is the silent one: no row means the verb is edited
        // natively instead of delegated. A wrong binary name fails loudly the
        // first time it runs, so it is deliberately not asserted here — holding
        // it to `bins` would tie delegation to PATH detection.
        let mut ids: Vec<&str> = HARNESSES
            .iter()
            .filter(|h| h.vendor_mcp_cli.is_some())
            .map(|h| h.id)
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, ["antigravity-cli", "claude", "codex"]);
        for id in ids {
            assert!(
                agent(id).is_some() && vendor_mcp_cli(id).is_some(),
                "vendor_mcp_cli names unknown agent id {id:?}"
            );
        }
    }

    #[test]
    fn every_harness_has_a_unique_id_and_declared_alias_targets() {
        let mut ids: Vec<&str> = HARNESSES.iter().map(|h| h.id).collect();
        assert!(ids.iter().all(|id| !id.is_empty()), "empty harness id");
        let unique = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), unique, "duplicate harness id");

        let pairs = builtin_alias_pairs();
        assert_eq!(pairs.len(), 7, "seven built-in usage aliases");
        let mut froms: Vec<&str> = pairs.iter().map(|(from, _)| *from).collect();
        let distinct = froms.len();
        froms.sort_unstable();
        froms.dedup();
        assert_eq!(
            froms.len(),
            distinct,
            "duplicate alias source shadows another"
        );
        for (from, to) in pairs {
            assert!(
                HARNESSES.iter().any(|h| h.id == to),
                "alias {from} points at unknown harness {to}"
            );
        }
    }

    #[test]
    fn agent_in_resolves_overlay_agents_from_a_scratch_table() {
        let dir = std::env::temp_dir().join(format!(
            "atb-overlay-agent-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        std::fs::write(
            dir.join("registry.toml"),
            "[[agents]]\nid = \"new-overlay\"\nname = \"New Overlay\"\n",
        )
        .expect("overlay");
        let tables = super::tables_in(&dir);
        let found = agent_in("new-overlay", &tables).expect("overlay agent resolves");
        assert_eq!(found.id, "new-overlay");
        assert_eq!(found.name, "New Overlay");
        assert!(!found.discontinued);
        assert!(found.desktop_roots.is_empty());
        assert_eq!(found.vendor_mcp_cli, None);
        assert!(found.usage_aliases.is_empty());
        assert!(agent_in("claude", &tables).is_some(), "built-ins stay");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// LM Studio and Bionic share one home but keep separate built-in
    /// skill bundles, settings and primary MCP files; the root mcp.json is shared.
    #[test]
    fn lmstudio_and_bionic_rows_declare_shared_home_and_separate_sources() {
        let rows: Vec<&super::Harness> = HARNESSES
            .iter()
            .filter(|h| h.id == "lmstudio" || h.id == "bionic")
            .collect();
        assert_eq!(rows.len(), 2);
        let lmstudio = rows.iter().find(|h| h.id == "lmstudio").unwrap();
        let bionic = rows.iter().find(|h| h.id == "bionic").unwrap();

        assert_eq!(lmstudio.name, "LM Studio");
        assert_eq!(lmstudio.kind, crate::model::AgentKind::Desktop);
        assert!(lmstudio.bins.is_empty());
        assert_eq!(lmstudio.roots.len(), 1);
        assert_eq!(lmstudio.roots[0].raw, ".lmstudio");
        assert!(lmstudio.roots[0].applies_to(Os::Macos));
        assert!(lmstudio.roots[0].applies_to(Os::Linux));
        assert!(lmstudio.roots[0].applies_to(Os::Windows));
        assert_eq!(lmstudio.app, "LM Studio");
        assert_eq!(lmstudio.linux_app, "LM-Studio");
        assert!(!lmstudio.discontinued);
        assert_eq!(lmstudio.desktop_roots.len(), 2);
        assert_eq!(lmstudio.desktop_roots[0].raw, ".lmstudio");
        assert!(lmstudio.desktop_roots[0].applies_to(Os::Macos));
        assert!(lmstudio.desktop_roots[0].applies_to(Os::Linux));
        assert!(lmstudio.desktop_roots[0].applies_to(Os::Windows));
        assert_eq!(
            lmstudio.desktop_roots[1].raw,
            "Library/Application Support/LM Studio"
        );
        assert_eq!(lmstudio.desktop_roots[1].os, &[Os::Macos]);
        assert!(lmstudio.vendor_mcp_cli.is_none());
        assert!(lmstudio.usage_aliases.is_empty());
        assert!(lmstudio.mcp_owned.is_empty());
        assert_eq!(lmstudio.skill_owned.len(), 1);
        let skills = &lmstudio.skill_owned[0];
        assert_eq!(skills.path.raw, "~/.lmstudio/skills");
        assert_eq!(skills.owners, ["lmstudio"]);
        assert!(lmstudio.provider_owned.is_empty());
        assert!(lmstudio.plugin_owned.is_empty());
        assert!(lmstudio.hook_owned.is_empty());

        assert_eq!(bionic.name, "Bionic");
        assert_eq!(bionic.kind, crate::model::AgentKind::Desktop);
        assert!(bionic.bins.is_empty());
        assert_eq!(bionic.roots.len(), 1);
        assert_eq!(bionic.roots[0].raw, ".lmstudio/apps/bionic");
        assert!(bionic.roots[0].applies_to(Os::Macos));
        assert!(bionic.roots[0].applies_to(Os::Linux));
        assert!(bionic.roots[0].applies_to(Os::Windows));
        assert_eq!(bionic.app, "Bionic");
        assert_eq!(bionic.linux_app, "Bionic");
        assert!(!bionic.discontinued);
        assert_eq!(bionic.desktop_roots.len(), 2);
        assert_eq!(bionic.desktop_roots[0].raw, ".lmstudio/apps/bionic");
        assert!(bionic.desktop_roots[0].applies_to(Os::Macos));
        assert!(bionic.desktop_roots[0].applies_to(Os::Linux));
        assert!(bionic.desktop_roots[0].applies_to(Os::Windows));
        assert_eq!(
            bionic.desktop_roots[1].raw,
            "Library/Application Support/Bionic"
        );
        assert_eq!(bionic.desktop_roots[1].os, &[Os::Macos]);
        assert!(bionic.vendor_mcp_cli.is_none());
        assert!(bionic.usage_aliases.is_empty());
        assert_eq!(bionic.mcp_owned.len(), 1);
        let ng = &bionic.mcp_owned[0];
        assert_eq!(ng.path.raw, "~/.lmstudio/apps/bionic/.internal/ng-mcp.json");
        assert_eq!(ng.format, super::McpFormat::BionicJson);
        assert_eq!(ng.key, "servers");
        assert_eq!(ng.owners, ["bionic"]);
        assert!(!ng.format.writable_under(ng.key));
        assert!(bionic.skill_owned.is_empty());
        assert_eq!(bionic.provider_owned.len(), 1);
        let provider = &bionic.provider_owned[0];
        assert_eq!(
            provider.path.raw,
            "~/.lmstudio/apps/bionic/external-api-models.json"
        );
        assert_eq!(provider.format, crate::registry::ProviderFormat::BionicJson);
        assert_eq!(provider.agent, "bionic");
        assert!(provider.auth_path.is_none());
        assert!(bionic.plugin_owned.is_empty());
        assert!(bionic.hook_owned.is_empty());

        let shared = builtin_tables()
            .mcp()
            .iter()
            .find(|source| source.path.raw == "~/.lmstudio/mcp.json")
            .expect("the shared LM Studio mcp.json");
        assert_eq!(shared.format, super::McpFormat::Json);
        assert_eq!(shared.key, "mcpServers");
        assert_eq!(shared.owners, ["lmstudio", "bionic"]);
        assert!(super::shared_readers("~/.lmstudio/skills").contains(&"bionic"));
        for hub in [
            "~/.claude/skills",
            "~/.agents/skills",
            "~/.codex/skills",
            "~/.cursor/skills",
            "~/.copilot/skills",
            "~/.gemini/skills",
            "~/.gemini/config/skills",
            "~/.codeium/windsurf/skills",
            "~/.config/opencode/skills",
            "~/.cline/skills",
            "~/.roo/skills",
            "~/.kiro/skills",
            "~/.config/agents/skills",
            "~/.config/amp/skills",
            "~/.pi/agent/skills",
        ] {
            assert!(
                super::shared_readers(hub).contains(&"bionic"),
                "bionic can opt into {hub}"
            );
        }

        for path in [
            "~/.lmstudio/.internal/skills",
            "~/.lmstudio/apps/bionic/.internal/skills",
        ] {
            assert!(
                BUILTIN_SKILL_SOURCES
                    .iter()
                    .any(|source| source.path.raw == path),
                "built-in skill source {path}"
            );
        }
        for owner in ["lmstudio", "bionic"] {
            assert!(
                !builtin_tables()
                    .plugins()
                    .iter()
                    .any(|source| source.owners.contains(&owner))
            );
            assert!(
                !builtin_tables()
                    .hooks()
                    .iter()
                    .any(|source| source.owners.contains(&owner))
            );
        }
    }

    #[test]
    fn unknown_harnesses_stay_unmapped() {
        // Visual Studio is not VS Code, and DeepSeek TUI is not the harness;
        // neither may be guessed onto a neighbour.
        assert_eq!(usage_agent_id("visualstudio-copilot"), None);
        assert_eq!(usage_agent_id("deepseek-tui"), None);
    }

    /// Interpreter (Interpreter Workstation) is the desktop surface of the
    /// `openinterpreter` row; the app shares ~/.openinterpreter with the CLI.
    #[test]
    fn interpreter_desktop_app_is_declared_on_the_openinterpreter_row() {
        let rows: Vec<_> = HARNESSES
            .iter()
            .filter(|def| def.id == "openinterpreter")
            .collect();
        assert_eq!(
            rows.len(),
            1,
            "one openinterpreter row, no separate app row"
        );
        let def = rows[0];
        assert_eq!(def.name, "Open Interpreter");
        assert_eq!(def.kind, crate::model::AgentKind::Cli);
        assert_eq!(def.app, "Interpreter");
        assert_eq!(def.linux_app, "Interpreter");
        assert!(
            !HARNESSES
                .iter()
                .any(|def| def.id == "openinterpreter-desktop")
        );
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|def| def.app == "Interpreter")
                .count(),
            1
        );
        assert_eq!(
            HARNESSES
                .iter()
                .filter(|def| def.linux_app == "Interpreter")
                .count(),
            1
        );

        assert_eq!(def.roots.len(), 1, "one shared config root");
        let shared = &def.roots[0];
        assert_eq!(shared.raw, ".openinterpreter");
        for os in [Os::Macos, Os::Linux, Os::Windows] {
            assert!(shared.applies_to(os));
        }
        assert!(super::desktop_roots("openinterpreter").is_empty());

        assert_eq!(def.mcp_owned.len(), 1);
        let source = &def.mcp_owned[0];
        assert_eq!(source.path.raw, "~/.openinterpreter/config.toml");
        assert_eq!(source.key, "mcp_servers");
        assert_eq!(source.owners, ["openinterpreter"]);
    }

    /// Cursor was renamed Grok Build on 30 November 2026. The row keeps its
    /// stable id, displays as Grok Build Desktop and owns the desktop app and
    /// the shared ~/.cursor configuration; the grok row stays the TUI.
    #[test]
    fn cursor_row_declares_the_grok_build_desktop_app() {
        let rows: Vec<_> = HARNESSES.iter().filter(|def| def.id == "cursor").collect();
        assert_eq!(rows.len(), 1, "one cursor row");
        let def = rows[0];
        assert_eq!(def.name, "Grok Build Desktop");
        assert_eq!(def.app, "Grok Build");
        assert_eq!(def.linux_app, "Grok Build");
        assert_eq!(def.usage_aliases, [("cursor-ide", "cursor")]);
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".cursor");
        assert!(super::desktop_roots("cursor").is_empty());

        let grok: Vec<_> = HARNESSES.iter().filter(|def| def.id == "grok").collect();
        assert_eq!(grok.len(), 1, "one grok row");
        assert!(grok[0].app.is_empty());
        assert!(grok[0].linux_app.is_empty());
        assert!(
            !grok[0]
                .mcp_owned
                .iter()
                .any(|source| source.path.raw.contains(".cursor")),
            "the grok row declares no MCP source on ~/.cursor"
        );
    }

    /// The DeepSeek Harness desktop app is the desktop surface of the
    /// `deepseek-harness` row and shares ~/.dsh with the dsh CLI.
    #[test]
    fn deepseek_harness_desktop_app_is_declared_on_its_row() {
        let rows: Vec<_> = HARNESSES
            .iter()
            .filter(|def| def.id == "deepseek-harness")
            .collect();
        assert_eq!(rows.len(), 1, "one deepseek-harness row");
        let def = rows[0];
        assert_eq!(def.name, "DeepSeek Harness");
        assert_eq!(def.app, "DeepSeek Harness");
        assert_eq!(def.linux_app, "DeepSeek Harness");
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".dsh");
        assert!(super::desktop_roots("deepseek-harness").is_empty());
        assert!(def.mcp_owned.is_empty());
        assert!(def.skill_owned.is_empty());
        assert_eq!(def.provider_owned.len(), 1);
        assert_eq!(def.provider_owned[0].path.raw, "~/.dsh/settings.yaml");
    }

    /// Jcode Desktop is the desktop surface of the `jcode` row and reads the
    /// shared ~/.jcode configuration; no app-only root is documented.
    #[test]
    fn jcode_desktop_app_is_declared_on_the_jcode_row() {
        let rows: Vec<_> = HARNESSES.iter().filter(|def| def.id == "jcode").collect();
        assert_eq!(rows.len(), 1, "one jcode row");
        let def = rows[0];
        assert_eq!(def.name, "Jcode");
        assert_eq!(def.app, "Jcode");
        assert_eq!(def.linux_app, "Jcode");
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".jcode");
        assert!(super::desktop_roots("jcode").is_empty());

        assert_eq!(def.mcp_owned.len(), 1);
        let source = &def.mcp_owned[0];
        assert_eq!(source.path.raw, "~/.jcode/mcp.json");
        assert_eq!(source.key, "mcpServers");
        assert_eq!(source.owners, ["jcode"]);
    }

    /// Tencent renamed CodeBuddy to WorkBuddy Code on 16 December 2026. The
    /// row keeps id `codebuddy`, declares the international IDE app and keeps
    /// the three shared ~/.codebuddy MCP sources.
    #[test]
    fn workbuddy_code_row_declares_the_ide_app() {
        let rows: Vec<_> = HARNESSES
            .iter()
            .filter(|def| def.id == "codebuddy")
            .collect();
        assert_eq!(rows.len(), 1, "one codebuddy row");
        let def = rows[0];
        assert_eq!(def.name, "WorkBuddy Code");
        assert_eq!(def.app, "WorkBuddy Code");
        assert_eq!(def.linux_app, "WorkBuddy Code");
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".codebuddy");
        assert!(super::desktop_roots("codebuddy").is_empty());

        assert_eq!(def.mcp_owned.len(), 3);
        assert_eq!(def.mcp_owned[0].path.raw, "~/.codebuddy/.mcp.json");
        assert_eq!(def.mcp_owned[1].path.raw, "~/.codebuddy/mcp.json");
        assert_eq!(def.mcp_owned[2].path.raw, "~/.codebuddy.json");
        for source in def.mcp_owned {
            assert!(
                source.label.starts_with("WorkBuddy Code"),
                "label renamed: {}",
                source.label
            );
        }
        for source in def.skill_owned {
            assert!(source.label.starts_with("WorkBuddy Code"));
        }
    }

    /// Kimi Code Desktop is the desktop surface of the `kimi` row and shares
    /// ~/.kimi-code with the CLI. Its app-only UI state roots are macOS and
    /// Windows only.
    #[test]
    fn kimi_code_desktop_is_declared_on_the_kimi_row() {
        let rows: Vec<_> = HARNESSES.iter().filter(|def| def.id == "kimi").collect();
        assert_eq!(rows.len(), 1, "one kimi row");
        let def = rows[0];
        assert_eq!(def.name, "Kimi");
        assert_eq!(def.app, "Kimi Code");
        assert_eq!(def.linux_app, "Kimi Code");
        assert_eq!(def.roots.len(), 2);
        assert_eq!(def.roots[0].raw, ".kimi");
        assert_eq!(def.roots[1].raw, ".kimi-code");
        assert_eq!(def.mcp_owned.len(), 2);

        let desktop = super::desktop_roots("kimi");
        assert_eq!(desktop.len(), 2);
        let expected = [
            (Os::Macos, "Library/Application Support/kimi-code-app"),
            (Os::Windows, "AppData/Roaming/kimi-code-app"),
        ];
        for (os, raw) in expected {
            let spec = desktop
                .iter()
                .find(|spec| spec.raw == raw)
                .unwrap_or_else(|| panic!("missing kimi desktop root for {}", os.label()));
            assert!(spec.applies_to(os));
            assert!(
                !def.roots.iter().any(|root| root.raw == raw),
                "{raw} belongs only to the desktop surface"
            );
        }
        assert!(
            !desktop.iter().any(|root| root.applies_to(Os::Linux)),
            "no Linux app-only root is documented"
        );
    }

    /// Poolside Assistant for desktop is a macOS app on the `poolside` row and
    /// shares ~/.config/poolside with the CLI.
    #[test]
    fn poolside_desktop_app_is_declared_on_the_poolside_row() {
        let rows: Vec<_> = HARNESSES
            .iter()
            .filter(|def| def.id == "poolside")
            .collect();
        assert_eq!(rows.len(), 1, "one poolside row");
        let def = rows[0];
        assert_eq!(def.name, "Poolside");
        assert_eq!(def.app, "Poolside");
        assert!(def.linux_app.is_empty());
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".config/poolside");
        assert!(def.roots[0].applies_to(Os::Macos));
        assert!(def.roots[0].applies_to(Os::Linux));
        assert!(!def.roots[0].applies_to(Os::Windows));
        assert!(super::desktop_roots("poolside").is_empty());

        assert_eq!(def.mcp_owned.len(), 1);
        let source = &def.mcp_owned[0];
        assert_eq!(source.path.raw, "~/.config/poolside/settings.yaml");
        assert_eq!(source.key, "mcp_servers");
        assert_eq!(source.owners, ["poolside"]);
    }

    /// Qwen Code Desktop is the desktop surface of the `qwen` row and shares
    /// ~/.qwen with the CLI.
    #[test]
    fn qwen_code_desktop_is_declared_on_the_qwen_row() {
        let rows: Vec<_> = HARNESSES.iter().filter(|def| def.id == "qwen").collect();
        assert_eq!(rows.len(), 1, "one qwen row");
        let def = rows[0];
        assert_eq!(def.name, "Qwen Code");
        assert_eq!(def.app, "Qwen Code Desktop");
        assert_eq!(def.linux_app, "Qwen Code Desktop");
        assert_eq!(def.roots.len(), 1);
        assert_eq!(def.roots[0].raw, ".qwen");
        assert!(super::desktop_roots("qwen").is_empty());

        assert_eq!(def.mcp_owned.len(), 1);
        let source = &def.mcp_owned[0];
        assert_eq!(source.path.raw, "~/.qwen/settings.json");
        assert_eq!(source.key, "mcpServers");
        assert_eq!(source.owners, ["qwen"]);
    }
}
