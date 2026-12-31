//! Normalised model for a scan. Everything the UI and CLI render comes from here,
//! and every row carries provenance back to a file or a probe.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Blocker,
    Attention,
    Note,
}

impl Severity {
    /// The one glyph per rank: the CLI and the interface print the same marks.
    pub fn glyph(self) -> &'static str {
        match self {
            Severity::Blocker => "✕",
            Severity::Attention => "⚠",
            Severity::Note => "○",
        }
    }

    /// Explicit weight, independent of declaration order. `Ord` sorts blocker
    /// first for display, which is the opposite of "worst", so exit-code
    /// selection must not rely on it.
    pub fn rank(self) -> u8 {
        match self {
            Severity::Blocker => 3,
            Severity::Attention => 2,
            Severity::Note => 1,
        }
    }

    /// Exit code contribution. A completed scan returns the highest severity.
    pub fn exit_code(self) -> i32 {
        match self {
            Severity::Blocker => 2,
            Severity::Attention => 1,
            Severity::Note => 0,
        }
    }
}

/// What a finding is about, at a glance. A second axis beside severity:
/// `Broken` and `Credentials` are both `Severity::Blocker` and exit 2. Assigned
/// in the core from the kind, like severity, so no shell derives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Concern {
    Broken,
    Credentials,
    Attention,
    Note,
}

impl Concern {
    pub fn glyph(self) -> &'static str {
        match self {
            Concern::Broken | Concern::Credentials => "✕",
            Concern::Attention => "⚠",
            Concern::Note => "○",
        }
    }

    /// The core's lowercase name for the concern, as the vocabulary table
    /// prints it.
    pub fn label(self) -> &'static str {
        match self {
            Concern::Broken => "broken",
            Concern::Credentials => "credentials",
            Concern::Attention => "attention",
            Concern::Note => "note",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    SecretInPlaintext,
    BrokenSymlink,
    SkillDrift,
    SkillDuplicate,
    /// The files no longer hash to what the install record says was installed.
    SkillChanged,
    InvalidFrontmatter,
    McpDivergent,
    ConfigUnparseable,
    ConfigUnreadable,
    /// The key is there, but in a shape this reader does not understand.
    ConfigUnrecognised,
    UnusedAgent,
    PathAbsent,
    /// registry.toml could not be parsed; the built-in registry was used.
    RegistryUnparseable,
    /// One registry.toml entry was refused; the rest of the file still applied.
    RegistryEntryRefused,
}

impl FindingKind {
    pub fn label(self) -> &'static str {
        match self {
            FindingKind::SecretInPlaintext => "secret",
            FindingKind::BrokenSymlink => "broken",
            FindingKind::SkillDrift => "drift",
            FindingKind::SkillDuplicate => "duplicate",
            FindingKind::SkillChanged => "changed",
            FindingKind::InvalidFrontmatter => "frontmatter",
            FindingKind::McpDivergent => "divergent",
            FindingKind::ConfigUnparseable => "parse",
            FindingKind::ConfigUnreadable => "unreadable",
            FindingKind::ConfigUnrecognised => "shape",
            FindingKind::UnusedAgent => "unused",
            FindingKind::PathAbsent => "absent",
            FindingKind::RegistryUnparseable => "registry",
            FindingKind::RegistryEntryRefused => "registry entry",
        }
    }
}

/// Which surface a finding belongs to. Assigned where the finding is
/// created: several kinds (config errors, plaintext secrets) are raised by
/// every surface, so this is not derivable from the kind alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingCategory {
    Agent,
    Skill,
    Mcp,
    Provider,
    Plugin,
    Hook,
}

impl FindingCategory {
    /// Fixed product order for a file claimed by several surfaces: the
    /// surface whose readers define the file's shape and whose actions can
    /// change it comes first; the read-only surfaces follow. Lower wins.
    pub fn ownership_rank(self) -> u8 {
        match self {
            FindingCategory::Mcp => 0,
            FindingCategory::Skill => 1,
            FindingCategory::Provider => 2,
            FindingCategory::Plugin => 3,
            FindingCategory::Hook => 4,
            FindingCategory::Agent => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Cli,
    Desktop,
    IdeExtension,
}

/// What a product does with agent work. A row can hold one role or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRole {
    /// Calls model providers directly.
    Harness,
    /// Runs other agent harnesses.
    Orchestrator,
}

impl AgentRole {
    pub fn label(self) -> &'static str {
        match self {
            AgentRole::Harness => "harness",
            AgentRole::Orchestrator => "orchestrator",
        }
    }
}

