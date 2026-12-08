//! Declarative registry of harnesses and the locations they read.
//!
//! Detection is deliberately three independent signals (binary on PATH, config
//! root present, app bundle present), so a stale config directory never reads as
//! an installation. A path that does not exist is simply absent — never a false
//! positive.
//!
//! Paths starting with `~/` expand against `$HOME`. Sources may be shared by
//! several agents (`~/.agents/...`), which is why ownership lives on the source
//! rather than on the agent.

use crate::model::AgentKind;

pub struct AgentDef {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: AgentKind,
    /// Executable names to resolve on `$PATH` and in Homebrew's `bin`, or the
    /// path a vendor installs its binary at (`~/…`).
    pub bins: &'static [&'static str],
    pub roots: &'static [&'static str],
    /// macOS application bundle name, without `.app`.
    pub app: &'static str,
    /// The `Name=` of the verified Linux desktop entry that launches the app,
    /// empty when none. Linux has no application bundle, so this is the desktop
    /// surface's install signal there; see `desktop::Catalog`.
    pub linux_app: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpFormat {
    Json,
    Jsonc,
    Toml,
}

pub struct McpSource {
    pub path: &'static str,
    pub format: McpFormat,
    /// Top-level key holding the server map, in that vendor's spelling.
    pub key: &'static str,
    pub owners: &'static [&'static str],
    pub label: &'static str,
}

/// Vendors that keep their server list in a SQLite database instead of a file.
/// One row per server, with env/args/headers as JSON text columns.
#[derive(Debug)]
pub struct McpDbSource {
    pub path: &'static str,
    /// Table holding one row per server; see `mcp::read_db` for the columns.
    pub table: &'static str,
    pub owners: &'static [&'static str],
    pub label: &'static str,
}

pub struct SkillSource {
    pub path: &'static str,
    pub owners: &'static [&'static str],
    pub label: &'static str,
}

