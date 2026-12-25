//! MCP sources: the files an agent declares its servers in, and the application
//! databases that hold them instead.

use super::{McpBundleSource, McpDbKind, McpDbSource, McpFormat, McpSource, ScanPath};
use crate::platform::{common, linux, macos, unix, windows};

/// A global switch that turns every MCP server an agent declares off at once.
///
/// `layers` lists the vendor's user-config files from strongest to weakest; the
/// first layer that declares `key` decides, and when none does
/// `default_enabled` applies. Project-level files are out of scope.
pub struct McpGate {
    pub agent: &'static str,
    pub key: &'static str,
    pub layers: &'static [ScanPath],
    pub default_enabled: bool,
}

pub const MCP_GATES: &[McpGate] = &[
    // gptme's `[mcp] enabled` defaults to false (`MCPConfig.enabled`). Its user
    // files merge local over main over runtime defaults, and an explicit value
    // in a stronger file wins.
    McpGate {
        agent: "gptme",
        key: "mcp.enabled",
        layers: &[
            unix("~/.config/gptme/config.local.toml"),
            unix("~/.config/gptme/config.toml"),
            unix("~/.config/gptme/config.runtime.toml"),
        ],
        default_enabled: false,
    },
];

pub const MCP_SOURCES: &[McpSource] = &[
    McpSource {
        path: common("~/.claude.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["claude"],
        label: "Claude Code",
    },
    // The ChatGPT desktop app, Codex CLI and Codex IDE extension share this file.
    McpSource {
        path: common("~/.codex/config.toml"),
        format: McpFormat::Toml,
        key: "mcp_servers",
        owners: &["codex"],
        label: "Codex",
    },
    McpSource {
        path: common("~/.cursor/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["cursor"],
        label: "Cursor",
    },
    // Freebuff CLI and ZCode read this shared file directly; the others use the
    // adjacent `skills/` convention only.
    McpSource {
        path: common("~/.agents/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &[],
        label: "Shared .agents",
    },
    // A different file from the one above: Warp's provider table gives the
    // dot-prefixed `.agents/.mcp.json` as the "Other agents" cross-tool
    // convention (the same shape as Warp's own `.warp/.mcp.json`), and no single
    // product owns it, so its rows are reported as shared.
    McpSource {
        path: common("~/.agents/.mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &[],
        label: "Shared .agents",
    },
    // OpenCode V2 groups its servers under `mcp.servers`, with `timeout` as a
    // sibling. A V1 file keeps them directly under `mcp`; that shape is not
    // read, and it is reported as an unrecognised shape rather than as zero.
    McpSource {
        path: common("~/.config/opencode/opencode.json"),
        format: McpFormat::Jsonc,
        key: "mcp.servers",
        owners: &["opencode"],
        label: "OpenCode",
    },
    McpSource {
        path: common("~/.config/opencode/opencode.jsonc"),
        format: McpFormat::Jsonc,
        key: "mcp.servers",
        owners: &["opencode"],
        label: "OpenCode",
    },
    // MiMoCode's config is OpenCode-shaped: servers sit under `mcp` as `local`
    // (array `command`, `environment`) or `remote` (`url`, `headers`). Its global
    // directory merges three file names, so each can carry servers. The directory
    // is home-relative on every platform for the same reason its skills are —
    // the resolver is xdg-basedir, which has no Windows branch.
    McpSource {
        path: common("~/.config/mimocode/config.json"),
        format: McpFormat::Json,
        key: "mcp",
        owners: &["mimocode"],
        label: "MiMoCode",
    },
    McpSource {
        path: common("~/.config/mimocode/mimocode.json"),
        format: McpFormat::Json,
        key: "mcp",
        owners: &["mimocode"],
        label: "MiMoCode",
    },
    McpSource {
        path: common("~/.config/mimocode/mimocode.jsonc"),
        format: McpFormat::Jsonc,
        key: "mcp",
        owners: &["mimocode"],
        label: "MiMoCode",
    },
    // Kilo's current CLI, VS Code and JetBrains clients all read these files.
    McpSource {
        path: macos("~/Library/Application Support/zot/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["zot"],
        label: "Zot",
    },
    McpSource {
        path: linux("~/.local/state/zot/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["zot"],
        label: "Zot",
    },
    McpSource {
        path: windows("AppData/Local/zot/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["zot"],
        label: "Zot",
    },
    McpSource {
        path: common("~/.config/kilo/kilo.jsonc"),
        format: McpFormat::Jsonc,
        key: "mcp",
        owners: &["kilo"],
        label: "Kilo",
    },
    McpSource {
        path: common("~/.config/kilo/kilo.json"),
        format: McpFormat::Jsonc,
        key: "mcp",
        owners: &["kilo"],
        label: "Kilo",
    },
    McpSource {
        path: common("~/.kilocode/cli/global/settings/mcp_settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kilo"],
        label: "Kilo (legacy CLI)",
    },
    // The VS Code extension keeps its own settings under the editor's global
    // storage, which is where its server list actually lives.
    McpSource {
        path: macos(
            "~/Library/Application Support/Code/User/globalStorage/kilocode.kilo-code/settings/mcp_settings.json",
        ),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kilo"],
        label: "Kilo Code (VS Code)",
    },
    McpSource {
        path: linux(
            "~/.config/Code/User/globalStorage/kilocode.kilo-code/settings/mcp_settings.json",
        ),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kilo"],
        label: "Kilo Code (VS Code)",
    },
    McpSource {
        path: windows(
            "AppData/Roaming/Code/User/globalStorage/kilocode.kilo-code/settings/mcp_settings.json",
        ),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kilo"],
        label: "Kilo Code (VS Code)",
    },
    // Antigravity (App, IDE and CLI) reads global MCP servers from this
    // profile, not from the legacy inline `mcpServers` in settings.json.
    McpSource {
        path: common("~/.gemini/config/mcp_config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["antigravity-cli"],
        label: "Antigravity CLI",
    },
    McpSource {
        path: common("~/.copilot/mcp-config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["copilot"],
        label: "GitHub Copilot",
    },
    McpSource {
        path: common("~/.kimi-code/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kimi"],
        label: "Kimi",
    },
    McpSource {
        path: common("~/.kimi/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kimi"],
        label: "Kimi (older layout)",
    },
    McpSource {
        path: common("~/.continue/config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["continue"],
        label: "Continue",
    },
    McpSource {
        path: common("~/.config/crush/crush.json"),
        format: McpFormat::Json,
        key: "mcp",
        owners: &["crush"],
        label: "Crush",
    },
    // Vibe writes `[[mcp_servers]]`, one self-naming table per server; the
    // TOML reader switches to array-of-tables for that shape.
    McpSource {
        path: common("~/.vibe/config.toml"),
        format: McpFormat::Toml,
        key: "mcp_servers",
        owners: &["vibe"],
        label: "Mistral Vibe",
    },
    McpSource {
        path: common("~/.factory/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["factory"],
        label: "Factory Droid",
    },
    McpSource {
        path: common("~/.zcode/cli/config.json"),
        format: McpFormat::Json,
        key: "mcp.servers",
        owners: &["zcode"],
        label: "ZCode",
    },
    McpSource {
        path: common("~/.qwen/settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["qwen"],
        label: "Qwen Code",
    },
    McpSource {
        path: common("~/.augment/settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["augment"],
        label: "Augment",
    },
    // Devin for Terminal and Devin Desktop, the renamed Windsurf, both keep
    // their user servers in this file, so both own it. The older
    // ~/.codeium/windsurf file is still imported on every platform.
    McpSource {
        path: unix("~/.config/devin/mcp_config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["devin", "windsurf"],
        label: "Devin · Windsurf",
    },
    McpSource {
        path: common("~/.codeium/windsurf/mcp_config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["windsurf"],
        label: "Windsurf (older layout)",
    },
    McpSource {
        path: windows("AppData/Roaming/devin/mcp_config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["devin", "windsurf"],
        label: "Devin · Windsurf",
    },
    McpSource {
        path: unix("~/.config/zed/settings.json"),
        format: McpFormat::Jsonc,
        key: "context_servers",
        owners: &["zed"],
        label: "Zed",
    },
    McpSource {
        path: windows("AppData/Roaming/Zed/settings.json"),
        format: McpFormat::Jsonc,
        key: "context_servers",
        owners: &["zed"],
        label: "Zed",
    },
    McpSource {
        path: common("~/.omp/agent/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["omp"],
        label: "Oh-My-Pi",
    },
    McpSource {
        path: common("~/.pi/agent/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["pi"],
        label: "Pi",
    },
    McpSource {
        path: common("~/.config/amp/settings.json"),
        format: McpFormat::Jsonc,
        key: "amp.mcpServers",
        owners: &["amp"],
        label: "Amp",
    },
    McpSource {
        path: unix("~/.config/coworker/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["openworker"],
        label: "OpenWorker",
    },
    McpSource {
        path: common("~/.openhands/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["openhands"],
        label: "OpenHands (legacy CLI)",
    },
    // VS Code's own server list, read by Copilot Chat and by extensions that do
    // not keep a list of their own.
    McpSource {
        path: macos("~/Library/Application Support/Code/User/mcp.json"),
        format: McpFormat::Json,
        key: "servers",
        owners: &["vscode"],
        label: "VS Code",
    },
    McpSource {
        path: linux("~/.config/Code/User/mcp.json"),
        format: McpFormat::Json,
        key: "servers",
        owners: &["vscode"],
        label: "VS Code",
    },
    McpSource {
        path: windows("AppData/Roaming/Code/User/mcp.json"),
        format: McpFormat::Json,
        key: "servers",
        owners: &["vscode"],
        label: "VS Code",
    },
    // Command Code keeps its servers in its own directory, with an inline form
    // in settings.json that this file wins over.
    McpSource {
        path: common("~/.commandcode/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["commandcode"],
        label: "Command Code",
    },
    // Junie CLI and the JetBrains plugin share one user file.
    McpSource {
        path: common("~/.junie/mcp/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["junie"],
        label: "Junie",
    },
    // CodeBuddy reads the first of these that exists; the plain name is the
    // deprecated spelling still found on older installs.
    McpSource {
        path: common("~/.codebuddy/.mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["codebuddy"],
        label: "CodeBuddy",
    },
    McpSource {
        path: common("~/.codebuddy/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["codebuddy"],
        label: "CodeBuddy (deprecated layout)",
    },
    // Jan writes servers into its platform data folder, keys `mcpServers`.
    McpSource {
        path: macos("~/Library/Application Support/Jan/data/mcp_config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["jan"],
        label: "Jan",
    },
    McpSource {
        path: linux("~/.local/share/Jan/data/mcp_config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["jan"],
        label: "Jan",
    },
    // Jan recommends its official Flatpak on Linux; its XDG data directory
    // moves under ~/.var/app.
    McpSource {
        path: linux("~/.var/app/ai.jan.Jan/data/Jan/data/mcp_config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["jan"],
        label: "Jan",
    },
    McpSource {
        path: windows("AppData/Roaming/Jan/data/mcp_config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["jan"],
        label: "Jan",
    },
    // Warp keeps MCP servers and skills in ~/.warp on every platform, unlike
    // its settings, which are platform data directories.
    McpSource {
        path: common("~/.warp/.mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["warp"],
        label: "Warp",
    },
    // Goose keeps built-in and platform extensions in the same `extensions`
    // map as MCP servers; the reader skips the types that are not MCP. Its
    // stdio entries spell the command `cmd`, the environment `envs` and a
    // remote endpoint `uri`. Windows nests the file one level deeper.
    McpSource {
        path: unix("~/.config/goose/config.yaml"),
        format: McpFormat::Yaml,
        key: "extensions",
        owners: &["goose"],
        label: "Goose",
    },
    McpSource {
        path: windows("AppData/Roaming/Block/goose/config/config.yaml"),
        format: McpFormat::Yaml,
        key: "extensions",
        owners: &["goose"],
        label: "Goose",
    },
    McpSource {
        path: unix("~/.hermes/config.yaml"),
        format: McpFormat::Yaml,
        key: "mcp_servers",
        owners: &["hermes"],
        label: "Hermes Agent",
    },
    // Continue writes a sequence, not a mapping; the legacy config.json stays
    // declared for installs that still carry one.
    McpSource {
        path: common("~/.continue/config.yaml"),
        format: McpFormat::YamlList,
        key: "mcpServers",
        owners: &["continue"],
        label: "Continue",
    },
    // Grok Build keeps its server list in the same file as its hooks and
    // compatibility settings, one `[mcp_servers.<name>]` table per server.
    McpSource {
        path: common("~/.grok/config.toml"),
        format: McpFormat::Toml,
        key: "mcp_servers",
        owners: &["grok"],
        label: "Grok Build",
    },
    // MiniMax Code keeps its servers beside its skills in the data directory.
    McpSource {
        path: common("~/.minimax/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["minimax"],
        label: "MiniMax Code",
    },
    // Tabnine's CLI settings hold the server map beside its other settings.
    McpSource {
        path: common("~/.tabnine/agent/settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["tabnine"],
        label: "Tabnine CLI",
    },
    McpSource {
        path: common("~/.rovodev/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["rovodev"],
        label: "Rovo Dev",
    },
    // AiderDesk's file is the server map itself, with no `mcpServers` wrapper.
    // The empty key starts the reader at the root, and it leaves the file
    // read-only, because no writer can upsert under no key.
    McpSource {
        path: common("~/.aider-desk/mcp-servers.json"),
        format: McpFormat::Json,
        key: "",
        owners: &["aider-desk"],
        label: "AiderDesk",
    },
    McpSource {
        path: common("~/.openinterpreter/config.toml"),
        format: McpFormat::Toml,
        key: "mcp_servers",
        owners: &["openinterpreter"],
        label: "Open Interpreter",
    },
    // gptme nests its `[[mcp.servers]]` tables under `[mcp]`. The TOML writer
    // does not follow a path, so its rows are read-only.
    McpSource {
        path: unix("~/.config/gptme/config.toml"),
        format: McpFormat::Toml,
        key: "mcp.servers",
        owners: &["gptme"],
        label: "gptme",
    },
    // OpenClaw writes JSON5, so comments and trailing commas are stripped
    // before parsing, and its servers sit under the nested `mcp.servers` key.
    McpSource {
        path: common("~/.openclaw/openclaw.json"),
        format: McpFormat::Jsonc,
        key: "mcp.servers",
        owners: &["openclaw"],
        label: "OpenClaw",
    },
    // Cline keeps its servers in the editor's extension storage (or the CLI's
    // own data dir), not in ~/.cline.
    McpSource {
        path: macos(
            "Library/Application Support/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json",
        ),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["cline"],
        label: "Cline (VS Code)",
    },
    McpSource {
        path: linux(
            "~/.config/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json",
        ),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["cline"],
        label: "Cline (VS Code)",
    },
    McpSource {
        path: windows(
            "AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json",
        ),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["cline"],
        label: "Cline (VS Code)",
    },
    McpSource {
        path: common("~/.cline/data/settings/cline_mcp_settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["cline"],
        label: "Cline CLI",
    },
    // Roo Code stores user servers in the VS Code extension's settings dir;
    // project servers live in .roo/mcp.json (out of scope).
    McpSource {
        path: macos(
            "Library/Application Support/Code/User/globalStorage/rooveterinaryinc.roo-cline/settings/mcp_settings.json",
        ),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["roocode"],
        label: "Roo Code (VS Code)",
    },
    McpSource {
        path: linux(
            "~/.config/Code/User/globalStorage/rooveterinaryinc.roo-cline/settings/mcp_settings.json",
        ),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["roocode"],
        label: "Roo Code (VS Code)",
    },
    McpSource {
        path: windows(
            "AppData/Roaming/Code/User/globalStorage/rooveterinaryinc.roo-cline/settings/mcp_settings.json",
        ),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["roocode"],
        label: "Roo Code (VS Code)",
    },
    McpSource {
        path: common("~/.qoder/settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["qoder"],
        label: "Qoder",
    },
    McpSource {
        path: common("~/.kiro/settings/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kiro"],
        label: "Kiro",
    },
    McpSource {
        path: common("~/.trae/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["trae"],
        label: "Trae",
    },
    McpSource {
        path: common("~/.zencoder/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["zencoder"],
        label: "Zencoder",
    },
    McpSource {
        path: common("~/.iflow/settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["iflow"],
        label: "iFlow",
    },
    // Hanzo Dev reads its own config and the Codex-derived CODE_HOME one.
    McpSource {
        path: common("~/.hanzo/config.toml"),
        format: McpFormat::Toml,
        key: "mcp_servers",
        owners: &["hanzo"],
        label: "Hanzo",
    },
    McpSource {
        path: common("~/.hanzo/dev/config.toml"),
        format: McpFormat::Toml,
        key: "mcp_servers",
        owners: &["hanzo"],
        label: "Hanzo",
    },
    McpSource {
        path: common("~/.code/config.toml"),
        format: McpFormat::Toml,
        key: "mcp_servers",
        owners: &["hanzo"],
        label: "Hanzo (CODE_HOME)",
    },
    // Jcode accepts the canonical `mcpServers` key and its historical `servers`.
    McpSource {
        path: common("~/.jcode/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["jcode"],
        label: "Jcode",
    },
    McpSource {
        path: unix("~/.config/smallcode/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["smallcode"],
        label: "Smallcode",
    },
    // Augure CLI is a Codex fork and keeps the same `[mcp_servers]` tables.
    McpSource {
        path: common("~/.augure/config.toml"),
        format: McpFormat::Toml,
        key: "mcp_servers",
        owners: &["augure-cli"],
        label: "Augure CLI",
    },
    // Augure Desktop runs a Hermes engine, whose servers are `mcp_servers:`.
    McpSource {
        path: macos("~/.augure-desktop/config.yaml"),
        format: McpFormat::Yaml,
        key: "mcp_servers",
        owners: &["augure-desktop"],
        label: "Augure Desktop",
    },
    // The Warp Agent CLI keeps its own file, separate from the app's.
    McpSource {
        path: common("~/.warp_cli/.mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["warp"],
        label: "Warp Agent CLI",
    },
    McpSource {
        path: unix("~/.config/muse/settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["muse"],
        label: "Muse",
    },
    // Forge's global config lives in its dot-directory; its README also names
    // ~/forge, which this registry does not declare.
    McpSource {
        path: common("~/.forge/.mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["forge"],
        label: "Forge",
    },
    // Nanocoder's global .mcp.json sits in its platform config directory.
    McpSource {
        path: linux("~/.config/nanocoder/.mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["nanocoder"],
        label: "Nanocoder",
    },
    McpSource {
        path: macos("Library/Preferences/nanocoder/.mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["nanocoder"],
        label: "Nanocoder",
    },
    McpSource {
        path: windows("AppData/nanocoder/.mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["nanocoder"],
        label: "Nanocoder",
    },
    // The legacy home-level file, lowest priority in CodeBuddy's chain.
    McpSource {
        path: common("~/.codebuddy.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["codebuddy"],
        label: "CodeBuddy (legacy)",
    },
    // The local overlay merges into config.toml by server name.
    McpSource {
        path: unix("~/.config/gptme/config.local.toml"),
        format: McpFormat::Toml,
        key: "mcp.servers",
        owners: &["gptme"],
        label: "gptme (local)",
    },
];

/// Servers stored in an application database rather than a config file.
pub const MCP_DB_SOURCES: &[McpDbSource] = &[
    McpDbSource {
        path: macos("~/Library/Application Support/CherryStudio/Data/cherrystudio.sqlite"),
        table: "mcp_server",
        kind: McpDbKind::Sqlite,
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    McpDbSource {
        path: linux("~/.config/CherryStudio/Data/cherrystudio.sqlite"),
        table: "mcp_server",
        kind: McpDbKind::Sqlite,
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    // The community Flatpak keeps its XDG directories under ~/.var/app.
    McpDbSource {
        path: linux(
            "~/.var/app/com.cherry_ai.CherryStudio/config/CherryStudio/Data/cherrystudio.sqlite",
        ),
        table: "mcp_server",
        kind: McpDbKind::Sqlite,
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    McpDbSource {
        path: windows("AppData/Roaming/CherryStudio/Data/cherrystudio.sqlite"),
        table: "mcp_server",
        kind: McpDbKind::Sqlite,
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    // Nod keeps its MCP connections in the PostgreSQL database of its local
    // profile: one `discovered_connections` row per account, with `paths`
    // entries of `kind: "mcp"` holding the endpoint. The app's own server reads
    // the table, so this row is read-only. No profile is created here; the
    // reader queries the running server and starts nothing.
    //
    // Nod has one local profile, always named `local`; the id under
    // `~/.nod-desktop` names its private VM, not a second profile. A desktop app
    // connected to a self-hosted server keeps only the server address and an
    // encrypted token, and the connections stay on that server, so there is no
    // second local profile to declare. On Linux the app is a Flatpak, so the
    // profile sits under the sandbox path, not `~/.config`.
    McpDbSource {
        path: macos("~/Library/Application Support/nod/profiles/local/database/data"),
        table: "discovered_connections",
        kind: McpDbKind::Postgres,
        owners: &["nod"],
        label: "Nod",
    },
    McpDbSource {
        path: linux("~/.var/app/io.n8n.Nod/config/nod/profiles/local/database/data"),
        table: "discovered_connections",
        kind: McpDbKind::Postgres,
        owners: &["nod"],
        label: "Nod",
    },
    McpDbSource {
        path: windows("AppData/Roaming/nod/profiles/local/database/data"),
        table: "discovered_connections",
        kind: McpDbKind::Postgres,
        owners: &["nod"],
        label: "Nod",
    },
];

/// Servers an application installs as bundles, in a wrapper file rather than a
/// plain server map. `configKey` names the server; the app's orchestrator runs
/// it, so the row has no command or endpoint and cannot be toggled here.
pub const MCP_BUNDLE_SOURCES: &[McpBundleSource] = &[McpBundleSource {
    path: unix("~/.freebuff/mcp.json"),
    owners: &["freebuff"],
    label: "Freebuff Desktop",
}];

/// A store a vendor keeps its MCP servers in that this product cannot read: an
/// encrypted app database, never opened. The agent's MCP count is unknown, not
/// zero. The path is evidence for a probe where it is known; nothing reads it,
/// and the count is unknown on every platform even where the path is not.
pub struct OpaqueMcpSource {
    pub agent: &'static str,
    pub path: crate::platform::ScanPath,
    pub reason: &'static str,
}

pub const OPAQUE_MCP_SOURCES: &[OpaqueMcpSource] = &[
    // Raycast keeps MCP servers in SEE-encrypted SQLite under its support
    // directory (the Keychain holds the key). Only the macOS path is
    // verified; Raycast for Windows exists, so its count is unknown too.
    OpaqueMcpSource {
        agent: "raycast",
        path: macos("Library/Application Support/com.raycast.macos/main.db"),
        reason: "Raycast keeps MCP servers in an encrypted database Agent Toolbox does not read",
    },
];