/// How a hosted agent harness relation is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostState {
    /// The orchestrator's own config or state names this harness (source set).
    Configured,
    /// Vendor docs say it can run this harness; no local config evidence.
    Capable,
}

/// One agent harness an orchestrator runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostedAgent {
    /// Registry id of the hosted harness, e.g. `opencode`.
    pub agent: String,
    pub state: HostState,
    /// File (and line where one exists) that names the harness; `Configured` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Provenance>,
}

/// One built-in reader that turns an orchestrator's own file or state into
/// configured hosted agents. Built-in only; the overlay never declares one.
#[derive(Debug, Clone, Copy)]
pub struct HostSource {
    pub path: crate::platform::ScanPath,
    pub format: HostFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostFormat {
    /// Conductor `conductor.db` `harness_accounts.harness`.
    HarnessAccounts,
    /// T3 Code `settings.json` `providerInstances` keys.
    ProviderInstances,
    /// Paseo `config.json` `agents.providers` keys.
    AgentProviders,
}

/// A count column an orchestrator has no own list for: hosted harnesses keep
/// their own. The core decides this; the UI prints `—`, never `0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountColumn {
    Mcp,
    Skills,
    Providers,
    Plugins,
    Hooks,
}

fn default_roles() -> Vec<AgentRole> {
    vec![AgentRole::Harness]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallState {
    Installed,
    ConfigOnly,
    NotFound,
}

impl InstallState {
    pub fn label(self) -> &'static str {
        match self {
            InstallState::Installed => "installed",
            InstallState::ConfigOnly => "config only",
            InstallState::NotFound => "not found",
        }
    }
}

/// Where an agent can be installed. One vendor may ship more than one, and each
/// surface has its own binary or bundle and its own configuration location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Cli,
    Desktop,
    Ide,
}

impl Surface {
    pub fn label(self) -> &'static str {
        match self {
            Surface::Cli => "cli",
            Surface::Desktop => "desktop",
            Surface::Ide => "ide",
        }
    }
}

/// One installation surface, judged on its own signals. A CLI with no binary but
/// a config directory is config-only; a desktop app is installed when its bundle
/// exists, even if its config lives somewhere the CLI never touches.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceState {
    pub surface: Surface,
    pub state: InstallState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    pub roots: Vec<RootInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Stdio,
    Http,
    Sse,
    /// Runs inside the host application's own process, with no command line;
    /// Cherry Studio's built-in servers are the first case.
    InProcess,
}