pub const AGENTS: &[AgentDef] = &[
    AgentDef {
        id: "claude",
        name: "Claude Code",
        kind: AgentKind::Cli,
        bins: &["claude"],
        roots: &[".claude"],
        app: "Claude",
        linux_app: "",
    },
    AgentDef {
        id: "codex",
        name: "Codex",
        kind: AgentKind::Cli,
        bins: &["codex"],
        roots: &[".codex"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "opencode",
        name: "OpenCode",
        kind: AgentKind::Cli,
        // Its installer drops the binary in its own directory rather than a bin
        // directory on `$PATH`, so the path is declared, never guessed.
        bins: &["opencode", "~/.opencode/bin/opencode"],
        roots: &[".config/opencode", ".local/share/opencode"],
        // The desktop app runs the same engine and reads ~/.config/opencode, so
        // it is a second surface of this row rather than a separate agent.
        app: "OpenCode",
        // The Linux desktop build is an AppImage, exported by appimaged as
        // `OpenCode`. It keeps no configuration of its own — its app-support
        // directory holds window state, drafts and onboarding — so it declares
        // no desktop root.
        linux_app: "OpenCode",
    },
    AgentDef {
        id: "zot",
        name: "Zot",
        kind: AgentKind::Cli,
        bins: &["zot"],
        // Zot's state directory is `$ZOT_HOME`, which is Application Support
        // on macOS and `$XDG_STATE_HOME/zot` where that is set.
        roots: &["Library/Application Support/zot"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "kilo",
        name: "Kilo",
        kind: AgentKind::Cli,
        bins: &["kilo"],
        // The live config is under ~/.config/kilo; ~/.kilocode and ~/.kilo are
        // left from older installs and still hold skills, so all three are
        // Kilo's own.
        roots: &[".config/kilo", ".kilocode", ".kilo"],
        app: "Kilo",
        linux_app: "",
    },
    AgentDef {
        id: "crush",
        name: "Charm Crush",
        kind: AgentKind::Cli,
        bins: &["crush"],
        // Skills live under ~/.config/crush; ~/.crush holds the rest.
        roots: &[".crush", ".config/crush"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "vibe",
        name: "Mistral Vibe",
        kind: AgentKind::Cli,
        bins: &["vibe"],
        roots: &[".vibe"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "poolside",
        name: "Poolside",
        kind: AgentKind::Cli,
        bins: &["pool"],
        roots: &[".config/poolside"],
        app: "",
        linux_app: "",
    },
    // Retired by its vendor. Kept for leftover configuration only; see
    // `discontinued`.
    AgentDef {
        id: "continue",
        name: "Continue",
        kind: AgentKind::Cli,
        bins: &["continue"],
        roots: &[".continue"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "ollama",
        name: "Ollama",
        kind: AgentKind::Cli,
        bins: &["ollama"],
        roots: &[".ollama"],
        app: "Ollama",
        linux_app: "",
    },
    // Retired by its vendor. Kept for leftover configuration only; see
    // `discontinued`.
    AgentDef {
        id: "gemini",
        name: "Gemini CLI",
        kind: AgentKind::Cli,
        bins: &["gemini"],
        roots: &[".gemini"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "copilot",
        name: "GitHub Copilot CLI",
        kind: AgentKind::Cli,
        bins: &["copilot"],
        roots: &[".copilot"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "qwen",
        name: "Qwen Code",
        kind: AgentKind::Cli,
        bins: &["qwen"],
        roots: &[".qwen"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "amp",
        name: "Amp",
        kind: AgentKind::Cli,
        bins: &["amp"],
        roots: &[".local/share/amp", ".config/amp"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "aider",
        name: "Aider",
        kind: AgentKind::Cli,
        bins: &["aider"],
        roots: &[".aider"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "goose",
        name: "Goose",
        kind: AgentKind::Cli,
        bins: &["goose"],
        // ~/.goose is the older skills directory; both are Goose's own.
        roots: &[".config/goose", ".goose"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "augment",
        name: "Augment",
        kind: AgentKind::Cli,
        bins: &["augment"],
        roots: &[".augment"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "cursor",
        name: "Cursor",
        kind: AgentKind::Cli,
        bins: &["cursor-agent"],
        roots: &[".cursor"],
        app: "Cursor",
        linux_app: "",
    },
    AgentDef {
        id: "zed",
        name: "Zed",
        kind: AgentKind::IdeExtension,
        bins: &["zed"],
        roots: &[".config/zed"],
        app: "Zed",
        linux_app: "",
    },
    AgentDef {
        id: "windsurf",
        name: "Windsurf",
        kind: AgentKind::IdeExtension,
        bins: &[],
        roots: &[".codeium/windsurf"],
        app: "Windsurf",
        linux_app: "",
    },
    AgentDef {
        id: "antigravity",
        name: "Antigravity",
        kind: AgentKind::IdeExtension,
        bins: &[],
        // The extension keeps its state under ~/.antigravity-ide and its agent
        // runtime, skills included, under ~/.agent.
        roots: &[".antigravity-ide", ".agent"],
        app: "Antigravity",
        linux_app: "",
    },
    AgentDef {
        id: "factory",
        name: "Factory Droid",
        kind: AgentKind::Cli,
        bins: &["droid"],
        roots: &[".factory"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "kimi",
        name: "Kimi",
        kind: AgentKind::Cli,
        bins: &["kimi"],
        roots: &[".kimi", ".kimi-code"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "iflow",
        name: "iFlow",
        kind: AgentKind::Cli,
        bins: &["iflow"],
        roots: &[".iflow"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "zencoder",
        name: "Zencoder",
        kind: AgentKind::Cli,
        bins: &["zencoder"],
        roots: &[".zencoder"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "openhands",
        name: "OpenHands",
        kind: AgentKind::Cli,
        bins: &["openhands"],
        roots: &[".openhands"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "kiro",
        name: "Kiro",
        kind: AgentKind::IdeExtension,
        bins: &["kiro"],
        roots: &[".kiro"],
        app: "Kiro",
        linux_app: "",
    },
    AgentDef {
        id: "trae",
        name: "Trae",
        kind: AgentKind::IdeExtension,
        bins: &["trae"],
        roots: &[".trae"],
        app: "Trae",
        linux_app: "",
    },
    AgentDef {
        id: "junie",
        name: "Junie",
        kind: AgentKind::IdeExtension,
        bins: &["junie"],
        roots: &[".junie"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "mimocode",
        name: "MiMoCode",
        kind: AgentKind::Cli,
        bins: &["mimo"],
        roots: &[".mimocode", ".local/share/mimocode"],
        // The desktop app is branded Xiaomi MiMo AI and bundles the same engine.
        app: "Xiaomi MiMo AI",
        linux_app: "",
    },
    AgentDef {
        id: "nanocoder",
        name: "Nanocoder",
        kind: AgentKind::Cli,
        bins: &["nanocoder"],
        roots: &[".nanocoder"],
        app: "",
        linux_app: "",
    },
    // The editor itself, which is what holds an MCP list and hosts the Copilot,
    // Cline and Roo Code extensions below. Its `code` launcher is not a second
    // CLI surface, so no binary is declared.
    AgentDef {
        id: "vscode",
        name: "Visual Studio Code",
        kind: AgentKind::IdeExtension,
        bins: &[],
        roots: &["Library/Application Support/Code/User"],
        app: "Visual Studio Code",
        linux_app: "",
    },
    AgentDef {
        id: "cline",
        name: "Cline",
        kind: AgentKind::IdeExtension,
        bins: &[],
        roots: &[
            "Library/Application Support/Code/User/globalStorage/saoudrizwan.claude-dev",
            ".cline",
        ],
        app: "",
        linux_app: "",
    },
    // Retired by its vendor. Kept for leftover configuration only; see
    // `discontinued`.
    AgentDef {
        id: "roocode",
        name: "Roo Code",
        kind: AgentKind::IdeExtension,
        bins: &[],
        roots: &[
            "Library/Application Support/Code/User/globalStorage/rooveterinaryinc.roo-cline",
            ".roo",
        ],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "zcode",
        name: "ZCode",
        kind: AgentKind::Cli,
        bins: &["zcode"],
        roots: &[".zcode"],
        app: "ZCode",
        linux_app: "",
    },
    AgentDef {
        id: "hermes",
        name: "Hermes Agent",
        kind: AgentKind::Cli,
        bins: &["hermes"],
        roots: &[".hermes"],
        app: "",
        linux_app: "Hermes",
    },
    AgentDef {
        id: "commandcode",
        name: "Command Code",
        kind: AgentKind::Cli,
        // Its package installs the same entry point under both names; `cmd` is
        // the one Homebrew's `bin` carries.
        bins: &["commandcode", "cmd"],
        roots: &[".commandcode"],
        app: "Command Code",
        linux_app: "",
    },
    AgentDef {
        id: "pi",
        name: "Pi",
        kind: AgentKind::Cli,
        bins: &["pi"],
        roots: &[".pi"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "qoder",
        name: "Qoder",
        kind: AgentKind::IdeExtension,
        bins: &["qoder"],
        roots: &[".qoder"],
        app: "Qoder",
        linux_app: "",
    },
    AgentDef {
        id: "codebuddy",
        name: "CodeBuddy",
        kind: AgentKind::Cli,
        bins: &["codebuddy"],
        roots: &[".codebuddy"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "cherry",
        name: "Cherry Studio",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[".cherrystudio"],
        app: "Cherry Studio",
        linux_app: "Cherry Studio",
    },
    AgentDef {
        id: "jan",
        name: "Jan",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[".jan"],
        app: "Jan",
        linux_app: "",
    },
    AgentDef {
        id: "chatgpt",
        name: "ChatGPT",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[],
        app: "ChatGPT",
        linux_app: "",
    },
    AgentDef {
        id: "openworker",
        name: "OpenWorker",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[".config/coworker"],
        app: "OpenWorker",
        linux_app: "",
    },
    AgentDef {
        id: "warp",
        name: "Warp",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[".warp"],
        app: "Warp",
        linux_app: "",
    },
    // Meta's Muse agent app keeps no global config on disk: its settings live in
    // user defaults and its MCP servers come from a project `.mcp.json`, which is
    // out of scope. The bundle is the only honest signal.
    AgentDef {
        id: "muse",
        name: "Muse",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[],
        app: "Muse",
        linux_app: "",
    },
    // Nod runs a local VM (Lima) per install and keeps everything inside it, so
    // there is no file on this side to point at either.
    AgentDef {
        id: "nod",
        name: "Nod",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[],
        app: "Nod",
        linux_app: "",
    },
    // Freebuff's desktop app and its CLI are separate installs with separate
    // configuration, so they are separate agents rather than two surfaces.
    AgentDef {
        id: "freebuff",
        name: "Freebuff Desktop",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[],
        app: "Freebuff",
        linux_app: "Freebuff",
    },
    AgentDef {
        id: "freebuff-cli",
        name: "Freebuff CLI",
        kind: AgentKind::Cli,
        bins: &["freebuff"],
        roots: &[".config/manicode"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "antigravity-cli",
        name: "Antigravity CLI",
        kind: AgentKind::Cli,
        bins: &["agy"],
        roots: &[],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "jcode",
        name: "Jcode",
        kind: AgentKind::Cli,
        bins: &["jcode"],
        roots: &[".jcode"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "omp",
        name: "Oh-My-Pi",
        kind: AgentKind::Cli,
        bins: &["omp"],
        roots: &[".omp"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "smallcode",
        name: "Smallcode",
        kind: AgentKind::Cli,
        bins: &["smallcode"],
        roots: &[".config/smallcode", ".smallcode"],
        app: "",
        linux_app: "",
    },
    // Augure ships two harnesses with separate engines: the CLI is derived from
    // Codex and keeps its Codex-style state in ~/.augure, while the desktop app
    // runs a Hermes Agent engine and keeps its own data under Application
    // Support. They are separate agents, not two surfaces of one install.
    AgentDef {
        id: "augure-cli",
        name: "Augure CLI",
        kind: AgentKind::Cli,
        bins: &["augure", "~/.local/bin/augure"],
        roots: &[".augure"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "augure-desktop",
        name: "Augure Desktop",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &["Library/Application Support/Augure"],
        app: "Augure",
        linux_app: "",
    },
    AgentDef {
        id: "unsloth",
        name: "Unsloth",
        kind: AgentKind::Desktop,
        bins: &["unsloth"],
        roots: &[".unsloth"],
        app: "Unsloth",
        linux_app: "",
    },
    AgentDef {
        id: "hanzo",
        name: "Hanzo",
        kind: AgentKind::Cli,
        bins: &["hanzo"],
        roots: &[".hanzo"],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "codebuff",
        name: "Codebuff",
        kind: AgentKind::Cli,
        bins: &["codebuff"],
        roots: &[],
        app: "",
        linux_app: "",
    },
];

/// Configuration owned by a desktop app rather than its CLI. These are the
/// locations that differ between the two surfaces; `roots` on the agent covers
/// the CLI side. Verified paths only — a guessed path is a false positive.
///
/// A table rather than a match so the ids can be held to `AGENTS`: an id that
/// names no agent detaches its app's configuration with nothing to show for it.
const DESKTOP_ROOTS: &[(&str, &[&str])] = &[
    // The app keeps its data under Application Support on macOS, under
    // ~/.config on Linux; ~/.config/freebuff-desktop is the CLI's desktop state.
    (
        "freebuff",
        &[
            "Library/Application Support/Freebuff",
            ".config/Freebuff",
            ".config/freebuff-desktop",
        ],
    ),
    // Claude Code reads ~/.claude.json; the Claude app has its own file.
    ("claude", &["Library/Application Support/Claude"]),
    // The app's agents, skill library and database all live under its data dir;
    // ~/.cherrystudio is only its preference file.
    // Linux builds keep the same internal layout under ~/.config.
    (
        "cherry",
        &[
            "Library/Application Support/CherryStudio",
            ".config/CherryStudio",
        ],
    ),
    ("kilo", &["Library/Application Support/Kilo Desktop"]),
    ("commandcode", &["Library/Application Support/Command Code"]),
    (
        "unsloth",
        &["Library/Application Support/ai.unsloth.studio"],
    ),
    // The MiMoCode desktop app keeps its engine, skills and preferences here;
    // ~/.mimocode is the npm-installed CLI.
    ("mimocode", &["Library/Application Support/Xiaomi MiMo AI"]),
    // Jan's settings and data sit in its app-support directory; ~/.jan is only
    // a legacy skills directory.
    ("jan", &["Library/Application Support/Jan"]),
];

/// Every root the registry declares for an agent, CLI and desktop alike: the
/// directories that hold its own data, which a copy resolving into them belongs
/// to. One list, so no caller re-derives it from a different source.
pub fn declared_roots(id: &str) -> Vec<&'static str> {
    let mut roots: Vec<&'static str> = agent(id).map(|def| def.roots.to_vec()).unwrap_or_default();
    for root in desktop_roots(id) {
        if !roots.contains(root) {
            roots.push(root);
        }
    }
    roots
}

pub fn desktop_roots(id: &str) -> &'static [&'static str] {
    DESKTOP_ROOTS
        .iter()
        .find(|(agent_id, _)| *agent_id == id)
        .map(|(_, roots)| *roots)
        .unwrap_or(&[])
}

pub const MCP_SOURCES: &[McpSource] = &[
    McpSource {
        path: "~/.claude.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["claude"],
        label: "Claude Code",
    },
    // The ChatGPT desktop app, Codex CLI and Codex IDE extension share this file.
    McpSource {
        path: "~/.codex/config.toml",
        format: McpFormat::Toml,
        key: "mcp_servers",
        owners: &["codex"],
        label: "Codex",
    },
    McpSource {
        path: "~/.cursor/mcp.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["cursor"],
        label: "Cursor",
    },
    // Freebuff CLI and ZCode read this shared file directly; the others use the
    // adjacent `skills/` convention only.
    McpSource {
        path: "~/.agents/mcp.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &[],
        label: "Shared .agents",
    },
    McpSource {
        path: "~/.config/opencode/opencode.json",
        format: McpFormat::Jsonc,
        key: "mcp",
        owners: &["opencode"],
        label: "OpenCode",
    },
    McpSource {
        path: "~/.config/opencode/opencode.jsonc",
        format: McpFormat::Jsonc,
        key: "mcp",
        owners: &["opencode"],
        label: "OpenCode",
    },
    // Kilo's current CLI, VS Code and JetBrains clients all read these files.
    McpSource {
        path: "~/Library/Application Support/zot/mcp.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["zot"],
        label: "Zot",
    },
    McpSource {
        path: "~/.config/kilo/kilo.jsonc",
        format: McpFormat::Jsonc,
        key: "mcp",
        owners: &["kilo"],
        label: "Kilo",
    },
    McpSource {
        path: "~/.config/kilo/kilo.json",
        format: McpFormat::Jsonc,
        key: "mcp",
        owners: &["kilo"],
        label: "Kilo",
    },
    McpSource {
        path: "~/.kilocode/cli/global/settings/mcp_settings.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kilo"],
        label: "Kilo (legacy CLI)",
    },
    // The VS Code extension keeps its own settings under the editor's global
    // storage, which is where its server list actually lives.
    McpSource {
        path: "~/Library/Application Support/Code/User/globalStorage/kilocode.kilo-code/settings/mcp_settings.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kilo"],
        label: "Kilo Code (VS Code)",
    },
    McpSource {
        path: "~/.gemini/settings.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["gemini"],
        label: "Gemini CLI",
    },
    McpSource {
        path: "~/.copilot/mcp-config.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["copilot"],
        label: "Copilot CLI",
    },
    McpSource {
        path: "~/.kimi-code/mcp.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kimi"],
        label: "Kimi",
    },
    McpSource {
        path: "~/.kimi/mcp.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kimi"],
        label: "Kimi (older layout)",
    },
    McpSource {
        path: "~/.continue/config.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["continue"],
        label: "Continue",
    },
    McpSource {
        path: "~/.config/crush/crush.json",
        format: McpFormat::Json,
        key: "mcp",
        owners: &["crush"],
        label: "Crush",
    },
    McpSource {
        path: "~/.vibe/config.toml",
        format: McpFormat::Toml,
        key: "mcp_servers",
        owners: &["vibe"],
        label: "Mistral Vibe",
    },
    McpSource {
        path: "~/.factory/mcp.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["factory"],
        label: "Factory Droid",
    },
    McpSource {
        path: "~/.zcode/cli/config.json",
        format: McpFormat::Json,
        key: "mcp.servers",
        owners: &["zcode"],
        label: "ZCode",
    },
    McpSource {
        path: "~/.qwen/settings.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["qwen"],
        label: "Qwen Code",
    },
    McpSource {
        path: "~/.augment/settings.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["augment"],
        label: "Augment",
    },
    McpSource {
        path: "~/.codeium/windsurf/mcp_config.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["windsurf"],
        label: "Windsurf",
    },
    McpSource {
        path: "~/.zed/settings.json",
        format: McpFormat::Jsonc,
        key: "context_servers",
        owners: &["zed"],
        label: "Zed",
    },
    McpSource {
        path: "~/.omp/agent/mcp.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["omp"],
        label: "Oh-My-Pi",
    },
    McpSource {
        path: "~/.pi/agent/mcp.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["pi"],
        label: "Pi",
    },
    McpSource {
        path: "~/.config/amp/settings.json",
        format: McpFormat::Jsonc,
        key: "amp.mcpServers",
        owners: &["amp"],
        label: "Amp",
    },
    McpSource {
        path: "~/.config/coworker/mcp.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["openworker"],
        label: "OpenWorker",
    },
    McpSource {
        path: "~/.openhands/mcp.json",
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["openhands"],
        label: "OpenHands (legacy CLI)",
    },
    // VS Code's own server list, read by Copilot Chat and by extensions that do
    // not keep a list of their own.
    McpSource {
        path: "~/Library/Application Support/Code/User/mcp.json",
        format: McpFormat::Json,
        key: "servers",
        owners: &["vscode"],
        label: "VS Code",
    },
];

/// Servers stored in an application database rather than a config file.
pub const MCP_DB_SOURCES: &[McpDbSource] = &[McpDbSource {
    path: "~/Library/Application Support/CherryStudio/Data/cherrystudio.sqlite",
    table: "mcp_server",
    owners: &["cherry"],
    label: "Cherry Studio",
}];

pub const SKILL_SOURCES: &[SkillSource] = &[
    // Claude Code's own directory, also loaded by tools with Claude compatibility:
    // OpenCode, Crush, Goose, Amp, Unsloth and the Freebuff CLI read it directly.
    SkillSource {
        path: "~/.claude/skills",
        owners: &["claude"],
        label: "Claude Code",
    },
    // The de-facto shared hub. Most tools read it without any extra setting;
    // Oh-My-Pi deliberately does not read another agent's home skills directory.
    SkillSource {
        path: "~/.agents/skills",
        owners: &[],
        label: "Shared .agents",
    },
    // CommandCode loads the shared hub and this directory, so either can hold a
    // user skill; this one names a skill as CommandCode's own.
    SkillSource {
        path: "~/.commandcode/skills",
        owners: &["commandcode"],
        label: "Command Code",
    },
    SkillSource {
        path: "~/.codex/skills",
        owners: &["codex"],
        label: "Codex",
    },
    SkillSource {
        path: "~/.config/opencode/skills",
        owners: &["opencode"],
        label: "OpenCode",
    },
    SkillSource {
        path: "~/Library/Application Support/zot/skills",
        owners: &["zot"],
        label: "Zot",
    },
    SkillSource {
        path: "~/.kilocode/skills",
        owners: &["kilo"],
        label: "Kilo (legacy)",
    },
    SkillSource {
        path: "~/.kilo/skills",
        owners: &["kilo"],
        label: "Kilo",
    },
    SkillSource {
        path: "~/.gemini/skills",
        owners: &["gemini"],
        label: "Gemini CLI",
    },
    SkillSource {
        path: "~/.vibe/skills",
        owners: &["vibe"],
        label: "Mistral Vibe",
    },
    SkillSource {
        path: "~/.zcode/skills",
        owners: &["zcode"],
        label: "ZCode",
    },
    SkillSource {
        path: "~/.copilot/skills",
        owners: &["copilot"],
        label: "Copilot CLI",
    },
    SkillSource {
        path: "~/.factory/skills",
        owners: &["factory"],
        label: "Factory Droid",
    },
    SkillSource {
        path: "~/.agent/skills",
        owners: &["antigravity"],
        label: "Antigravity",
    },
    SkillSource {
        path: "~/.config/crush/skills",
        owners: &["crush"],
        label: "Crush",
    },
    SkillSource {
        path: "~/.kimi/skills",
        owners: &["kimi"],
        label: "Kimi",
    },
    SkillSource {
        path: "~/.cursor/skills",
        owners: &["cursor"],
        label: "Cursor",
    },
    SkillSource {
        path: "~/.omp/agent/skills",
        owners: &["omp"],
        label: "Oh-My-Pi",
    },
    SkillSource {
        path: "~/.pi/agent/skills",
        owners: &["pi"],
        label: "Pi",
    },
    SkillSource {
        path: "~/.config/amp/skills",
        owners: &["amp"],
        label: "Amp",
    },
    SkillSource {
        path: "~/.config/agents/skills",
        owners: &[],
        label: "Shared .config/agents",
    },
    SkillSource {
        path: "~/.qwen/skills",
        owners: &["qwen"],
        label: "Qwen Code",
    },
    SkillSource {
        path: "~/.config/poolside/skills",
        owners: &["poolside"],
        label: "Poolside",
    },
    // The Codex-derived CLI keeps its skills inside its own state directory.
    SkillSource {
        path: "~/.augure/skills",
        owners: &["augure-cli"],
        label: "Augure CLI",
    },
    SkillSource {
        path: "~/.hermes/skills",
        owners: &["hermes"],
        label: "Hermes Agent",
    },
    SkillSource {
        path: "~/.openhands/skills",
        owners: &["openhands"],
        label: "OpenHands",
    },
    SkillSource {
        path: "~/.config/coworker/skills",
        owners: &["openworker"],
        label: "OpenWorker",
    },
    SkillSource {
        path: "~/.jan/skills",
        owners: &["jan"],
        label: "Jan",
    },
    SkillSource {
        path: "~/.smallcode/skills",
        owners: &["smallcode"],
        label: "Smallcode",
    },
    SkillSource {
        path: "~/.config/smallcode/skills",
        owners: &["smallcode"],
        label: "Smallcode",
    },
    SkillSource {
        path: "~/.kimi-code/skills",
        owners: &["kimi"],
        label: "Kimi",
    },
    SkillSource {
        path: "~/.kiro/skills",
        owners: &["kiro"],
        label: "Kiro",
    },
    SkillSource {
        path: "~/.cline/skills",
        owners: &["cline"],
        label: "Cline",
    },
    SkillSource {
        path: "~/.roo/skills",
        owners: &["roocode"],
        label: "Roo Code",
    },
    SkillSource {
        path: "~/.augment/skills",
        owners: &["augment"],
        label: "Augment",
    },
    SkillSource {
        path: "~/.qoder/skills",
        owners: &["qoder"],
        label: "Qoder",
    },
    SkillSource {
        path: "~/.trae/skills",
        owners: &["trae"],
        label: "Trae",
    },
    SkillSource {
        path: "~/.goose/skills",
        owners: &["goose"],
        label: "Goose (legacy dir)",
    },
    SkillSource {
        path: "~/.zencoder/skills",
        owners: &["zencoder"],
        label: "Zencoder (legacy dir)",
    },
    // Cherry Studio's agent runtime keeps its skill library inside the app data
    // directory; ~/.agents/skills links back into these real folders.
    SkillSource {
        path: "~/Library/Application Support/CherryStudio/Data/Agents/.claude/skills",
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    // The same directory on Linux. The app's own `Data/Skills` is the library it
    // mirrors into here, so declaring both would report every skill as a
    // duplicated copy of itself; this is the one the agent runtime loads.
    //
    // Unverified on macOS: whether the app keeps the same library/mirror pair in
    // `Library/Application Support/CherryStudio/Data` there, and whether the two
    // trees hold identical bytes. Until that is checked on a Mac, the path above
    // is the only Cherry source on either platform.
    SkillSource {
        path: "~/.config/CherryStudio/Data/Agents/.claude/skills",
        owners: &["cherry"],
        label: "Cherry Studio",
    },
];

/// Agents that load a file they do not own. The file belongs to one vendor (or
/// to no one, for the shared conventions), but these tools read it too, and what
/// they read is reported as shared rather than as their own configuration.
///
/// A table rather than a match so both sides can be checked: every path against
/// the declared sources, every reader against the registry. A path that matches
/// nothing attaches no readers, and nothing reports it.
const SHARED_READERS: &[(&str, &[&str])] = &[
    // The Agent Skills convention: read by most tools without any setting.
    (
        "~/.agents/skills",
        &[
            "codex",
            "commandcode",
            "cursor",
            "gemini",
            "antigravity",
            "kilo",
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
        ],
    ),
    ("~/.agent/skills", &["factory", "omp"]),
    ("~/.config/agents/skills", &["amp", "crush", "kimi"]),
    // MCP is rarely cross-read: the ChatGPT app shares Codex's, and
    // Freebuff/ZCode read the shared file. Oh-My-Pi is deliberately not a
    // reader here: since 19.3.0 it imports only project-level Claude, Codex and
    // OpenCode MCP config, never another tool's home-directory file.
    ("~/.codex/config.toml", &["chatgpt"]),
    (
        "~/.agents/mcp.json",
        &[
            "codex",
            "cursor",
            "gemini",
            "antigravity",
            "freebuff-cli",
            "zcode",
        ],
    ),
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
const DISCONTINUED: &[&str] = &["continue", "gemini", "roocode"];

pub fn discontinued(id: &str) -> bool {
    DISCONTINUED.contains(&id)
}

pub fn agent(id: &str) -> Option<&'static AgentDef> {
    AGENTS.iter().find(|a| a.id == id)
}

/// Agents View reports its own harness names, which do not always equal a
/// registry id. These are labels for the same harness already in the registry;
/// a name not listed here stays unmapped rather than being guessed onto an
/// unrelated agent, because a wrong attribution is worse than a dash.
pub const USAGE_ALIASES: &[(&str, &str)] = &[
    ("kilo-legacy", "kilo"),
    ("open-code-review", "opencode"),
    ("augure-code", "augure-cli"),
    // Agents View's `freebuff` is the CLI; `freebuff` here is the desktop app.
    ("freebuff", "freebuff-cli"),
    ("freebuff-desktop", "freebuff"),
];

/// Resolve an Agents View agent name to the id of the registry row that should
/// carry its usage. An alias wins over a registry id of the same name, so a
/// shadowing alias must be declared on purpose; `USAGE_ALIASES` has exactly one.
pub fn usage_agent_id(name: &str) -> Option<&'static str> {
    USAGE_ALIASES
        .iter()
        .find(|(from, _)| *from == name)
        .map(|(_, to)| *to)
        .or_else(|| agent(name).map(|def| def.id))
}

/// Vendors whose CLI can own an MCP verb, used before native editing is chosen.
///
/// A table rather than a match so the ids can be held to `AGENTS`: a key that
/// names no agent delegates nothing, silently. The value is the binary to run,
/// which need not equal the id.
const VENDOR_MCP_CLI: &[(&str, &str)] = &[
    ("claude", "claude"),
    ("codex", "codex"),
    ("gemini", "gemini"),
    ("copilot", "copilot"),
    ("opencode", "opencode"),
];

pub fn vendor_mcp_cli(id: &str) -> Option<&'static str> {
    VENDOR_MCP_CLI
        .iter()
        .find(|(agent_id, _)| *agent_id == id)
        .map(|(_, cli)| *cli)
}

#[cfg(test)]
mod tests {
    use super::{agent, desktop_roots, usage_agent_id, AGENTS, SKILL_SOURCES, USAGE_ALIASES};
    use crate::paths;

    /// The symlink-place rule decides whether a link points inside the agent's
    /// own configuration by testing its target against that agent's roots. A
    /// skill source the roots omit would make every link inside it look outside,
    /// so the roots must cover what the scanner reads for the agent.
    #[test]
    fn every_skill_source_sits_under_an_owner_root() {
        let mut outside = Vec::new();
        for source in SKILL_SOURCES {
            let path = paths::expand(source.path);
            for owner in source.owners {
                let Some(def) = agent(owner) else {
                    outside.push(format!("{} names unknown agent `{owner}`", source.path));
                    continue;
                };
                let roots: Vec<std::path::PathBuf> = def
                    .roots
                    .iter()
                    .copied()
                    .chain(desktop_roots(owner).iter().copied())
                    .map(paths::root)
                    .collect();
                if !roots.iter().any(|root| path.starts_with(root)) {
                    outside.push(format!(
                        "`{owner}` scans {}, which is outside {:?}",
                        source.path,
                        roots
                            .iter()
                            .map(|root| paths::display(root))
                            .collect::<Vec<_>>()
                    ));
                }
            }
        }
        assert!(
            outside.is_empty(),
            "a skill source must sit under a declared root of its owner:\n{}",
            outside.join("\n")
        );
    }

    #[test]
    fn usage_names_resolve_to_registry_rows() {
        assert_eq!(usage_agent_id("codex"), Some("codex"));
        assert_eq!(usage_agent_id("kilo-legacy"), Some("kilo"));
        assert_eq!(usage_agent_id("augure-code"), Some("augure-cli"));
        assert_eq!(usage_agent_id("augure-desktop"), Some("augure-desktop"));
        assert_eq!(usage_agent_id("freebuff-desktop"), Some("freebuff"));
    }

    /// Augure's CLI and desktop app are different engines and different config
    /// trees, so one row cannot describe both: the CLI keeps a binary and the
    /// Codex-style state, the app keeps a bundle and its Application Support
    /// data, and neither inherits the other's surface.
    /// Zot keeps everything in one state directory, so its MCP list and skills
    /// are declared there rather than under a dot-directory in `$HOME`.
    #[test]
    fn zot_declares_its_state_directory_sources() {
        let def = agent("zot").expect("zot is a registry agent");
        assert_eq!(def.roots, &["Library/Application Support/zot"]);

        let mcp = super::MCP_SOURCES
            .iter()
            .find(|source| source.owners == ["zot"])
            .expect("Zot declares an MCP source");
        assert!(mcp.path.ends_with("zot/mcp.json"));

        let skills = super::SKILL_SOURCES
            .iter()
            .find(|source| source.owners == ["zot"])
            .expect("Zot declares a skill source");
        assert!(skills.path.ends_with("zot/skills"));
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

    #[test]
    fn augure_is_two_agents_with_their_own_surfaces() {
        let cli = agent("augure-cli").expect("the CLI is a registry agent");
        assert!(cli.bins.contains(&"augure"));
        assert!(cli.roots.contains(&".augure"));
        assert!(cli.app.is_empty(), "the CLI declares no desktop bundle");

        let desktop = agent("augure-desktop").expect("the desktop app is a registry agent");
        assert_eq!(desktop.app, "Augure");
        assert!(desktop.bins.is_empty(), "the app is not a CLI surface");
        assert!(!desktop.roots.contains(&".augure"));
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
        let shadowing: Vec<&str> = USAGE_ALIASES
            .iter()
            .filter(|(from, _)| agent(from).is_some())
            .map(|(from, _)| *from)
            .collect();
        assert_eq!(shadowing, vec!["freebuff"]);
    }

    #[test]
    fn every_alias_points_at_a_real_agent() {
        for (from, to) in USAGE_ALIASES {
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
        let lists = super::MCP_SOURCES
            .iter()
            .map(|source| source.owners)
            .chain(super::MCP_DB_SOURCES.iter().map(|source| source.owners))
            .chain(super::SKILL_SOURCES.iter().map(|source| source.owners))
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
        for agent in AGENTS.iter().filter(|agent| !agent.linux_app.is_empty()) {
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
        for (id, _) in super::DESKTOP_ROOTS {
            assert!(
                agent(id).is_some(),
                "desktop_roots names unknown agent id {id:?}"
            );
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
        for id in super::DISCONTINUED {
            assert!(
                agent(id).is_some(),
                "discontinued names unknown agent id {id:?}"
            );
        }
    }

    #[test]
    fn every_shared_reader_path_is_a_declared_source() {
        let declared: Vec<&str> = super::MCP_SOURCES
            .iter()
            .map(|source| source.path)
            .chain(super::MCP_DB_SOURCES.iter().map(|source| source.path))
            .chain(super::SKILL_SOURCES.iter().map(|source| source.path))
            .collect();

        for (path, _) in super::SHARED_READERS {
            assert!(
                declared.contains(path),
                "shared_readers names {path:?}, which no MCP or skill source declares"
            );
        }
    }

    #[test]
    fn every_vendor_cli_names_a_registry_agent() {
        // The key typo is the silent one: no row means the verb is edited
        // natively instead of delegated. A wrong binary name fails loudly the
        // first time it runs, so it is deliberately not asserted here — holding
        // it to `bins` would tie delegation to PATH detection.
        for (id, _) in super::VENDOR_MCP_CLI {
            assert!(
                agent(id).is_some(),
                "vendor_mcp_cli names unknown agent id {id:?}"
            );
        }
    }

    #[test]
    fn unknown_harnesses_stay_unmapped() {
        assert_eq!(usage_agent_id("vscode-copilot"), None);
        assert_eq!(usage_agent_id("deepseek-harness"), None);
    }
}