impl Transport {
    pub fn label(self) -> &'static str {
        match self {
            Transport::Stdio => "stdio",
            Transport::Http => "http",
            Transport::Sse => "sse",
            Transport::InProcess => "in-process",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provenance {
    /// The display label, with `~/` for a home path.
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// The same path in a form an opener can use. `file` is a label; a shell
    /// cannot expand `~`, so the desktop actions read this field instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

impl Provenance {
    pub fn new(file: impl Into<String>, line: Option<u32>) -> Self {
        let file = file.into();
        let path = std::path::Path::new(&file)
            .is_absolute()
            .then(|| file.clone());
        Self { file, line, path }
    }

    /// Attach the real path the scan opened. The label stays `~/…`.
    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RootInfo {
    pub path: String,
    pub exists: bool,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub kind: AgentKind,
    /// A product its vendor has retired. Reported only while configuration for
    /// it still exists, so a row always names something on this machine.
    #[serde(default)]
    pub discontinued: bool,
    /// Roles this row holds: harness, orchestrator, or both.
    #[serde(default = "default_roles")]
    pub roles: Vec<AgentRole>,
    /// Hosted harnesses this orchestrator runs. `None` when the row is not an
    /// orchestrator, or when a host source exists but could not be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosts: Option<Vec<HostedAgent>>,
    /// Columns an orchestrator has no own list for. Empty for harness-only rows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_own_counts: Vec<CountColumn>,
    pub state: InstallState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binary: Option<String>,
    /// Union of every surface's roots, retained for callers that only need paths.
    pub roots: Vec<RootInfo>,
    /// Per-surface detection: cli, desktop, ide. Empty never happens once detect runs.
    pub surfaces: Vec<SurfaceState>,
    /// Servers the agent declares in its own configuration. `None` when a
    /// source that could declare them could not be read: unknown, never zero.
    pub mcp_servers: Option<usize>,
    /// Model-provider declarations the agent itself configures. `None` when
    /// this build cannot query the agent's provider configuration, or a source
    /// that could declare them could not be read: unknown, never zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_providers: Option<usize>,
    pub skills: usize,
    /// Plugins this agent's own configuration declares or installs. `None` when
    /// a source that could declare them could not be read: unknown, never zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugins: Option<usize>,
    /// Hooks this agent's own configuration declares. Same unknown rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks: Option<usize>,
    /// Entries the agent also loads from another vendor's file or a shared hub.
    pub mcp_shared: usize,
    pub skills_shared: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_used: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sessions: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServer {
    pub name: String,
    /// Stable server identity computed by the core; groups aliases and is the
    /// key for an overview row. Never contains a credential or raw URL.
    pub id: String,
    /// Canonical label for the identity group, chosen by the core from the
    /// declared spellings; `name` stays this declaration's own label.
    pub display_name: String,
    /// Compact redaction-safe endpoint/command label for disambiguating rows
    /// that share a display name. The UI never parses commands or URLs.
    pub subtitle: String,
    pub agent: String,
    /// This row exists because `agent` reads someone else's file, not because
    /// the server is configured in that agent's own configuration.
    pub shared: bool,
    pub transport: Transport,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub args: Vec<String>,
    /// Always serialised, even when empty: clients render these maps and an
    /// omitted key is not the same shape as an empty one.
    pub env: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub enabled: bool,
    pub source: Provenance,
    /// Names of env vars / headers whose value was replaced before serialising.
    /// Always present: the inspector distinguishes "nothing redacted" from a
    /// field the server never sent.
    pub redacted: Vec<String>,
    /// The declaration belongs to an application database, not a config file.
    /// The app owns that write, so no edit can be planned for it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub read_only: bool,
    /// A toggle can be planned for this row here: its source is a config file in
    /// a format the editor writes. Separate from `read_only`, which names the
    /// database case — a YAML file is readable but not writable, and the two
    /// states need different copy in the UI.
    #[serde(default = "is_true")]
    pub writable: bool,
    /// Config fields on which another agent declares this server differently.
    /// The core does the comparison; a client prints these names, so two
    /// implementations of the same rule cannot disagree. Empty when the name is
    /// declared once or declared the same way everywhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub divergent: Vec<String>,
    /// The application whose own database holds this row, when that is its
    /// source. The change belongs inside that app, so the panel names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// The declaration as the file shows it: the lines around its own line,
    /// with credential-shaped text replaced. A database row has no file text,
    /// so it holds the normalised form here instead. The panel renders this
    /// verbatim; it never rebuilds a declaration from the normalised fields.
    pub snippet: String,
    /// The same declaration as this build understands it, in every syntax
    /// family the inspector can show, with the same fields marked redacted.
    /// `json` is always present; a family this build cannot render is absent.
    /// Absent as a whole when `snippet` already is the normalised form, so the
    /// panel never shows the same text twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normalised: Option<NormalisedForms>,
}

/// What the `edit` column answers: can this row be toggled from here, and if
/// not, why not? One answer in the core; every surface prints it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpEditState {
    File,
    Shared,
    Read,
    App,
}

impl McpEditState {
    pub fn label(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Shared => "shared",
            Self::Read => "read",
            Self::App => "app",
        }
    }
}

impl McpServer {
    /// The precedence matches `edit::plan_mcp_toggle`'s refusals: a database
    /// row is the app's, then a shared row belongs to its owner, then a
    /// writable file, then a limit of this editor.
    pub fn edit_state(&self) -> McpEditState {
        if self.read_only {
            McpEditState::App
        } else if self.shared {
            McpEditState::Shared
        } else if self.writable {
            McpEditState::File
        } else {
            McpEditState::Read
        }
    }
}

/// One normalised MCP declaration rendered in each syntax family the inspector
/// offers. The value is the same in all of them: only the spelling changes, so
/// a reader can compare it with the native snippet in a syntax they know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalisedForms {
    /// Pretty JSON. Always present: it renders every shape faithfully.
    pub json: String,
    /// TOML as a named table (`[server]`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toml: Option<String>,
    /// TOML as an array of tables (`[[mcp_servers]]`, Vibe's shape).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toml_array: Option<String>,
    /// YAML.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yaml: Option<String>,
}

/// How a model provider is authenticated, as the agent's own configuration
/// declares it. The credential itself is never carried: `auth_ref` names the
/// environment variable the agent reads, when it names one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderAuth {
    /// A signed-in account (ChatGPT/Codex, Claude, Gemini, Copilot, …).
    Oauth,
    /// An API key supplied inline in the provider's own entry.
    ApiKey,
    /// The key comes from an environment variable the config names.
    EnvKey,
    /// A command the agent runs to mint the credential (Codex-style
    /// `auth = { command = … }`); the command is configuration, not a secret.
    Command,
    /// A local endpoint that needs no credential (Ollama and friends).
    None,
    /// The configuration does not say how the key is supplied.
    Unknown,
}

impl ProviderAuth {
    pub fn label(self) -> &'static str {
        match self {
            ProviderAuth::Oauth => "oauth",
            ProviderAuth::ApiKey => "api key",
            ProviderAuth::EnvKey => "env key",
            ProviderAuth::Command => "command",
            ProviderAuth::None => "no auth",
            ProviderAuth::Unknown => "unknown",
        }
    }
}

/// One agent's declaration of one model provider, normalised from whatever
/// file that agent keeps it in. `endpoint` is the normalised base URL
/// (OpenAI/Codex style: scheme, host, port and path prefix, with the
/// operation suffix such as `/chat/completions` removed); absent when the
/// agent names a built-in provider without declaring an endpoint and no
/// canonical endpoint is known for it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderDeclaration {
    /// Registry id of the agent that declares this provider.
    pub agent: String,
    /// The provider's display name: the canonical spelling for a known
    /// provider (`Ollama`, `Poolside`, `llama.cpp`, …), else the name as
    /// the agent declares it. The raw spelling stays in `snippet`.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    pub auth: ProviderAuth,
    /// The environment variable the credential is read from, when the agent
    /// names one. A variable name is not a secret and is safe to show.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_ref: Option<String>,
    /// This is the provider the agent is configured to use by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub active: bool,
    /// The app's own on/off state for the provider, when it has one
    /// (Cherry Studio's enable switch). Absent when the source keeps no
    /// such state; `active` is the selected default, a different fact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// True for every declaration this build produces: a config entry or an
    /// auth-store sign-in (built-in providers are selectable from the store
    /// alone in the current config generation). Kept on the wire for older
    /// snapshots, which may carry `false`; the interface keeps its branch for
    /// that case.
    #[serde(default = "is_true", skip_serializing_if = "is_true_ref")]
    pub configured: bool,
    /// True when the declaration was read from a database (a vendor's
    /// sqlite/store) rather than a text file. The UI uses this to phrase
    /// where the credential lives.
    #[serde(default, skip_serializing_if = "is_false")]
    pub from_database: bool,
    pub source: Provenance,
    /// Names of credential fields whose value was replaced before serialising.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redacted: Vec<String>,
    /// The declaration as the file shows it, with credential-shaped text
    /// replaced. The panel renders this verbatim.
    pub snippet: String,
    /// The declaration's normalised fields as JSON: what this build
    /// understood, independent of the vendor's spelling. Credential fields
    /// are named in `redacted`, never valued. Absent in an older snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normalised: Option<String>,
}

/// Every agent configured with one model provider. The normalised endpoint is
/// the provider's unique identifier: two agents pointing at
/// `https://api.openai.com` are configured with the same provider however
/// they spell it locally. A declaration with no endpoint groups under its
/// declared name instead, and its `endpoint` stays absent — unknown, never
/// invented.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelProvider {
    /// The group's identity, computed once here: the normalised endpoint, or
    /// `builtin:<squashed name>` when no endpoint is known. Every surface keys
    /// its rows and selections by this string.
    pub key: String,
    /// Normalised endpoint, the unique identifier; absent when none of the
    /// declarations name one and no canonical endpoint is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// The provider's consistent display name (canonical for a known
    /// provider), from its declarations' endpoint host or first declaration.
    pub name: String,
    /// Registry ids of agents configured with this provider.
    pub agents: Vec<String>,
    /// Every agent's own declaration behind this row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declarations: Vec<ProviderDeclaration>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// An older snapshot predates the field; those rows were editable, so that is
/// the honest default for a document that does not say.
fn is_true() -> bool {
    true
}

/// `skip_serializing_if` predicate: omit the field when it holds the default.
fn is_true_ref(value: &bool) -> bool {
    *value
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillState {
    /// One real copy, reachable by every listed agent.
    Shared,
    /// Several distinct copies with identical content.
    Duplicate,
    /// Several distinct copies whose content differs.
    Drift,
    /// A single unshared copy.
    Single,
}

/// Where a skill copy's content lives, decided once in the core from the
/// registry's declared roots so every front end and the CLI read one answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopyPlace {
    /// The shared `~/.agents/skills` hub.
    Hub,
    /// Inside a root the owning agent declares.
    Config,
    /// Anywhere else: another app's data or a checkout.
    Outside,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillCopy {
    pub dir: String,
    pub real_path: String,
    pub hash: String,
    /// The size of the copy's real folder in bytes, counted with the hash
    /// walk's rules. Absent when the walk failed; a broken link has no
    /// content, so it stays `Some(0)`. A link and its target share the number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    pub agents: Vec<String>,
    /// Agents whose own configuration this copy lives under.
    pub owners: Vec<String>,
    pub is_symlink: bool,
    /// Where the copy resolves: the shared hub, the owning agent's own
    /// configuration, or elsewhere. Absent for a broken link, which resolves
    /// nowhere. The single answer every front end reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<CopyPlace>,
    pub valid: bool,
    /// Why the copy cannot be trusted, or why it differs from its directory
    /// (see `mismatch`). Set only when there is something to say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// The frontmatter `name` disagrees with the directory name. Clients load
    /// such a skill with a warning, so it is a mismatch, not an invalid copy.
    #[serde(default)]
    pub mismatch: bool,
    /// The owning app has this copy switched off in its own settings. The copy
    /// is still on disk and still counted; only that app skips it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
    /// A symlink whose target does not exist. The copy carries no content, so
    /// it exists to show the link itself rather than to be compared.
    #[serde(default)]
    pub broken: bool,
    /// This exact path can be removed here: it is inside `$HOME` and belongs to
    /// an agent's own configuration or the shared hub. False for a path outside
    /// `$HOME` and for another app's library or a checkout, which Agent Toolbox
    /// reads but does not own. The core answers once, so a shell never guesses
    /// from the path.
    #[serde(default, skip_serializing_if = "is_false")]
    pub removable: bool,
}

/// What the install record lets the build say about the files on disk. A record
/// with no comparable hash is not "unchanged": it is unverified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallCheck {
    /// The folder hashes to the `computedHash` the installer wrote.
    Match,
    /// The files no longer hash to it: something changed them after install.
    Changed,
    /// The record holds no hash this build can reproduce. A v3 lock stores the
    /// source folder's git tree hash, which names a tree upstream rather than
    /// these files, so it cannot prove anything about them.
    Unverified,
}

/// What the install record says about where a skill came from. The record is a
/// lock file `npx skills add` writes; nothing verifies it, so it is a report,
/// not a fact about the content.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallSource {
    /// `owner/repo` or a URL, as the installer normalised it.
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_path: Option<String>,
    /// What the installer hashed the folder to. Kept in the core to check a
    /// folder against it, and not sent to a shell: a hash on a screen says
    /// nothing a reader can act on.
    #[serde(skip_serializing)]
    pub computed_hash: Option<String>,
    /// The git tree id of the source folder, as a v3 lock records it. It names
    /// a tree upstream; only a network check can compare it with these files.
    #[serde(skip_serializing)]
    pub skill_folder_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub state: SkillState,
    pub copies: Vec<SkillCopy>,
    /// Every agent that reaches a copy, including readers of a shared source.
    pub agents: Vec<String>,
    /// Agents with a copy in their own skills directory. `agents` minus this is
    /// the set that merely also reads it.
    pub owners: Vec<String>,
    /// Agents whose settings switch this skill off, by name or path. The
    /// setting belongs to the app, so this includes an agent that only reads a
    /// shared copy. Derived in the core, so the interface reads one fact.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_in: Vec<String>,
    /// Where the install record says it came from. Absent when nothing recorded
    /// it: a hand copy, or a skill that came in through a plugin marketplace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_from: Option<InstallSource>,
    /// What the record lets this build say about the files. Absent when nothing
    /// recorded the install, so a hand copy is not called unverified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_check: Option<InstallCheck>,
    pub bytes: u64,
    pub lines: u64,
}

/// One plugin an agent's own configuration declares or installs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plugin {
    pub name: String,
    pub agent: String,
    /// The marketplace the entry came from, when its key names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marketplace: Option<String>,
    /// Whether the agent loads it; absent when the source does not say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    pub source: Provenance,
    /// Field names whose value was replaced before serialising.
    pub redacted: Vec<String>,
}

/// One hook an agent runs on an event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hook {
    pub agent: String,
    /// The vendor's event name, verbatim (`SessionStart`, `beforeShellExecution`).
    pub event: String,
    /// Whether the agent runs it; absent when the source does not say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    pub source: Provenance,
}

/// A skill a vendor ships inside its own installation.
///
/// Reported apart from `Skill`: the user did not install it, an update
/// replaces it, and counting it as a copy would claim an install that never
/// happened. Every row names the agent that ships it and the directory it
/// lives in, so a built-in never looks like a user skill.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltInSkill {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Registry id of the agent whose installation carries it.
    pub agent: String,
    /// The skill directory as display text (`~/…`).
    pub dir: String,
    /// The agent's own settings switch this built-in off. It still ships with
    /// the installation, so the row is muted rather than dropped.
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
    pub bytes: u64,
    pub lines: u64,
}

/// What a finding is about, in the form an action can use. The UI maps this
/// to an existing plan builder; it never writes on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FindingTarget {
    /// One agent's declaration of one server, in one file.
    McpServer {
        agent: String,
        name: String,
        file: String,
    },
    /// A server by identity across agents, for a divergence. `id` is the key;
    /// `name` is the group's display name, used in copy.
    McpServerOverview {
        id: String,
        name: String,
    },
    /// One installed copy (directory or link).
    SkillCopy {
        path: String,
    },
    /// A skill by name, across its copies.
    Skill {
        name: String,
    },
    Agent {
        id: String,
    },
    /// An application database, which the app owns: the panel names the app
    /// that must make the change instead of re-deriving it from MCP rows.
    AppDatabase {
        app: String,
        path: String,
    },
    /// A file with no structured action: open it.
    File {
        path: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    /// Stable across rescans: a hash of kind, file and line, not of the
    /// wording. Empty only before `findings::finalize`.
    pub id: String,
    /// The user marked this finding ignored. It keeps its severity and stays
    /// in the list; the active counters and exit codes leave it out.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ignored: bool,
    pub severity: Severity,
    pub concern: Concern,
    pub kind: FindingKind,
    pub category: FindingCategory,
    /// Other surfaces that raised the same problem; set when rows merge.
    pub also_in: Vec<FindingCategory>,
    /// Registry ids of the agents this finding is about, for the row's marks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
    pub title: String,
    pub detail: String,
    pub evidence: Provenance,
    pub target: Option<FindingTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
}

/// One entry in the user's ignore store. `title` and `file` are what the
/// finding looked like when it was ignored, so an entry whose finding has
/// gone can still be named and un-ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgnoredFinding {
    pub id: String,
    pub title: String,
    pub file: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeResult {
    Found,
    Absent,
    Unreadable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Probe {
    pub path: String,
    pub label: String,
    pub result: ProbeResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Counters {
    pub agents: usize,
    pub agents_installed: usize,
    /// Agents with a CLI actually installed, and with a desktop app installed.
    /// `agents_installed` counts the union, so a vendor shipping both counts once.
    pub agents_cli: usize,
    pub agents_desktop: usize,
    /// Rows that hold the orchestrator role, pure or dual.
    #[serde(default)]
    pub agents_orchestrators: usize,
    /// Distinct server identities, not distinct names or one row per reading
    /// agent: two aliases of one endpoint count once.
    pub mcp_servers: usize,
    /// Every agent/file row behind those names, own and shared.
    pub mcp_declarations: usize,
    /// Distinct model providers, by normalised endpoint.
    #[serde(default)]
    pub model_providers: usize,
    /// Every agent's own declaration behind those providers.
    #[serde(default)]
    pub provider_declarations: usize,
    pub skills: usize,
    pub findings: usize,
    /// Findings the user ignored: not in `findings` or the concern counts.
    pub ignored: usize,
    pub broken: usize,
    pub credentials: usize,
    pub attention: usize,
    pub notes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageCause {
    NotInstalled,
    DaemonNotRunning,
    TokenRejected,
    ApiVersionNotUnderstood,
    Timeout,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageState {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<UsageCause>,
    /// Fleet output tokens as the daemon reports them. Summing per-agent rows
    /// would understate the total whenever some agents carry no token data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_tokens: Option<u64>,
    /// Fleet sessions, summed only when every reported agent has a count. An
    /// unknown added as zero would be a wrong number, not a small one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_sessions: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Why session counts are unknown when Agents View's summary answered but
    /// its agents list could not be read after a retry. Absent when the list
    /// was read; `detail` is for a usage response that failed outright.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sessions_detail: Option<String>,
    /// Per-agent usage keyed by our agent id, when it can be mapped.
    pub by_agent: BTreeMap<String, AgentUsage>,
    /// Harnesses Agents View names that match no registry row. Reported rather
    /// than dropped: their usage is inside the fleet total but has no row here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmapped: Vec<UnmappedHarness>,
    /// Registry ids whose sessions Agents View parses, from its own provider
    /// list. This is what separates "nothing recorded" from "not watched":
    /// absent when the daemon did not answer the question, so an unlisted agent
    /// stays unknown rather than being called unwatched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitored: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnmappedHarness {
    pub name: String,
    pub sessions: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
}

/// One agent's output tokens and cost over one trailing window, summed in
/// the core from the summary's daily breakdowns. Absent fields are unknown,
/// never zero: an agent active in the window whose breakdowns carry no
/// token figure reports presence here with the figure still missing.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UsageWindow {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

/// Trailing-window usage per agent. A window is present only when the agent
/// appears in that window's daily breakdowns, so presence is also the
/// activity record a period filter narrows by.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UsageWindows {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d7: Option<UsageWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d30: Option<UsageWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d365: Option<UsageWindow>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentUsage {
    /// Sessions Agents View counted. `None` when the harness is known only from
    /// the usage summary and the agents list was not read: a zero there would
    /// be a count the daemon never gave, and would raise a false unused finding
    /// for an installed agent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sessions: Option<u64>,
    /// Unknown until the API reports it. Not reported is `None`, never `0`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_used: Option<String>,
    /// Trailing 7/30/365-day token and cost sums from the daily breakdowns.
    /// Absent when the daemon's summary carries none (the analytics
    /// fallback), which the usage panel states rather than zeroing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<UsageWindows>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema: u32,
    pub generated_at: String,
    pub host: String,
    pub duration_ms: u128,
    pub counters: Counters,
    pub agents: Vec<Agent>,
    pub mcp: Vec<McpServer>,
    /// Model providers grouped by normalised endpoint, with every agent's
    /// declaration behind each one. Empty when no queried agent declares one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<ModelProvider>,
    pub skills: Vec<Skill>,
    /// Skills each vendor ships with its agent. Outside `skills` and its
    /// counters: this is what the agent already carries, not what was
    /// installed.
    #[serde(default)]
    pub built_in_skills: Vec<BuiltInSkill>,
    /// Every agent's own plugin declarations and installs.
    #[serde(default)]
    pub plugins: Vec<Plugin>,
    /// Every agent's own hook declarations.
    #[serde(default)]
    pub hooks: Vec<Hook>,
    pub findings: Vec<Finding>,
    /// Every entry in the user's ignore store, including ones no finding
    /// matches any more, so the Ignored view can always un-ignore them.
    #[serde(default)]
    pub ignored_findings: Vec<IgnoredFinding>,
    pub probes: Vec<Probe>,
    /// Present when the scan ran with usage, as the shells and `atb doctor`
    /// do. Absent from a plain filesystem scan or an export that left it out;
    /// the inventory is complete either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<UsageState>,
}

impl Snapshot {
    /// Worst severity across active findings; `None` when clean. An ignored
    /// finding keeps its severity but does not decide the exit code.
    pub fn worst(&self) -> Option<Severity> {
        self.findings
            .iter()
            .filter(|f| !f.ignored)
            .map(|f| f.severity)
            .max_by_key(|s| s.rank())
    }
    pub fn exit_code(&self) -> i32 {
        self.worst().map(|s| s.exit_code()).unwrap_or(0)
    }
}

#[cfg(test)]
mod exit_code_tests {
    use super::Severity;

    #[test]
    fn severity_exit_codes_are_the_contract() {
        assert_eq!(Severity::Blocker.exit_code(), 2);
        assert_eq!(Severity::Attention.exit_code(), 1);
        assert_eq!(Severity::Note.exit_code(), 0);
    }
}
