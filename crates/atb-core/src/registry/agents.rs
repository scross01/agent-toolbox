//! One agent product: identity, detection signals, and the agent-scoped
//! metadata that used to live in parallel side tables.

use super::{
    HookFormat, HookSource, McpFormat, McpSource, PluginFormat, PluginSource, ProviderFormat,
    ProviderSource, SkillSource,
};
use crate::model::{AgentKind, AgentRole, HostFormat, HostSource};

/// The role list for a row that calls model providers directly and runs no
/// other agent harness.
pub const HARNESS_ONLY: &[AgentRole] = &[AgentRole::Harness];
/// The role list for a row that calls model providers and runs other harnesses.
pub const BOTH: &[AgentRole] = &[AgentRole::Harness, AgentRole::Orchestrator];
use crate::platform::{ScanPath, common, linux, macos, unix, windows};

#[derive(Clone)]
pub struct Harness {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: AgentKind,
    /// Executable names to resolve on `$PATH` and in Homebrew's `bin`, or the
    /// path a vendor installs its binary at (`~/…`).
    pub bins: &'static [&'static str],
    /// Configuration directories, each tagged with the platforms it exists on;
    /// a scan resolves only the ones for the machine it runs on.
    pub roots: &'static [ScanPath],
    /// macOS application bundle name, without `.app`.
    pub app: &'static str,
    /// The `Name=` of the verified Linux desktop entry that launches the app,
    /// empty when none. Linux has no application bundle, so this is the desktop
    /// surface's install signal there; see `desktop::Catalog`.
    pub linux_app: &'static str,
    /// Product retired by its vendor; reported only while config exists.
    pub discontinued: bool,
    /// Roles this row holds: a harness, an orchestrator, or both.
    pub roles: &'static [AgentRole],
    /// Hosted agent harnesses this row can run (vendor docs), registry ids.
    pub hosts: &'static [&'static str],
    /// Built-in readers that turn local evidence into configured hosts.
    pub host_sources: &'static [HostSource],
    /// Desktop-app data roots that prove install / hold readable data.
    pub desktop_roots: &'static [ScanPath],
    /// A real `mcp` subcommand to delegate to, when the vendor ships one.
    pub vendor_mcp_cli: Option<&'static str>,
    /// Agents View session names that resolve to this row.
    pub usage_aliases: &'static [(&'static str, &'static str)],
    /// Sources this harness owns exclusively. Shared/cross-tool sources live
    /// in `shared_sources.rs`, not here.
    pub mcp_owned: &'static [McpSource],
    pub skill_owned: &'static [SkillSource],
    pub provider_owned: &'static [ProviderSource],
    pub plugin_owned: &'static [PluginSource],
    pub hook_owned: &'static [HookSource],
}

pub const HARNESSES: &[Harness] = &[
    Harness {
        id: "claude",
        name: "Claude Code",
        kind: AgentKind::Cli,
        bins: &["claude"],
        roots: &[common(".claude")],
        app: "Claude",
        // The Linux beta package ships `com.anthropic.Claude.desktop` with
        // `Name=Claude`; the entry is the Linux desktop install signal.
        linux_app: "Claude",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // Claude Code reads ~/.claude.json; the Claude app keeps its own
        // config in these platform-specific directories.
        desktop_roots: &[
            macos("Library/Application Support/Claude"),
            windows("AppData/Roaming/Claude"),
            linux(".config/Claude"),
        ],
        vendor_mcp_cli: Some("claude"),
        usage_aliases: &[],
        mcp_owned: &[
            McpSource {
                path: common("~/.claude.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["claude"],
                label: "Claude Code",
            },
            // Claude Desktop's own file is separate from Claude Code's
            // ~/.claude.json and lives in the app's data directory.
            McpSource {
                path: macos("~/Library/Application Support/Claude/claude_desktop_config.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["claude"],
                label: "Claude Desktop",
            },
            McpSource {
                path: windows("AppData/Roaming/Claude/claude_desktop_config.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["claude"],
                label: "Claude Desktop",
            },
            McpSource {
                path: linux("~/.config/Claude/claude_desktop_config.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["claude"],
                label: "Claude Desktop",
            },
        ],
        skill_owned: &[
            // Claude Code's own directory, also loaded by tools with Claude compatibility:
            // OpenCode, Crush, Goose, Amp, Unsloth and the Freebuff CLI read it directly.
            SkillSource {
                path: common("~/.claude/skills"),
                owners: &["claude"],
                label: "Claude Code",
            },
        ],
        provider_owned: &[
            // Claude Code: an Anthropic sign-in in ~/.claude.json, an optional
            // endpoint or credential in settings.json's env.
            ProviderSource {
                path: common("~/.claude.json"),
                format: ProviderFormat::ClaudeOAuth,
                agent: "claude",
                auth_path: None,
                label: "Claude Code",
            },
            ProviderSource {
                path: common("~/.claude/settings.json"),
                format: ProviderFormat::ClaudeSettings,
                agent: "claude",
                auth_path: None,
                label: "Claude Code",
            },
        ],
        plugin_owned: &[
            // Claude Code enables plugins from its settings map; the marketplace
            // directories only cache them.
            PluginSource {
                path: common("~/.claude/settings.json"),
                format: PluginFormat::JsonMap,
                keys: &["enabledPlugins"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["claude"],
                label: "Claude Code",
            },
        ],
        hook_owned: &[HookSource {
            path: common("~/.claude/settings.json"),
            format: HookFormat::JsonNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["claude"],
            label: "Claude Code",
        }],
    },
    Harness {
        id: "codex",
        name: "Codex",
        kind: AgentKind::Cli,
        bins: &["codex"],
        roots: &[common(".codex")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: Some("codex"),
        usage_aliases: &[],
        mcp_owned: &[
            // The ChatGPT desktop app, Codex CLI and Codex IDE extension share this file.
            McpSource {
                path: common("~/.codex/config.toml"),
                format: McpFormat::Toml,
                key: "mcp_servers",
                owners: &["codex"],
                label: "Codex",
            },
        ],
        skill_owned: &[
            // Codex still scans this deprecated user location (`$CODEX_HOME/skills`,
            // `~/.codex/skills` by default) for backward compatibility, and its bundled
            // skill-installer installs here even though the docs now point at
            // `~/.agents/skills`. Legacy, not phantom: a skill here does load.
            SkillSource {
                path: common("~/.codex/skills"),
                owners: &["codex"],
                label: "Codex",
            },
        ],
        provider_owned: &[
            // Codex and Augure CLI share the Codex TOML shape; Augure's auth command
            // replaces the OpenAI sign-in, so its built-in row comes from its table.
            ProviderSource {
                path: common("~/.codex/config.toml"),
                format: ProviderFormat::CodexToml,
                agent: "codex",
                auth_path: Some(common("~/.codex/auth.json")),
                label: "Codex",
            },
        ],
        plugin_owned: &[
            // Codex declares one TOML table per plugin, keyed name@marketplace.
            PluginSource {
                path: common("~/.codex/config.toml"),
                format: PluginFormat::TomlTable,
                keys: &["plugins"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["codex"],
                label: "Codex",
            },
        ],
        hook_owned: &[
            HookSource {
                path: common("~/.codex/hooks.json"),
                format: HookFormat::JsonNested,
                keys: &["hooks"],
                ignore: &[],
                owners: &["codex"],
                label: "Codex",
            },
            // Inline [hooks] in config.toml uses the same event schema. Codex also
            // writes `[hooks.state]` trust records there, which are not events.
            HookSource {
                path: common("~/.codex/config.toml"),
                format: HookFormat::TomlNested,
                keys: &["hooks"],
                ignore: &["state"],
                owners: &["codex"],
                label: "Codex",
            },
        ],
    },
    Harness {
        id: "opencode",
        name: "OpenCode",
        kind: AgentKind::Cli,
        // Its installer drops the binary in its own directory rather than a bin
        // directory on `$PATH`, so the path is declared, never guessed.
        bins: &["opencode", "~/.opencode/bin/opencode"],
        // OpenCode resolves XDG paths on every platform, so its data directory is
        // %USERPROFILE%\\.local\\share\\opencode on Windows too.
        roots: &[common(".config/opencode"), common(".local/share/opencode")],
        // The desktop app runs the same engine and reads ~/.config/opencode, so
        // it is a second surface of this row rather than a separate agent.
        app: "OpenCode",
        // The Linux desktop build is an AppImage, exported by appimaged as
        // `OpenCode`. It keeps no configuration of its own — its app-support
        // directory holds window state, drafts and onboarding — so it declares
        // no desktop root.
        linux_app: "OpenCode",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[("open-code-review", "opencode")],
        mcp_owned: &[
            // V1 keeps servers directly under `mcp`; V2 nests them under
            // `mcp.servers`, with `timeout` as a sibling. V2 still accepts V1
            // files and mixed `mcp` members, so the reader handles both shapes.
            McpSource {
                path: common("~/.config/opencode/opencode.json"),
                format: McpFormat::Jsonc,
                key: "mcp",
                owners: &["opencode"],
                label: "OpenCode",
            },
            McpSource {
                path: common("~/.config/opencode/opencode.jsonc"),
                format: McpFormat::Jsonc,
                key: "mcp",
                owners: &["opencode"],
                label: "OpenCode",
            },
        ],
        skill_owned: &[SkillSource {
            path: common("~/.config/opencode/skills"),
            owners: &["opencode"],
            label: "OpenCode",
        }],
        provider_owned: &[
            // OpenCode and its forks keep the same provider map. OpenCode's own
            // sign-ins live in its XDG data directory; the forks' stores are not
            // declared, so only their declared providers are read.
            ProviderSource {
                path: common("~/.config/opencode/opencode.json"),
                format: ProviderFormat::OpenCodeJson,
                agent: "opencode",
                auth_path: Some(unix("~/.local/share/opencode/auth.json")),
                label: "OpenCode",
            },
            ProviderSource {
                path: common("~/.config/opencode/opencode.jsonc"),
                format: ProviderFormat::OpenCodeJson,
                agent: "opencode",
                auth_path: Some(unix("~/.local/share/opencode/auth.json")),
                label: "OpenCode",
            },
        ],
        plugin_owned: &[
            // OpenCode's config key has been both spellings; read both arrays.
            PluginSource {
                path: common("~/.config/opencode/opencode.json"),
                format: PluginFormat::JsonArray,
                keys: &["plugin", "plugins"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["opencode"],
                label: "OpenCode",
            },
            PluginSource {
                path: common("~/.config/opencode/opencode.jsonc"),
                format: PluginFormat::JsonArray,
                keys: &["plugin", "plugins"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["opencode"],
                label: "OpenCode",
            },
            // .../plugins/ is discovered automatically by OpenCode.
            PluginSource {
                path: common("~/.config/opencode/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["opencode"],
                label: "OpenCode",
            },
        ],
        hook_owned: &[],
    },
    Harness {
        id: "zot",
        name: "Zot",
        kind: AgentKind::Cli,
        bins: &["zot"],
        // Zot's state directory is `$ZOT_HOME`: Application Support on macOS,
        // `.local/state/zot` on Linux and `%LOCALAPPDATA%\zot` on Windows.
        roots: &[
            macos("Library/Application Support/zot"),
            linux(".local/state/zot"),
            windows("AppData/Local/zot"),
        ],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[
            SkillSource {
                path: macos("~/Library/Application Support/zot/skills"),
                owners: &["zot"],
                label: "Zot",
            },
            SkillSource {
                path: linux("~/.local/state/zot/skills"),
                owners: &["zot"],
                label: "Zot",
            },
            SkillSource {
                path: windows("AppData/Local/zot/skills"),
                owners: &["zot"],
                label: "Zot",
            },
        ],
        provider_owned: &[
            // Zot (macOS data dir; its Linux location is not declared in the
            // registry roots either), Zencoder and OpenClaw write Pi's shape.
            ProviderSource {
                path: macos("~/Library/Application Support/zot/models.json"),
                format: ProviderFormat::PiModels,
                agent: "zot",
                auth_path: Some(macos("~/Library/Application Support/zot/auth.json")),
                label: "Zot",
            },
            ProviderSource {
                path: linux(".local/state/zot/models.json"),
                format: ProviderFormat::PiModels,
                agent: "zot",
                auth_path: Some(linux(".local/state/zot/auth.json")),
                label: "Zot",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "kilo",
        name: "Kilo",
        kind: AgentKind::Cli,
        bins: &["kilo"],
        // The live config is under ~/.config/kilo; ~/.kilocode and ~/.kilo are
        // left from older installs and still hold skills, so all three are
        // Kilo's own.
        roots: &[common(".config/kilo"), common(".kilocode"), common(".kilo")],
        app: "Kilo",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[macos("Library/Application Support/Kilo Desktop")],
        vendor_mcp_cli: None,
        usage_aliases: &[("kilo-legacy", "kilo")],
        mcp_owned: &[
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
        ],
        skill_owned: &[
            SkillSource {
                path: common("~/.kilocode/skills"),
                owners: &["kilo"],
                label: "Kilo (legacy)",
            },
            SkillSource {
                path: common("~/.kilo/skills"),
                owners: &["kilo"],
                label: "Kilo",
            },
        ],
        provider_owned: &[
            ProviderSource {
                path: common("~/.config/kilo/kilo.json"),
                format: ProviderFormat::OpenCodeJson,
                agent: "kilo",
                auth_path: Some(unix("~/.local/share/kilo/auth.json")),
                label: "Kilo",
            },
            ProviderSource {
                path: common("~/.config/kilo/kilo.jsonc"),
                format: ProviderFormat::OpenCodeJson,
                agent: "kilo",
                auth_path: Some(unix("~/.local/share/kilo/auth.json")),
                label: "Kilo",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "crush",
        name: "Charm Crush",
        kind: AgentKind::Cli,
        bins: &["crush"],
        // Config lives under ~/.config/crush on every platform, Windows included
        // (%USERPROFILE%\.config\crush); its data directory is
        // %LOCALAPPDATA%\crush there. ~/.crush holds the rest.
        roots: &[
            common(".crush"),
            common(".config/crush"),
            windows("AppData/Local/crush"),
        ],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.config/crush/crush.json"),
            format: McpFormat::Json,
            key: "mcp",
            owners: &["crush"],
            label: "Crush",
        }],
        skill_owned: &[
            // Crush reads ~/.config/crush/skills on every platform and, on Windows,
            // %LOCALAPPDATA%\crush\skills as well.
            SkillSource {
                path: common("~/.config/crush/skills"),
                owners: &["crush"],
                label: "Crush",
            },
            SkillSource {
                path: windows("AppData/Local/crush/skills"),
                owners: &["crush"],
                label: "Crush",
            },
        ],
        provider_owned: &[
            // Crush's legacy JSON config (the current crushrc is a shell script,
            // which is executable configuration and never parsed as data).
            ProviderSource {
                path: common("~/.config/crush/crush.json"),
                format: ProviderFormat::KimiJson,
                agent: "crush",
                auth_path: None,
                label: "Charm Crush",
            },
            // Crush keeps no provider table; its session database records the
            // provider and model each message ran against.
            ProviderSource {
                path: common("~/.crush/crush.db"),
                format: ProviderFormat::CrushDb,
                agent: "crush",
                auth_path: None,
                label: "Charm Crush",
            },
            // Crush's main config lives in its data directory, beside the session
            // database above; its Hyper sign-in is declared there too.
            ProviderSource {
                path: unix("~/.local/share/crush/crush.json"),
                format: ProviderFormat::CrushJson,
                agent: "crush",
                auth_path: None,
                label: "Charm Crush",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "vibe",
        name: "Mistral Vibe",
        kind: AgentKind::Cli,
        bins: &["vibe"],
        roots: &[common(".vibe")],
        // Vibe Desktop (Electron, macOS/Windows/Linux) shares ~/.vibe with the
        // CLI; its macOS bundle is `Vibe.app` and its Linux entry is
        // `Name=Vibe`. Its own Electron settings are not in config.toml and
        // are never parsed; the verified macOS and Linux settings folders are
        // declared as desktop roots below (Windows has no verified path).
        app: "Vibe",
        linux_app: "Vibe",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[
            macos("Library/Application Support/le-chat-desktop"),
            linux(".config/le-chat-desktop"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // Vibe writes `[[mcp_servers]]`, one self-naming table per server; the
            // TOML reader switches to array-of-tables for that shape.
            McpSource {
                path: common("~/.vibe/config.toml"),
                format: McpFormat::Toml,
                key: "mcp_servers",
                owners: &["vibe"],
                label: "Mistral Vibe",
            },
        ],
        skill_owned: &[SkillSource {
            path: common("~/.vibe/skills"),
            owners: &["vibe"],
            label: "Mistral Vibe",
        }],
        provider_owned: &[
            // Mistral Vibe.
            ProviderSource {
                path: common("~/.vibe/config.toml"),
                format: ProviderFormat::VibeToml,
                agent: "vibe",
                auth_path: None,
                label: "Mistral Vibe",
            },
        ],
        plugin_owned: &[
            // `enabled_plugins` and `disabled_plugins` name plugins from every scope;
            // `defaultEnabled` in a manifest can add a third state this reader cannot
            // see, so the plugin directories below stay state-unknown.
            PluginSource {
                path: common("~/.vibe/config.toml"),
                format: PluginFormat::TomlAllowList,
                keys: &["enabled_plugins"],
                disabled_keys: &["disabled_plugins"],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["vibe"],
                label: "Vibe",
            },
            PluginSource {
                path: common("~/.vibe/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["vibe"],
                label: "Vibe",
            },
        ],
        hook_owned: &[HookSource {
            path: common("~/.vibe/hooks.toml"),
            format: HookFormat::TomlArray,
            keys: &["hooks"],
            ignore: &[],
            owners: &["vibe"],
            label: "Vibe",
        }],
    },
    // Poolside Assistant for desktop is a macOS app installed as Poolside.app.
    // It shares ~/.config/poolside with the CLI and updates its own copy of
    // Poolside Agent. No Linux or Windows desktop build is shipped, so
    // `linux_app` stays empty.
    Harness {
        id: "poolside",
        name: "Poolside",
        kind: AgentKind::Cli,
        bins: &["pool"],
        roots: &[unix(".config/poolside")],
        app: "Poolside",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: unix("~/.config/poolside/settings.yaml"),
            format: McpFormat::Yaml,
            key: "mcp_servers",
            owners: &["poolside"],
            label: "Poolside",
        }],
        skill_owned: &[SkillSource {
            path: unix("~/.config/poolside/skills"),
            owners: &["poolside"],
            label: "Poolside",
        }],
        provider_owned: &[ProviderSource {
            path: unix("~/.config/poolside/settings.yaml"),
            format: ProviderFormat::PoolsideYaml,
            agent: "poolside",
            auth_path: None,
            label: "Poolside",
        }],
        plugin_owned: &[],
        hook_owned: &[HookSource {
            path: unix(".config/poolside/settings.yaml"),
            format: HookFormat::YamlNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["poolside"],
            label: "Poolside",
        }],
    },
    // Retired by its vendor. Kept for leftover configuration only; see
    // `discontinued`.
    Harness {
        id: "continue",
        name: "Continue",
        kind: AgentKind::Cli,
        bins: &["continue"],
        roots: &[common(".continue")],
        app: "",
        linux_app: "",
        discontinued: true,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            McpSource {
                path: common("~/.continue/config.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["continue"],
                label: "Continue",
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
        ],
        skill_owned: &[SkillSource {
            path: common("~/.continue/skills"),
            owners: &["continue"],
            label: "Continue",
        }],
        provider_owned: &[
            // Continue (discontinued; its leftover config still names providers).
            ProviderSource {
                path: common("~/.continue/config.yaml"),
                format: ProviderFormat::ContinueYaml,
                agent: "continue",
                auth_path: None,
                label: "Continue",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "ollama",
        name: "Ollama",
        kind: AgentKind::Cli,
        bins: &["ollama"],
        roots: &[common(".ollama")],
        app: "Ollama",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[
            // Ollama's agent keeps user skills beside its models.
            SkillSource {
                path: common("~/.ollama/skills"),
                owners: &["ollama"],
                label: "Ollama",
            },
        ],
        provider_owned: &[
            // Ollama's local server: its config file's presence, at the canonical
            // loopback endpoint.
            ProviderSource {
                path: common("~/.ollama/config.json"),
                format: ProviderFormat::OllamaJson,
                agent: "ollama",
                auth_path: None,
                label: "Ollama",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // GitHub Copilot is built on Copilot CLI; the CLI and the desktop app share
    // ~/.copilot. The app's own data dir is in `desktop_roots` for its bundled
    // skills. The display name covers both surfaces.
    Harness {
        id: "copilot",
        name: "GitHub Copilot",
        kind: AgentKind::Cli,
        bins: &["copilot"],
        roots: &[common(".copilot")],
        app: "GitHub Copilot",
        linux_app: "GitHub Copilot",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // GitHub Copilot is built on Copilot CLI and shares ~/.copilot, declared on
        // the agent above. Its app-only data dir holds the shipped `app-skills/`
        // library; the WebView storage and cookies under the same dir are never read.
        desktop_roots: &[
            macos("Library/Application Support/com.github.githubapp"),
            linux(".local/share/com.github.githubapp"),
            windows("AppData/Roaming/com.github.githubapp"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.copilot/mcp-config.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["copilot"],
            label: "GitHub Copilot",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.copilot/skills"),
            owners: &["copilot"],
            label: "GitHub Copilot",
        }],
        provider_owned: &[
            // Copilot CLI, Nanocoder, AiderDesk and CodeBuddy spell providers as
            // arrays (CodeBuddy names the vendor per model).
            ProviderSource {
                path: common("~/.copilot/providers.json"),
                format: ProviderFormat::ArrayProviders,
                agent: "copilot",
                auth_path: None,
                label: "GitHub Copilot",
            },
        ],
        plugin_owned: &[
            // Copilot CLI, the GitHub Copilot app and VS Code's Copilot harness share
            // this nested store: <marketplace>/<plugin> and _direct/<plugin>.
            PluginSource {
                path: common("~/.copilot/installed-plugins"),
                format: PluginFormat::NestedDirectory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["copilot"],
                label: "GitHub Copilot",
            },
        ],
        hook_owned: &[
            HookSource {
                path: common("~/.copilot/settings.json"),
                format: HookFormat::JsonNested,
                keys: &["hooks"],
                ignore: &[],
                owners: &["copilot"],
                label: "GitHub Copilot",
            },
            HookSource {
                path: common("~/.copilot/hooks"),
                format: HookFormat::JsonDirectory,
                keys: &["hooks"],
                ignore: &[],
                owners: &["copilot"],
                label: "GitHub Copilot",
            },
        ],
    },
    // Qwen Code Desktop is a Tauri app (`com.alibaba.qwen-code`) with bundle
    // targets app/dmg/nsis/appimage/deb. It shares ~/.qwen with the CLI, and
    // both the macOS bundle and the Linux entry follow `productName`.
    // `desktop-state.json` is UI state and is not declared.
    Harness {
        id: "qwen",
        name: "Qwen Code",
        kind: AgentKind::Cli,
        bins: &["qwen"],
        roots: &[common(".qwen")],
        app: "Qwen Code Desktop",
        linux_app: "Qwen Code Desktop",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.qwen/settings.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["qwen"],
            label: "Qwen Code",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.qwen/skills"),
            owners: &["qwen"],
            label: "Qwen Code",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.qwen/settings.json"),
            format: ProviderFormat::GeminiSettings,
            agent: "qwen",
            auth_path: None,
            label: "Qwen Code",
        }],
        plugin_owned: &[PluginSource {
            path: common("~/.qwen/extensions"),
            format: PluginFormat::Directory,
            keys: &[],
            disabled_keys: &[],
            ignore: &[],
            manifest: Some("qwen-extension.json"),
            default_enabled: None,
            owners: &["qwen"],
            label: "Qwen",
        }],
        hook_owned: &[HookSource {
            path: common("~/.qwen/settings.json"),
            format: HookFormat::JsonNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["qwen"],
            label: "Qwen",
        }],
    },
    // The Amp desktop app (Amp.app on macOS, Name=Amp on Linux) shares
    // ~/.config/amp and ~/.local/share/amp with the CLI. Its Linux package
    // keeps its own runner logs in ~/.config/amp-desktop; no macOS app-only
    // root is verified, and Windows has no bundle or entry signal.
    Harness {
        id: "amp",
        name: "Amp",
        kind: AgentKind::Cli,
        bins: &["amp"],
        roots: &[unix(".local/share/amp"), common(".config/amp")],
        app: "Amp",
        linux_app: "Amp",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // Shared roots stay on the row above; this app-only root holds the
        // Linux desktop runner's own logs.
        desktop_roots: &[linux(".config/amp-desktop")],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.config/amp/settings.json"),
            format: McpFormat::Jsonc,
            key: "amp.mcpServers",
            owners: &["amp"],
            label: "Amp",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.config/amp/skills"),
            owners: &["amp"],
            label: "Amp",
        }],
        provider_owned: &[],
        plugin_owned: &[PluginSource {
            path: common("~/.config/amp/plugins"),
            format: PluginFormat::Directory,
            keys: &[],
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: &["amp"],
            label: "Amp",
        }],
        hook_owned: &[],
    },
    Harness {
        id: "aider",
        name: "Aider",
        kind: AgentKind::Cli,
        bins: &["aider"],
        roots: &[common(".aider")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[
            // Single-provider agents: one model, one endpoint, one key.
            ProviderSource {
                path: common("~/.aider.conf.yml"),
                format: ProviderFormat::AiderYaml,
                agent: "aider",
                auth_path: None,
                label: "Aider",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "goose",
        name: "Goose",
        kind: AgentKind::Cli,
        bins: &["goose"],
        // ~/.goose is the older skills directory; both are Goose's own. Windows
        // keeps the app's config under %APPDATA%\Block\goose. The desktop app
        // shares ~/.config/goose with the CLI; its macOS bundle and Linux
        // entry are both `Goose`, and its XDG data and state dirs are in
        // DESKTOP_ROOTS.
        roots: &[
            unix(".config/goose"),
            windows("AppData/Roaming/Block/goose"),
            common(".goose"),
        ],
        app: "Goose",
        linux_app: "Goose",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // The Goose desktop app shares ~/.config/goose with the CLI, declared on
        // the agent above. Goose's XDG data and state directories hold sessions,
        // logs and caches; the CLI and desktop both write there. They are declared
        // as the desktop surface's roots so a desktop app without a bundle or
        // entry still shows its data. Goose uses the XDG locations on macOS and
        // Linux, and no Windows equivalent is documented.
        desktop_roots: &[unix(".local/share/goose"), unix(".local/state/goose")],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[
            SkillSource {
                path: unix("~/.goose/skills"),
                owners: &["goose"],
                label: "Goose (legacy dir)",
            },
            // Goose's platform config directory is a backward-compatible skill root;
            // ~/.goose above is the older one.
            SkillSource {
                path: unix("~/.config/goose/skills"),
                owners: &["goose"],
                label: "Goose",
            },
        ],
        provider_owned: &[
            // Goose.
            ProviderSource {
                path: unix("~/.config/goose/config.yaml"),
                format: ProviderFormat::GooseYaml,
                agent: "goose",
                auth_path: None,
                label: "Goose",
            },
            ProviderSource {
                path: windows("AppData/Roaming/Block/goose/config/config.yaml"),
                format: ProviderFormat::GooseYaml,
                agent: "goose",
                auth_path: None,
                label: "Goose",
            },
        ],
        plugin_owned: &[
            // Goose's extensions map holds built-in and stdio entries; the reader
            // takes each entry's `enabled` flag.
            PluginSource {
                path: unix(".config/goose/config.yaml"),
                format: PluginFormat::YamlMap,
                keys: &["extensions"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["goose"],
                label: "Goose",
            },
            PluginSource {
                path: windows("AppData/Roaming/Block/goose/config/config.yaml"),
                format: PluginFormat::YamlMap,
                keys: &["extensions"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["goose"],
                label: "Goose",
            },
        ],
        hook_owned: &[],
    },
    Harness {
        id: "augment",
        name: "Augment",
        kind: AgentKind::Cli,
        bins: &["augment"],
        roots: &[common(".augment")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.augment/settings.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["augment"],
            label: "Augment",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.augment/skills"),
            owners: &["augment"],
            label: "Augment",
        }],
        provider_owned: &[
            // Managed services: a settings file naming the selected model on the
            // vendor's own hosted provider.
            ProviderSource {
                path: common("~/.augment/settings.json"),
                format: ProviderFormat::ManagedJson,
                agent: "augment",
                auth_path: None,
                label: "Augment",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[HookSource {
            path: common("~/.augment/settings.json"),
            format: HookFormat::JsonNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["augment"],
            label: "Augment",
        }],
    },
    // Cursor was renamed Grok Build on 30 November 2026. The desktop app is
    // `Grok Build.app` on macOS and `Name=Grok Build` on Linux (package still
    // `cursor`); data and config stay under `~/.cursor` and
    // `Library/Application Support/Cursor`. The shell command is `grok-build`;
    // the `grok` row owns the terminal TUI and `~/.grok`. A `Cursor.app` left
    // by an in-place update is not matched by the single `app` signal.
    Harness {
        id: "cursor",
        name: "Grok Build Desktop",
        kind: AgentKind::Cli,
        bins: &["cursor-agent"],
        roots: &[common(".cursor")],
        app: "Grok Build",
        linux_app: "Grok Build",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[("cursor-ide", "cursor")],
        mcp_owned: &[McpSource {
            path: common("~/.cursor/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["cursor"],
            label: "Cursor",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.cursor/skills"),
            owners: &["cursor"],
            label: "Cursor",
        }],
        provider_owned: &[
            ProviderSource {
                path: macos("~/Library/Application Support/Cursor/User/globalStorage/state.vscdb"),
                format: ProviderFormat::CursorDb,
                agent: "cursor",
                auth_path: None,
                label: "Cursor",
            },
            ProviderSource {
                path: linux("~/.config/Cursor/User/globalStorage/state.vscdb"),
                format: ProviderFormat::CursorDb,
                agent: "cursor",
                auth_path: None,
                label: "Cursor",
            },
            ProviderSource {
                path: windows("AppData/Roaming/Cursor/User/globalStorage/state.vscdb"),
                format: ProviderFormat::CursorDb,
                agent: "cursor",
                auth_path: None,
                label: "Cursor",
            },
        ],
        plugin_owned: &[
            // Cursor installs local plugins one directory per plugin.
            PluginSource {
                path: common("~/.cursor/plugins/local"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["cursor"],
                label: "Cursor",
            },
        ],
        hook_owned: &[HookSource {
            path: common("~/.cursor/hooks.json"),
            format: HookFormat::JsonFlat,
            keys: &["hooks"],
            ignore: &[],
            owners: &["cursor"],
            label: "Cursor",
        }],
    },
    Harness {
        id: "zed",
        name: "Zed",
        kind: AgentKind::IdeExtension,
        bins: &["zed"],
        roots: &[unix(".config/zed"), windows("AppData/Roaming/Zed")],
        app: "Zed",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[],
        provider_owned: &[
            // Zed.
            ProviderSource {
                path: unix("~/.config/zed/settings.json"),
                format: ProviderFormat::ZedJsonc,
                agent: "zed",
                auth_path: None,
                label: "Zed",
            },
            ProviderSource {
                path: windows("AppData/Roaming/Zed/settings.json"),
                format: ProviderFormat::ZedJsonc,
                agent: "zed",
                auth_path: None,
                label: "Zed",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "windsurf",
        name: "Devin Desktop",
        kind: AgentKind::IdeExtension,
        bins: &[],
        // Windsurf was renamed Devin Desktop. Shared Codeium state stays in
        // ~/.codeium/windsurf on every platform, and the engine shares
        // ~/.config/devin (or %APPDATA%\devin) with Devin for Terminal. The
        // per-user IDE data moved to Devin paths; the old Windsurf paths remain
        // read as fallback during the transition, so both are declared. The
        // macOS bundle is Devin.app and the Linux entry is Name=Devin.
        roots: &[
            common(".codeium/windsurf"),
            unix(".config/devin"),
            macos("Library/Application Support/Windsurf"),
            macos("Library/Application Support/Devin"),
            linux(".config/Windsurf"),
            linux(".config/Devin"),
            windows("AppData/Roaming/Windsurf"),
            windows("AppData/Roaming/devin"),
        ],
        app: "Devin",
        linux_app: "Devin",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.codeium/windsurf/mcp_config.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["windsurf"],
            label: "Devin Desktop (legacy layout)",
        }],
        skill_owned: &[
            // The global library of the channel that is installed; stable is the one
            // most machines run, and Next keeps its own directory.
            SkillSource {
                path: common("~/.codeium/windsurf/skills"),
                owners: &["windsurf"],
                label: "Devin Desktop",
            },
        ],
        provider_owned: &[],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "antigravity",
        name: "Antigravity IDE",
        kind: AgentKind::Desktop,
        bins: &[],
        // The IDE App keeps its VS Code-style state under ~/.antigravity-ide,
        // its agent runtime under ~/.agent, and its own data under
        // ~/.gemini/antigravity-ide. Its VS Code extension surface is detected
        // from the host extension folder (see IDE_EXTENSIONS). The App bundle
        // `Antigravity.app` belongs to the `antigravity-cli` row.
        roots: &[common(".antigravity-ide"), common(".agent")],
        app: "Antigravity IDE",
        linux_app: "Antigravity IDE",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[common(".gemini/antigravity-ide")],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.gemini/antigravity-ide/mcp_config.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["antigravity"],
            label: "Antigravity IDE",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.agent/skills"),
            owners: &["antigravity"],
            label: "Antigravity IDE",
        }],
        provider_owned: &[],
        plugin_owned: &[PluginSource {
            path: common("~/.gemini/antigravity-ide/plugins"),
            format: PluginFormat::Directory,
            keys: &[],
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: &["antigravity"],
            label: "Antigravity IDE",
        }],
        hook_owned: &[],
    },
    // The Factory desktop app (Factory.app on macOS, Name=Factory on Linux)
    // shares ~/.factory with the Droid CLI. Its own Electron data roots are
    // declared separately; no Windows app-only root is verified.
    Harness {
        id: "factory",
        name: "Factory Droid",
        kind: AgentKind::Cli,
        bins: &["droid"],
        roots: &[common(".factory")],
        app: "Factory",
        linux_app: "Factory",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // Shared ~/.factory stays on the row above; these app-only roots hold
        // Factory's own Electron settings and data.
        desktop_roots: &[
            macos("Library/Application Support/ai.factory.desktop"),
            macos("Library/Application Support/Factory"),
            linux(".config/Factory"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.factory/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["factory"],
            label: "Factory Droid",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.factory/skills"),
            owners: &["factory"],
            label: "Factory Droid",
        }],
        provider_owned: &[
            // Factory Droid.
            ProviderSource {
                path: common("~/.factory/settings.json"),
                format: ProviderFormat::FactoryJson,
                agent: "factory",
                auth_path: None,
                label: "Factory Droid",
            },
        ],
        plugin_owned: &[PluginSource {
            path: common("~/.factory/settings.json"),
            format: PluginFormat::JsonMap,
            keys: &["enabledPlugins"],
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: &["factory"],
            label: "Factory Droid",
        }],
        hook_owned: &[
            // Factory keeps an event-keyed hooks file as well as the settings block.
            HookSource {
                path: common("~/.factory/hooks.json"),
                format: HookFormat::JsonFlat,
                keys: &["hooks"],
                ignore: &[],
                owners: &["factory"],
                label: "Factory Droid",
            },
            HookSource {
                path: common("~/.factory/settings.json"),
                format: HookFormat::JsonNested,
                keys: &["hooks"],
                ignore: &[],
                owners: &["factory"],
                label: "Factory Droid",
            },
        ],
    },
    // Forge keeps everything in one dot-directory: its SQLite conversation
    // store, `.forge.toml` settings and a skills folder that links into the
    // shared hub. It has no MCP configuration to read.
    Harness {
        id: "forge",
        name: "Forge",
        kind: AgentKind::Cli,
        bins: &["forge"],
        roots: &[common(".forge")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // Forge's global config lives in its dot-directory; its README also names
            // ~/forge, which this registry does not declare.
            McpSource {
                path: common("~/.forge/.mcp.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["forge"],
                label: "Forge",
            },
        ],
        skill_owned: &[
            // Forge keeps its skill library at the top of its own state directory, and
            // installs links into the shared hub there.
            SkillSource {
                path: common("~/.forge/skills"),
                owners: &["forge"],
                label: "Forge",
            },
        ],
        provider_owned: &[
            // Forge writes `[[providers]]` tables, Vibe's shape.
            ProviderSource {
                path: common("~/.forge/.forge.toml"),
                format: ProviderFormat::VibeToml,
                agent: "forge",
                auth_path: None,
                label: "Forge",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // Kimi Code Desktop (Electron) shares ~/.kimi-code with the CLI. Its macOS
    // bundle is `Kimi Code.app` and its Linux entry is `Name=Kimi Code`; the
    // app-only UI state roots are macOS and Windows only (vendor docs).
    Harness {
        id: "kimi",
        name: "Kimi",
        kind: AgentKind::Cli,
        bins: &["kimi"],
        roots: &[common(".kimi"), common(".kimi-code")],
        app: "Kimi Code",
        linux_app: "Kimi Code",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[
            macos("Library/Application Support/kimi-code-app"),
            windows("AppData/Roaming/kimi-code-app"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[
            SkillSource {
                path: common("~/.kimi/skills"),
                owners: &["kimi"],
                label: "Kimi",
            },
            SkillSource {
                path: common("~/.kimi-code/skills"),
                owners: &["kimi"],
                label: "Kimi",
            },
        ],
        provider_owned: &[
            // Kimi.
            ProviderSource {
                path: common("~/.kimi/config.json"),
                format: ProviderFormat::KimiJson,
                agent: "kimi",
                auth_path: None,
                label: "Kimi",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[
            HookSource {
                path: common("~/.kimi/config.toml"),
                format: HookFormat::TomlArray,
                keys: &["hooks"],
                ignore: &[],
                owners: &["kimi"],
                label: "Kimi",
            },
            HookSource {
                path: common("~/.kimi-code/config.toml"),
                format: HookFormat::TomlArray,
                keys: &["hooks"],
                ignore: &[],
                owners: &["kimi"],
                label: "Kimi",
            },
        ],
    },
    Harness {
        id: "iflow",
        name: "iFlow",
        kind: AgentKind::Cli,
        bins: &["iflow"],
        roots: &[common(".iflow")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.iflow/settings.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["iflow"],
            label: "iFlow",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.iflow/skills"),
            owners: &["iflow"],
            label: "iFlow",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.iflow/settings.json"),
            format: ProviderFormat::IflowJson,
            agent: "iflow",
            auth_path: None,
            label: "iFlow",
        }],
        plugin_owned: &[],
        hook_owned: &[HookSource {
            path: common("~/.iflow/settings.json"),
            format: HookFormat::JsonNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["iflow"],
            label: "iFlow",
        }],
    },
    Harness {
        id: "zencoder",
        name: "Zencoder",
        kind: AgentKind::Cli,
        bins: &["zencoder"],
        roots: &[common(".zencoder")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.zencoder/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["zencoder"],
            label: "Zencoder",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.zencoder/skills"),
            owners: &["zencoder"],
            label: "Zencoder (legacy dir)",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.zencoder/settings.json"),
            format: ProviderFormat::PiModels,
            agent: "zencoder",
            auth_path: None,
            label: "Zencoder",
        }],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "openhands",
        name: "OpenHands",
        kind: AgentKind::Cli,
        bins: &["openhands"],
        roots: &[common(".openhands")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.openhands/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["openhands"],
            label: "OpenHands (legacy CLI)",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.openhands/skills"),
            owners: &["openhands"],
            label: "OpenHands",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.openhands/agent_settings.json"),
            format: ProviderFormat::OpenHandsJson,
            agent: "openhands",
            auth_path: None,
            label: "OpenHands",
        }],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "kiro",
        name: "Kiro",
        kind: AgentKind::IdeExtension,
        bins: &["kiro"],
        roots: &[common(".kiro")],
        app: "Kiro",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.kiro/settings/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["kiro"],
            label: "Kiro",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.kiro/skills"),
            owners: &["kiro"],
            label: "Kiro",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.kiro/settings/cli.json"),
            format: ProviderFormat::KiroJson,
            agent: "kiro",
            auth_path: None,
            label: "Kiro",
        }],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "trae",
        name: "Trae",
        kind: AgentKind::IdeExtension,
        bins: &["trae"],
        // ~/.trae is the international build; the China build keeps its own
        // home at ~/.trae-cn, where its global skills live.
        roots: &[common(".trae"), common(".trae-cn")],
        app: "Trae",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.trae/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["trae"],
            label: "Trae",
        }],
        skill_owned: &[
            SkillSource {
                path: common("~/.trae/skills"),
                owners: &["trae"],
                label: "Trae",
            },
            SkillSource {
                path: common("~/.trae-cn/skills"),
                owners: &["trae"],
                label: "Trae (China build)",
            },
        ],
        provider_owned: &[
            // Trae's custom-model cache and Qoder's custom-model list ride in
            // their VS Code-family state databases.
            ProviderSource {
                path: macos("~/Library/Application Support/Trae/User/globalStorage/state.vscdb"),
                format: ProviderFormat::TraeDb,
                agent: "trae",
                auth_path: None,
                label: "Trae",
            },
            ProviderSource {
                path: linux("~/.config/Trae/User/globalStorage/state.vscdb"),
                format: ProviderFormat::TraeDb,
                agent: "trae",
                auth_path: None,
                label: "Trae",
            },
            ProviderSource {
                path: windows("AppData/Roaming/Trae/User/globalStorage/state.vscdb"),
                format: ProviderFormat::TraeDb,
                agent: "trae",
                auth_path: None,
                label: "Trae",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // Junie is JetBrains' agent, not a JetBrains IDE host row. No row covers
    // IntelliJ IDEA, PyCharm, WebStorm and the other IDEs: AI Assistant has no
    // vendor-documented user-level config path, and `app` names one bundle only.
    // The decision and verified directories are in docs/compatibility.md.
    Harness {
        id: "junie",
        name: "Junie",
        kind: AgentKind::IdeExtension,
        bins: &["junie"],
        roots: &[common(".junie")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // Junie CLI and the JetBrains plugin share one user file.
            McpSource {
                path: common("~/.junie/mcp/mcp.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["junie"],
                label: "Junie",
            },
        ],
        skill_owned: &[
            // Junie's user scope, shared by the CLI and the JetBrains plugin.
            SkillSource {
                path: common("~/.junie/skills"),
                owners: &["junie"],
                label: "Junie",
            },
        ],
        provider_owned: &[ProviderSource {
            path: common("~/.junie/config.json"),
            format: ProviderFormat::JunieJson,
            agent: "junie",
            auth_path: None,
            label: "Junie",
        }],
        plugin_owned: &[PluginSource {
            path: common("~/.junie/extensions"),
            format: PluginFormat::Directory,
            keys: &[],
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: &["junie"],
            label: "Junie",
        }],
        hook_owned: &[HookSource {
            path: common("~/.junie/config.json"),
            format: HookFormat::JsonNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["junie"],
            label: "Junie",
        }],
    },
    Harness {
        id: "mimocode",
        name: "MiMoCode",
        kind: AgentKind::Cli,
        bins: &["mimo"],
        // Config is `~/.config/mimocode`, data `~/.local/share/mimocode`. The
        // resolver is xdg-basedir, which has no Windows branch, so both are
        // home-relative there too even though the README calls its Windows XDG
        // paths `%LOCALAPPDATA%\mimocode`; that directory is declared as well
        // rather than assumed away.
        roots: &[
            unix(".mimocode"),
            common(".config/mimocode"),
            common(".local/share/mimocode"),
            windows("AppData/Local/mimocode"),
        ],
        // The desktop app is branded Xiaomi MiMo AI and bundles the same engine.
        app: "Xiaomi MiMo AI",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // The MiMoCode desktop app keeps its engine, skills and preferences here;
        // ~/.mimocode is the npm-installed CLI.
        desktop_roots: &[macos("Library/Application Support/Xiaomi MiMo AI")],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[
            // MiMoCode's own library. Its scan glob is `{skill,skills}/**/SKILL.md`, so
            // skills may sit in category folders and its source is a catalog; a dotted
            // path segment is the one thing it skips (`dot` is off in its scan).
            SkillSource {
                path: common("~/.config/mimocode/skills"),
                owners: &["mimocode"],
                label: "MiMoCode",
            },
        ],
        provider_owned: &[
            ProviderSource {
                path: common("~/.config/mimocode/mimocode.json"),
                format: ProviderFormat::OpenCodeJson,
                agent: "mimocode",
                auth_path: Some(unix("~/.local/share/mimocode/auth.json")),
                label: "MiMoCode",
            },
            ProviderSource {
                path: common("~/.config/mimocode/mimocode.jsonc"),
                format: ProviderFormat::OpenCodeJson,
                agent: "mimocode",
                auth_path: Some(unix("~/.local/share/mimocode/auth.json")),
                label: "MiMoCode",
            },
        ],
        plugin_owned: &[
            PluginSource {
                path: common("~/.config/mimocode/mimocode.json"),
                format: PluginFormat::JsonArray,
                keys: &["plugin"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["mimocode"],
                label: "MiMoCode",
            },
            PluginSource {
                path: common("~/.config/mimocode/mimocode.jsonc"),
                format: PluginFormat::JsonArray,
                keys: &["plugin"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["mimocode"],
                label: "MiMoCode",
            },
            PluginSource {
                path: common("~/.config/mimocode/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["mimocode"],
                label: "MiMoCode",
            },
        ],
        hook_owned: &[],
    },
    Harness {
        id: "nanocoder",
        name: "Nanocoder",
        kind: AgentKind::Cli,
        bins: &["nanocoder"],
        // Its global config and skills live in the platform config directory,
        // not under the ~/.nanocoder state folder.
        roots: &[
            common(".nanocoder"),
            linux(".config/nanocoder"),
            macos("Library/Preferences/nanocoder"),
            windows("AppData/nanocoder"),
        ],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[
            // Nanocoder's global skill library sits in its platform config directory.
            SkillSource {
                path: linux("~/.config/nanocoder/skills"),
                owners: &["nanocoder"],
                label: "Nanocoder",
            },
            SkillSource {
                path: macos("Library/Preferences/nanocoder/skills"),
                owners: &["nanocoder"],
                label: "Nanocoder",
            },
            SkillSource {
                path: windows("AppData/nanocoder/skills"),
                owners: &["nanocoder"],
                label: "Nanocoder",
            },
        ],
        provider_owned: &[
            ProviderSource {
                path: unix("~/.config/nanocoder/agents.config.json"),
                format: ProviderFormat::ArrayProviders,
                agent: "nanocoder",
                auth_path: None,
                label: "Nanocoder",
            },
            ProviderSource {
                path: macos("~/Library/Preferences/nanocoder/agents.config.json"),
                format: ProviderFormat::ArrayProviders,
                agent: "nanocoder",
                auth_path: None,
                label: "Nanocoder",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // The editor itself, which is what holds an MCP list and hosts the Copilot,
    // Cline and Roo Code extensions below. Its `code` launcher is not a second
    // CLI surface, so no binary is declared. `~/.vscode` holds VS Code's managed
    // agent plugin store; `Code/User` holds editor settings and legacy config.
    Harness {
        id: "vscode",
        name: "Visual Studio Code",
        kind: AgentKind::IdeExtension,
        bins: &[],
        roots: &[
            common(".vscode"),
            macos("Library/Application Support/Code/User"),
            linux(".config/Code/User"),
            windows("AppData/Roaming/Code/User"),
        ],
        app: "Visual Studio Code",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[("vscode-copilot", "vscode")],
        mcp_owned: &[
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
        ],
        skill_owned: &[],
        provider_owned: &[
            // VS Code custom endpoint models.
            ProviderSource {
                path: macos("~/Library/Application Support/Code/User/chatLanguageModels.json"),
                format: ProviderFormat::VsCodeJson,
                agent: "vscode",
                auth_path: None,
                label: "Visual Studio Code",
            },
            ProviderSource {
                path: linux("~/.config/Code/User/chatLanguageModels.json"),
                format: ProviderFormat::VsCodeJson,
                agent: "vscode",
                auth_path: None,
                label: "Visual Studio Code",
            },
            ProviderSource {
                path: windows("AppData/Roaming/Code/User/chatLanguageModels.json"),
                format: ProviderFormat::VsCodeJson,
                agent: "vscode",
                auth_path: None,
                label: "Visual Studio Code",
            },
        ],
        plugin_owned: &[
            // VS Code's own marketplace plugin store. `installed.json` is an
            // externally readable installed list; enablement and local plugin folders
            // live in VS Code storage/settings and are not read.
            PluginSource {
                path: common("~/.vscode/agent-plugins/installed.json"),
                format: PluginFormat::VsCodeInstalled,
                keys: &["installed"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["vscode"],
                label: "VS Code",
            },
        ],
        hook_owned: &[],
    },
    Harness {
        id: "cline",
        name: "Cline",
        kind: AgentKind::IdeExtension,
        bins: &[],
        roots: &[
            macos("Library/Application Support/Code/User/globalStorage/saoudrizwan.claude-dev"),
            linux(".config/Code/User/globalStorage/saoudrizwan.claude-dev"),
            windows("AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev"),
            common(".cline"),
        ],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[SkillSource {
            path: common("~/.cline/skills"),
            owners: &["cline"],
            label: "Cline",
        }],
        provider_owned: &[
            // Cline and Cursor keep their settings in VS Code's global state
            // database; only the plaintext provider keys are read.
            ProviderSource {
                path: macos("~/Library/Application Support/Code/User/globalStorage/state.vscdb"),
                format: ProviderFormat::ClineDb,
                agent: "cline",
                auth_path: None,
                label: "Cline",
            },
            ProviderSource {
                path: linux("~/.config/Code/User/globalStorage/state.vscdb"),
                format: ProviderFormat::ClineDb,
                agent: "cline",
                auth_path: None,
                label: "Cline",
            },
            ProviderSource {
                path: windows("AppData/Roaming/Code/User/globalStorage/state.vscdb"),
                format: ProviderFormat::ClineDb,
                agent: "cline",
                auth_path: None,
                label: "Cline",
            },
        ],
        plugin_owned: &[PluginSource {
            path: common("~/.cline/plugins"),
            format: PluginFormat::Directory,
            keys: &[],
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: &["cline"],
            label: "Cline",
        }],
        hook_owned: &[],
    },
    // Retired by its vendor. Kept for leftover configuration only; see
    // `discontinued`.
    Harness {
        id: "roocode",
        name: "Roo Code",
        kind: AgentKind::IdeExtension,
        bins: &[],
        roots: &[
            macos("Library/Application Support/Code/User/globalStorage/rooveterinaryinc.roo-cline"),
            linux(".config/Code/User/globalStorage/rooveterinaryinc.roo-cline"),
            windows("AppData/Roaming/Code/User/globalStorage/rooveterinaryinc.roo-cline"),
            common(".roo"),
        ],
        app: "",
        linux_app: "",
        discontinued: true,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[SkillSource {
            path: common("~/.roo/skills"),
            owners: &["roocode"],
            label: "Roo Code",
        }],
        provider_owned: &[
            // Roo Code keeps per-profile provider metadata in plaintext global
            // state; only the credentials are in SecretStorage.
            ProviderSource {
                path: macos("~/Library/Application Support/Code/User/globalStorage/state.vscdb"),
                format: ProviderFormat::RooDb,
                agent: "roocode",
                auth_path: None,
                label: "Roo Code",
            },
            ProviderSource {
                path: linux("~/.config/Code/User/globalStorage/state.vscdb"),
                format: ProviderFormat::RooDb,
                agent: "roocode",
                auth_path: None,
                label: "Roo Code",
            },
            ProviderSource {
                path: windows("AppData/Roaming/Code/User/globalStorage/state.vscdb"),
                format: ProviderFormat::RooDb,
                agent: "roocode",
                auth_path: None,
                label: "Roo Code",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "zcode",
        name: "ZCode",
        kind: AgentKind::Cli,
        bins: &["zcode"],
        roots: &[common(".zcode")],
        app: "ZCode",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.zcode/cli/config.json"),
            format: McpFormat::Json,
            key: "mcp.servers",
            owners: &["zcode"],
            label: "ZCode",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.zcode/skills"),
            owners: &["zcode"],
            label: "ZCode",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.zcode/v2/provider_config.json"),
            format: ProviderFormat::ZcodeJson,
            agent: "zcode",
            auth_path: None,
            label: "ZCode",
        }],
        plugin_owned: &[
            // Installed markers live under data/; cache/ and marketplaces/ do not.
            PluginSource {
                path: common("~/.zcode/cli/plugins/data"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["zcode"],
                label: "ZCode",
            },
        ],
        hook_owned: &[],
    },
    Harness {
        id: "hermes",
        name: "Hermes Agent",
        kind: AgentKind::Cli,
        bins: &["hermes"],
        roots: &[unix(".hermes")],
        app: "",
        linux_app: "Hermes",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: unix("~/.hermes/config.yaml"),
            format: McpFormat::Yaml,
            key: "mcp_servers",
            owners: &["hermes"],
            label: "Hermes Agent",
        }],
        skill_owned: &[SkillSource {
            path: unix("~/.hermes/skills"),
            owners: &["hermes"],
            label: "Hermes Agent",
        }],
        provider_owned: &[
            // Hermes Agent.
            ProviderSource {
                path: unix("~/.hermes/config.yaml"),
                format: ProviderFormat::HermesYaml,
                agent: "hermes",
                auth_path: None,
                label: "Hermes Agent",
            },
        ],
        plugin_owned: &[
            // Hermes discovers plugins but loads only the names in `plugins.enabled`.
            // `plugins.disabled` wins on a collision, and general plugins are off by
            // default, so a directory child the allow-list does not name is disabled.
            // The config source is listed first so its explicit state is the one kept
            // when the directory reader sees the same name.
            PluginSource {
                path: crate::platform::unix("~/.hermes/config.yaml"),
                format: PluginFormat::YamlAllowList,
                keys: &["plugins.enabled"],
                disabled_keys: &["plugins.disabled"],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["hermes"],
                label: "Hermes",
            },
            // `plugin.yaml` distinguishes a general plugin from the reserved
            // sub-categories (`platforms/`, `memory/`, `model-providers/`, …), which
            // have their own discovery rules and are not general plugin rows.
            PluginSource {
                path: crate::platform::unix("~/.hermes/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[
                    "platforms",
                    "image_gen",
                    "delegation",
                    "memory",
                    "context_engine",
                    "model-providers",
                ],
                manifest: Some("plugin.yaml"),
                default_enabled: Some(false),
                owners: &["hermes"],
                label: "Hermes",
            },
        ],
        hook_owned: &[
            // Hermes shell hooks: event -> [ { command, timeout } ].
            HookSource {
                path: unix("~/.hermes/config.yaml"),
                format: HookFormat::YamlNested,
                keys: &["hooks"],
                ignore: &[],
                owners: &["hermes"],
                label: "Hermes",
            },
            // Gateway hooks are trusted by placement: each HOOK.yaml names events and
            // ships a handler.py. The handler is code, not a command, so the row is an
            // inventory line with kind `handler`.
            HookSource {
                path: unix("~/.hermes/hooks"),
                format: HookFormat::YamlEventDirectory,
                keys: &["events"],
                ignore: &[],
                owners: &["hermes"],
                label: "Hermes",
            },
        ],
    },
    Harness {
        id: "commandcode",
        name: "Command Code",
        kind: AgentKind::Cli,
        // Its package installs the same entry point under both names; `cmd` is
        // the one Homebrew's `bin` carries.
        bins: &["commandcode", "cmd"],
        roots: &[common(".commandcode")],
        app: "Command Code",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[macos("Library/Application Support/Command Code")],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // Command Code keeps its servers in its own directory, with an inline form
            // in settings.json that this file wins over.
            McpSource {
                path: common("~/.commandcode/mcp.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["commandcode"],
                label: "Command Code",
            },
        ],
        skill_owned: &[
            // CommandCode loads the shared hub and this directory, so either can hold a
            // user skill; this one names a skill as CommandCode's own.
            SkillSource {
                path: common("~/.commandcode/skills"),
                owners: &["commandcode"],
                label: "Command Code",
            },
        ],
        provider_owned: &[
            // Command Code writes OpenCode's provider map in its own file.
            ProviderSource {
                path: common("~/.commandcode/providers.json"),
                format: ProviderFormat::OpenCodeJson,
                agent: "commandcode",
                auth_path: Some(common("~/.commandcode/auth.json")),
                label: "Command Code",
            },
            // Command Code's subscription selection; its BYOK map is the OpenCode
            // source above, its subscription key lives in auth.json.
            ProviderSource {
                path: common("~/.commandcode/config.json"),
                format: ProviderFormat::CommandCodeJson,
                agent: "commandcode",
                auth_path: Some(common("~/.commandcode/auth.json")),
                label: "Command Code",
            },
        ],
        plugin_owned: &[
            PluginSource {
                path: common("~/.commandcode/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["commandcode"],
                label: "Command Code",
            },
            PluginSource {
                path: common("~/.commandcode/settings.json"),
                format: PluginFormat::JsonArray,
                keys: &["plugins"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["commandcode"],
                label: "Command Code",
            },
        ],
        hook_owned: &[HookSource {
            path: common("~/.commandcode/settings.json"),
            format: HookFormat::JsonNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["commandcode"],
            label: "Command Code",
        }],
    },
    Harness {
        id: "pi",
        name: "Pi",
        kind: AgentKind::Cli,
        bins: &["pi"],
        roots: &[common(".pi")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.pi/agent/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["pi"],
            label: "Pi",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.pi/agent/skills"),
            owners: &["pi"],
            label: "Pi",
        }],
        provider_owned: &[
            // Pi.
            ProviderSource {
                path: common("~/.pi/agent/models.json"),
                format: ProviderFormat::PiModels,
                agent: "pi",
                auth_path: Some(common("~/.pi/agent/auth.json")),
                label: "Pi",
            },
        ],
        plugin_owned: &[
            // Pi and Oh-My-Pi discover extension files from these directories.
            PluginSource {
                path: common("~/.pi/agent/extensions"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["pi"],
                label: "Pi",
            },
        ],
        hook_owned: &[],
    },
    Harness {
        id: "qoder",
        name: "Qoder",
        kind: AgentKind::IdeExtension,
        bins: &["qoder"],
        roots: &[common(".qoder")],
        app: "Qoder",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.qoder/settings.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["qoder"],
            label: "Qoder",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.qoder/skills"),
            owners: &["qoder"],
            label: "Qoder",
        }],
        provider_owned: &[
            ProviderSource {
                path: macos("~/Library/Application Support/Qoder/User/globalStorage/state.vscdb"),
                format: ProviderFormat::QoderDb,
                agent: "qoder",
                auth_path: None,
                label: "Qoder",
            },
            ProviderSource {
                path: linux("~/.config/Qoder/User/globalStorage/state.vscdb"),
                format: ProviderFormat::QoderDb,
                agent: "qoder",
                auth_path: None,
                label: "Qoder",
            },
            ProviderSource {
                path: windows("AppData/Roaming/Qoder/User/globalStorage/state.vscdb"),
                format: ProviderFormat::QoderDb,
                agent: "qoder",
                auth_path: None,
                label: "Qoder",
            },
        ],
        plugin_owned: &[
            // Qoder's install directory is not documented; its settings map is.
            PluginSource {
                path: common("~/.qoder/settings.json"),
                format: PluginFormat::JsonMap,
                keys: &["enabledPlugins"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["qoder"],
                label: "Qoder",
            },
        ],
        hook_owned: &[HookSource {
            path: common("~/.qoder/settings.json"),
            format: HookFormat::JsonNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["qoder"],
            label: "Qoder",
        }],
    },
    // Tencent renamed CodeBuddy to WorkBuddy Code on 16 December 2026; the ID
    // stays `codebuddy`. The international IDE installs `WorkBuddy Code.app`
    // and `Name=WorkBuddy Code` and shares `~/.codebuddy` (at least
    // `models.json`). The CN edition (`WorkBuddy Code CN`, `~/.codebuddycn`),
    // older `CodeBuddy.app` bundles and the separate WorkBuddy AI app are not
    // declared.
    Harness {
        id: "codebuddy",
        name: "WorkBuddy Code",
        kind: AgentKind::Cli,
        bins: &["codebuddy"],
        roots: &[common(".codebuddy")],
        app: "WorkBuddy Code",
        linux_app: "WorkBuddy Code",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // CodeBuddy reads the first of these that exists; the plain name is the
            // deprecated spelling still found on older installs.
            McpSource {
                path: common("~/.codebuddy/.mcp.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["codebuddy"],
                label: "WorkBuddy Code",
            },
            McpSource {
                path: common("~/.codebuddy/mcp.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["codebuddy"],
                label: "WorkBuddy Code (deprecated layout)",
            },
            // The legacy home-level file, lowest priority in CodeBuddy's chain.
            McpSource {
                path: common("~/.codebuddy.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["codebuddy"],
                label: "WorkBuddy Code (legacy)",
            },
        ],
        skill_owned: &[SkillSource {
            path: common("~/.codebuddy/skills"),
            owners: &["codebuddy"],
            label: "WorkBuddy Code",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.codebuddy/models.json"),
            format: ProviderFormat::ArrayProviders,
            agent: "codebuddy",
            auth_path: None,
            label: "WorkBuddy Code",
        }],
        plugin_owned: &[
            PluginSource {
                path: common("~/.codebuddy/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["codebuddy"],
                label: "WorkBuddy Code",
            },
            PluginSource {
                path: common("~/.codebuddy/settings.json"),
                format: PluginFormat::JsonMap,
                keys: &["enabledPlugins"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["codebuddy"],
                label: "WorkBuddy Code",
            },
        ],
        hook_owned: &[HookSource {
            path: common("~/.codebuddy/settings.json"),
            format: HookFormat::JsonNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["codebuddy"],
            label: "WorkBuddy Code",
        }],
    },
    Harness {
        id: "cherry",
        name: "Cherry Studio",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".cherrystudio")],
        app: "Cherry Studio",
        linux_app: "Cherry Studio",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // The app's agents, skill library and database all live under its data dir;
        // ~/.cherrystudio is only its preference file.
        // Linux builds keep the same internal layout under ~/.config; the
        // community Flatpak mirrors it under ~/.var/app.
        desktop_roots: &[
            macos("Library/Application Support/CherryStudio"),
            linux(".config/CherryStudio"),
            linux(".var/app/com.cherry_ai.CherryStudio/config/CherryStudio"),
            windows("AppData/Roaming/CherryStudio"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[
            // Cherry Studio's agent runtime keeps its skill library inside the app data
            // directory; ~/.agents/skills links back into these real folders.
            SkillSource {
                path: macos(
                    "~/Library/Application Support/CherryStudio/Data/Agents/.claude/skills",
                ),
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
                path: linux("~/.config/CherryStudio/Data/Agents/.claude/skills"),
                owners: &["cherry"],
                label: "Cherry Studio",
            },
            // The community Flatpak's mirror of the same directory.
            SkillSource {
                path: linux(
                    "~/.var/app/com.cherry_ai.CherryStudio/config/CherryStudio/Data/Agents/.claude/skills",
                ),
                owners: &["cherry"],
                label: "Cherry Studio",
            },
            SkillSource {
                path: windows("AppData/Roaming/CherryStudio/Data/Agents/.claude/skills"),
                owners: &["cherry"],
                label: "Cherry Studio",
            },
        ],
        provider_owned: &[
            // Cherry Studio keeps providers in its application database.
            ProviderSource {
                path: macos("~/Library/Application Support/CherryStudio/Data/cherrystudio.sqlite"),
                format: ProviderFormat::CherryDb,
                agent: "cherry",
                auth_path: None,
                label: "Cherry Studio",
            },
            ProviderSource {
                path: linux("~/.config/CherryStudio/Data/cherrystudio.sqlite"),
                format: ProviderFormat::CherryDb,
                agent: "cherry",
                auth_path: None,
                label: "Cherry Studio",
            },
            // The community Flatpak keeps its XDG directories under ~/.var/app.
            ProviderSource {
                path: linux(
                    "~/.var/app/com.cherry_ai.CherryStudio/config/CherryStudio/Data/cherrystudio.sqlite",
                ),
                format: ProviderFormat::CherryDb,
                agent: "cherry",
                auth_path: None,
                label: "Cherry Studio",
            },
            ProviderSource {
                path: windows("AppData/Roaming/CherryStudio/Data/cherrystudio.sqlite"),
                format: ProviderFormat::CherryDb,
                agent: "cherry",
                auth_path: None,
                label: "Cherry Studio",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "jan",
        name: "Jan",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".jan")],
        app: "Jan",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // Jan's settings and data sit in its platform data folder; ~/.jan is only
        // a legacy skills directory. Windows keeps the same layout under %APPDATA%.
        desktop_roots: &[
            macos("Library/Application Support/Jan"),
            linux(".local/share/Jan"),
            linux(".var/app/ai.jan.Jan/data/Jan"),
            windows("AppData/Roaming/Jan"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[
            SkillSource {
                path: common("~/.jan/skills"),
                owners: &["jan"],
                label: "Jan",
            },
            // Jan Desktop's Cowork surface keeps its own skill store under the data
            // folder; it does not read ~/.jan/skills. The plain `<data>/skills` had no
            // vendor page and does not exist on the audit machine.
            SkillSource {
                path: windows("AppData/Roaming/Jan/data/agent-workspace/skills"),
                owners: &["jan"],
                label: "Jan Cowork",
            },
            // Jan's data folder carries its own /skills/ on every platform; ~/.jan is
            // the agent's user scope.
            SkillSource {
                path: macos("~/Library/Application Support/Jan/data/agent-workspace/skills"),
                owners: &["jan"],
                label: "Jan Cowork",
            },
            SkillSource {
                path: linux("~/.local/share/Jan/data/agent-workspace/skills"),
                owners: &["jan"],
                label: "Jan Cowork",
            },
            // The Flatpak mirror of the same data folder.
            SkillSource {
                path: linux("~/.var/app/ai.jan.Jan/data/Jan/data/agent-workspace/skills"),
                owners: &["jan"],
                label: "Jan Cowork",
            },
        ],
        provider_owned: &[ProviderSource {
            path: common("~/.jan/config.toml"),
            format: ProviderFormat::CodexToml,
            agent: "jan",
            auth_path: None,
            label: "Jan",
        }],
        plugin_owned: &[],
        hook_owned: &[HookSource {
            path: common("~/.jan/config.toml"),
            format: HookFormat::TomlArray,
            keys: &["hooks"],
            ignore: &[],
            owners: &["jan"],
            label: "Jan",
        }],
    },
    Harness {
        id: "chatgpt",
        name: "ChatGPT",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[],
        app: "ChatGPT",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // The macOS app is the Codex desktop app (bundle id com.openai.codex):
        // this is its Chromium profile and executor state, not a config file.
        // Its bundled Contents/Resources/skills and plugins are outside $HOME
        // and out of scope; the shared ~/.codex files stay Codex CLI's.
        desktop_roots: &[macos("Library/Application Support/Codex")],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[
            // ChatGPT's provider is always OpenAI, through the sign-in it shares
            // with Codex.
            ProviderSource {
                path: common("~/.codex/auth.json"),
                format: ProviderFormat::ImplicitAuth,
                agent: "chatgpt",
                auth_path: None,
                label: "ChatGPT",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "openworker",
        name: "OpenWorker",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[unix(".config/coworker")],
        app: "OpenWorker",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: unix("~/.config/coworker/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["openworker"],
            label: "OpenWorker",
        }],
        skill_owned: &[SkillSource {
            path: unix("~/.config/coworker/skills"),
            owners: &["openworker"],
            label: "OpenWorker",
        }],
        provider_owned: &[
            // OpenWorker's secret store profiles and Warp's custom endpoints.
            ProviderSource {
                path: unix("~/.config/coworker/secrets.json"),
                format: ProviderFormat::OpenWorkerJson,
                agent: "openworker",
                auth_path: None,
                label: "OpenWorker",
            },
            ProviderSource {
                path: windows("AppData/Roaming/coworker/secrets.json"),
                format: ProviderFormat::OpenWorkerJson,
                agent: "openworker",
                auth_path: None,
                label: "OpenWorker",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "warp",
        name: "Warp",
        kind: AgentKind::Desktop,
        bins: &[],
        // MCP servers and bundled skills live in ~/.warp on every platform;
        // the Warp Agent CLI keeps its own MCP file under ~/.warp_cli.
        roots: &[
            common(".warp"),
            common(".warp_cli"),
            windows("AppData/Local/warp/Warp"),
        ],
        app: "Warp",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // Warp keeps MCP servers and skills in ~/.warp on every platform, unlike
            // its settings, which are platform data directories.
            McpSource {
                path: common("~/.warp/.mcp.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["warp"],
                label: "Warp",
            },
            // The Warp Agent CLI keeps its own file, separate from the app's.
            McpSource {
                path: common("~/.warp_cli/.mcp.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["warp"],
                label: "Warp Agent CLI",
            },
        ],
        skill_owned: &[SkillSource {
            path: common("~/.warp/skills"),
            owners: &["warp"],
            label: "Warp",
        }],
        provider_owned: &[
            ProviderSource {
                path: macos("~/.warp/settings.toml"),
                format: ProviderFormat::WarpToml,
                agent: "warp",
                auth_path: None,
                label: "Warp",
            },
            ProviderSource {
                path: linux("~/.config/warp-terminal/settings.toml"),
                format: ProviderFormat::WarpToml,
                agent: "warp",
                auth_path: None,
                label: "Warp",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // Meta's Muse agent app keeps no global config on disk: its settings live in
    // user defaults and its MCP servers come from a project `.mcp.json`, which is
    // out of scope. The bundle is the only honest signal.
    Harness {
        id: "muse",
        name: "Muse",
        kind: AgentKind::Desktop,
        bins: &[],
        // Muse Code keeps its settings and skill roots under ~/.config/muse
        // (XDG on macOS and Linux too).
        roots: &[unix(".config/muse")],
        app: "Muse",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: unix("~/.config/muse/settings.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["muse"],
            label: "Muse",
        }],
        skill_owned: &[SkillSource {
            path: unix("~/.config/muse/skills"),
            owners: &["muse"],
            label: "Muse",
        }],
        provider_owned: &[
            // Muse's provider is always Meta AI; the Chrome-bridge config the app
            // writes at setup is the local evidence (its secret is never read out).
            ProviderSource {
                path: macos("~/Library/Application Support/Muse/ChromeBridge/config.json"),
                format: ProviderFormat::MuseJson,
                agent: "muse",
                auth_path: None,
                label: "Muse",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // Nod runs a local VM (Lima) per install and keeps its settings and skills
    // inside it, so there is no config file on this side. Its MCP connections
    // are the exception: the profile's PostgreSQL database holds them, and
    // `MCP_DB_SOURCES` reads that table.
    Harness {
        id: "nod",
        name: "Nod",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[],
        app: "Nod",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[
            // Nod's model connections share its profile Postgres with its MCP
            // connections; the reader queries only while Nod runs.
            ProviderSource {
                path: macos("~/Library/Application Support/nod/profiles/local/database/data"),
                format: ProviderFormat::NodDb,
                agent: "nod",
                auth_path: None,
                label: "Nod",
            },
            ProviderSource {
                path: linux("~/.var/app/io.n8n.Nod/config/nod/profiles/local/database/data"),
                format: ProviderFormat::NodDb,
                agent: "nod",
                auth_path: None,
                label: "Nod",
            },
            ProviderSource {
                path: windows("AppData/Roaming/nod/profiles/local/database/data"),
                format: ProviderFormat::NodDb,
                agent: "nod",
                auth_path: None,
                label: "Nod",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // Freebuff's desktop app and its CLI are separate installs with separate
    // configuration, so they are separate agents rather than two surfaces.
    Harness {
        id: "freebuff",
        name: "Freebuff Desktop",
        kind: AgentKind::Desktop,
        bins: &[],
        // Its approval and connection state lives here; the folder is also
        // the config-only signal when the app bundle is missing. The server
        // definitions themselves are in the shared `~/.agents/mcp.json`.
        roots: &[unix(".freebuff")],
        app: "Freebuff",
        linux_app: "Freebuff",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // The app keeps its data under Application Support on macOS, under
        // ~/.config on Linux; ~/.config/freebuff-desktop is the CLI's desktop state.
        desktop_roots: &[
            macos("Library/Application Support/Freebuff"),
            linux(".config/Freebuff"),
            linux(".config/freebuff-desktop"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[("freebuff-desktop", "freebuff")],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[
            // Freebuff (app and CLI alike) runs on Manicode's cloud; the account
            // credential's presence is the configuration.
            ProviderSource {
                path: common("~/.config/manicode/credentials.json"),
                format: ProviderFormat::FreebuffJson,
                agent: "freebuff",
                auth_path: None,
                label: "Freebuff Desktop",
            },
            // Freebuff BYOK connections (shared store, app and CLI) and the
            // managed-catalog selection in Manicode settings. Codebuff shares
            // the account store; its BYOK surface is unverified, so only the
            // account credential source below covers it.
            ProviderSource {
                path: common("~/.config/freebuff/byok/connections.json"),
                format: ProviderFormat::FreebuffByokJson,
                agent: "freebuff",
                auth_path: None,
                label: "Freebuff Desktop",
            },
            ProviderSource {
                path: common("~/.config/manicode/settings.json"),
                format: ProviderFormat::ManagedJson,
                agent: "freebuff",
                auth_path: None,
                label: "Freebuff Desktop",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "freebuff-cli",
        name: "Freebuff CLI",
        kind: AgentKind::Cli,
        bins: &["freebuff"],
        roots: &[common(".config/manicode")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[("freebuff", "freebuff-cli")],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[
            ProviderSource {
                path: common("~/.config/manicode/credentials.json"),
                format: ProviderFormat::FreebuffJson,
                agent: "freebuff-cli",
                auth_path: None,
                label: "Freebuff CLI",
            },
            ProviderSource {
                path: common("~/.config/freebuff/byok/connections.json"),
                format: ProviderFormat::FreebuffByokJson,
                agent: "freebuff-cli",
                auth_path: None,
                label: "Freebuff CLI",
            },
            ProviderSource {
                path: common("~/.config/manicode/settings.json"),
                format: ProviderFormat::ManagedJson,
                agent: "freebuff-cli",
                auth_path: None,
                label: "Freebuff CLI",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "antigravity-cli",
        name: "Antigravity",
        kind: AgentKind::Cli,
        bins: &["agy", "~/.local/bin/agy"],
        // agy superseded Gemini CLI and reads the `.gemini` home: the App,
        // IDE and CLI share its profile, and this row owns the root.
        roots: &[common(".gemini")],
        app: "Antigravity",
        linux_app: "Antigravity",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[common(".gemini/antigravity")],
        vendor_mcp_cli: Some("agy"),
        usage_aliases: &[],
        mcp_owned: &[
            // Antigravity (App, IDE and CLI) reads global MCP servers from this
            // profile, not from the legacy inline `mcpServers` in settings.json.
            McpSource {
                path: common("~/.gemini/config/mcp_config.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["antigravity-cli"],
                label: "Antigravity",
            },
            // The App keeps its own surface file; on the audit host it is a
            // symlink to the shared profile, which the MCP reader dedupes.
            McpSource {
                path: common("~/.gemini/antigravity/mcp_config.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["antigravity-cli"],
                label: "Antigravity",
            },
        ],
        skill_owned: &[
            // Antigravity CLI (agy) reads two skill directories: the one Gemini CLI
            // used, and its own under the shared `.gemini` config directory.
            SkillSource {
                path: common("~/.gemini/skills"),
                owners: &["antigravity-cli"],
                label: "Antigravity",
            },
            SkillSource {
                path: common("~/.gemini/config/skills"),
                owners: &["antigravity-cli"],
                label: "Antigravity",
            },
            // The CLI-only library; config/skills and ~/.gemini/skills are declared above.
            SkillSource {
                path: common("~/.gemini/antigravity-cli/skills"),
                owners: &["antigravity-cli"],
                label: "Antigravity",
            },
            // The App's per-surface skill directory under the shared profile.
            SkillSource {
                path: common("~/.gemini/antigravity/skills"),
                owners: &["antigravity-cli"],
                label: "Antigravity",
            },
        ],
        provider_owned: &[
            // Antigravity's own settings file; the legacy Gemini CLI file
            // `~/.gemini/settings.json` belongs to the `gemini` row.
            ProviderSource {
                path: common("~/.gemini/antigravity-cli/settings.json"),
                format: ProviderFormat::AntigravityJson,
                agent: "antigravity-cli",
                auth_path: None,
                label: "Antigravity",
            },
        ],
        plugin_owned: &[
            // Antigravity CLI (agy) reads the shared `.gemini` profile plugins,
            // one directory per installed plugin. A plugin's own skills/ is not
            // a plugin row.
            PluginSource {
                path: common("~/.gemini/config/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["antigravity-cli"],
                label: "Antigravity",
            },
        ],
        hook_owned: &[
            // agy reads `~/.gemini/config/hooks.json`, a top-level map of hook sets.
            // `~/.gemini/settings.json` is Gemini CLI's file, not agy's.
            HookSource {
                path: common("~/.gemini/config/hooks.json"),
                format: HookFormat::JsonHookSet,
                keys: &[],
                ignore: &[],
                owners: &["antigravity-cli"],
                label: "Antigravity",
            },
        ],
    },
    Harness {
        id: "gemini",
        name: "Gemini CLI",
        kind: AgentKind::Cli,
        bins: &["gemini"],
        // Legacy Gemini CLI reads the same `~/.gemini` home as Antigravity,
        // which owns the root. Gemini declares no root so the rows never
        // detect each other by directory presence; it detects by binary only.
        // Its own settings file still sits under the shared root.
        roots: &[],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.gemini/settings.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["gemini"],
            label: "Gemini CLI",
        }],
        skill_owned: &[],
        provider_owned: &[ProviderSource {
            path: common("~/.gemini/settings.json"),
            format: ProviderFormat::GeminiSettings,
            agent: "gemini",
            auth_path: None,
            label: "Gemini CLI",
        }],
        plugin_owned: &[PluginSource {
            path: common("~/.gemini/extensions"),
            format: PluginFormat::Directory,
            keys: &[],
            disabled_keys: &[],
            ignore: &[],
            manifest: Some("gemini-extension.json"),
            default_enabled: None,
            owners: &["gemini"],
            label: "Gemini CLI",
        }],
        hook_owned: &[HookSource {
            path: common("~/.gemini/settings.json"),
            format: HookFormat::JsonNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["gemini"],
            label: "Gemini CLI",
        }],
    },
    // Jcode Desktop (the same project as the CLI: jcode.sh / 1jehuang) ships
    // `Jcode.app` on macOS and `Name=Jcode` on Linux. It reads
    // `~/.jcode/config.toml` (`[desktop]` section) and bundles the CLI; no
    // separate app config root is documented.
    Harness {
        id: "jcode",
        name: "Jcode",
        kind: AgentKind::Cli,
        bins: &["jcode"],
        roots: &[common(".jcode")],
        app: "Jcode",
        linux_app: "Jcode",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // Jcode accepts the canonical `mcpServers` key and its historical `servers`.
            McpSource {
                path: common("~/.jcode/mcp.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["jcode"],
                label: "Jcode",
            },
        ],
        skill_owned: &[SkillSource {
            path: common("~/.jcode/skills"),
            owners: &["jcode"],
            label: "Jcode",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.jcode/config.toml"),
            format: ProviderFormat::CodexToml,
            agent: "jcode",
            auth_path: None,
            label: "Jcode",
        }],
        plugin_owned: &[],
        hook_owned: &[HookSource {
            path: common("~/.jcode/config.toml"),
            format: HookFormat::TomlFlat,
            keys: &["hooks"],
            ignore: &[],
            owners: &["jcode"],
            label: "Jcode",
        }],
    },
    Harness {
        id: "omp",
        name: "Oh-My-Pi",
        kind: AgentKind::Cli,
        bins: &["omp"],
        roots: &[common(".omp")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.omp/agent/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["omp"],
            label: "Oh-My-Pi",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.omp/agent/skills"),
            owners: &["omp"],
            label: "Oh-My-Pi",
        }],
        provider_owned: &[
            // Oh-My-Pi writes Pi's shape as YAML, and keeps its configured providers
            // as credentials in the agent database beside it.
            ProviderSource {
                path: common("~/.omp/agent/models.yml"),
                format: ProviderFormat::PiYaml,
                agent: "omp",
                auth_path: None,
                label: "Oh-My-Pi",
            },
            ProviderSource {
                path: common("~/.omp/agent/agent.db"),
                format: ProviderFormat::OmpDb,
                agent: "omp",
                auth_path: None,
                label: "Oh-My-Pi",
            },
        ],
        plugin_owned: &[
            PluginSource {
                path: common("~/.omp/agent/extensions"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["omp"],
                label: "Oh-My-Pi",
            },
            PluginSource {
                path: common("~/.omp/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["omp"],
                label: "Oh-My-Pi",
            },
        ],
        hook_owned: &[],
    },
    Harness {
        id: "smallcode",
        name: "Smallcode",
        kind: AgentKind::Cli,
        bins: &["smallcode"],
        roots: &[unix(".config/smallcode"), common(".smallcode")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: unix("~/.config/smallcode/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["smallcode"],
            label: "Smallcode",
        }],
        skill_owned: &[
            SkillSource {
                path: common("~/.smallcode/skills"),
                owners: &["smallcode"],
                label: "Smallcode",
            },
            SkillSource {
                path: unix("~/.config/smallcode/skills"),
                owners: &["smallcode"],
                label: "Smallcode",
            },
        ],
        provider_owned: &[ProviderSource {
            path: unix("~/.config/smallcode/config.toml"),
            format: ProviderFormat::CodexToml,
            agent: "smallcode",
            auth_path: None,
            label: "Smallcode",
        }],
        plugin_owned: &[
            PluginSource {
                path: common("~/.smallcode/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["smallcode"],
                label: "SmallCode",
            },
            PluginSource {
                path: unix(".config/smallcode/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["smallcode"],
                label: "SmallCode",
            },
        ],
        hook_owned: &[],
    },
    // Augure ships two harnesses with separate engines: the CLI is derived from
    // Codex and keeps its Codex-style state in ~/.augure, while the desktop app
    // runs a Hermes Agent engine and keeps its own data under Application
    // Support. They are separate agents, not two surfaces of one install.
    Harness {
        id: "augure-cli",
        name: "Augure CLI",
        kind: AgentKind::Cli,
        bins: &["augure", "~/.local/bin/augure"],
        roots: &[unix(".augure")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[("augure-code", "augure-cli")],
        mcp_owned: &[
            // Augure CLI is a Codex fork and keeps the same `[mcp_servers]` tables.
            McpSource {
                path: common("~/.augure/config.toml"),
                format: McpFormat::Toml,
                key: "mcp_servers",
                owners: &["augure-cli"],
                label: "Augure CLI",
            },
        ],
        skill_owned: &[
            // The Codex-derived CLI keeps its skills inside its own state directory,
            // with its built-ins under `.system`; it also reads the shared hub.
            SkillSource {
                path: unix("~/.augure/skills"),
                owners: &["augure-cli"],
                label: "Augure CLI",
            },
        ],
        provider_owned: &[ProviderSource {
            path: unix("~/.augure/config.toml"),
            format: ProviderFormat::CodexToml,
            agent: "augure-cli",
            auth_path: Some(unix("~/.augure/augure-auth.json")),
            label: "Augure CLI",
        }],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "augure-desktop",
        name: "Augure Desktop",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[
            macos("Library/Application Support/Augure"),
            macos(".augure-desktop"),
        ],
        app: "Augure",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // Augure Desktop runs a Hermes engine, whose servers are `mcp_servers:`.
            McpSource {
                path: macos("~/.augure-desktop/config.yaml"),
                format: McpFormat::Yaml,
                key: "mcp_servers",
                owners: &["augure-desktop"],
                label: "Augure Desktop",
            },
        ],
        skill_owned: &[
            // The desktop app runs a Hermes engine with its own home-level data, and
            // lays its skill library out as category folders.
            SkillSource {
                path: macos("~/.augure-desktop/skills"),
                owners: &["augure-desktop"],
                label: "Augure Desktop",
            },
        ],
        provider_owned: &[
            // Augure Desktop is a Hermes-shaped app: same model/providers keys.
            ProviderSource {
                path: common("~/.augure-desktop/config.yaml"),
                format: ProviderFormat::HermesYaml,
                agent: "augure-desktop",
                auth_path: None,
                label: "Augure Desktop",
            },
        ],
        plugin_owned: &[
            // Augure Desktop's roots are macOS-only (registry/agents.rs), so these
            // sources are macos(...) too; a common(...) path would fail the ownership
            // test on Linux and Windows.
            PluginSource {
                path: macos("~/.augure-desktop/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["augure-desktop"],
                label: "Augure Desktop",
            },
            PluginSource {
                path: macos("~/.augure-desktop/desktop-plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["augure-desktop"],
                label: "Augure Desktop",
            },
        ],
        hook_owned: &[],
    },
    Harness {
        id: "unsloth",
        name: "Unsloth",
        kind: AgentKind::Desktop,
        bins: &["unsloth"],
        roots: &[common(".unsloth")],
        app: "Unsloth",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[macos("Library/Application Support/ai.unsloth.studio")],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[
            // Unsloth Studio's provider table.
            ProviderSource {
                path: common("~/.unsloth/studio/studio.db"),
                format: ProviderFormat::UnslothDb,
                agent: "unsloth",
                auth_path: None,
                label: "Unsloth",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "hanzo",
        name: "Hanzo",
        kind: AgentKind::Cli,
        bins: &["hanzo"],
        // ~/.hanzo is the product home; ~/.code is the CODE_HOME its skill
        // docs still name for the Codex-derived engine.
        roots: &[common(".hanzo"), common(".code")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[
            SkillSource {
                path: common("~/.hanzo/dev/skills"),
                owners: &["hanzo"],
                label: "Hanzo",
            },
            // The Codex-derived engine's documented CODE_HOME skill root.
            SkillSource {
                path: common("~/.code/skills"),
                owners: &["hanzo"],
                label: "Hanzo",
            },
        ],
        provider_owned: &[ProviderSource {
            path: common("~/.hanzo/settings.json"),
            format: ProviderFormat::ManagedJson,
            agent: "hanzo",
            auth_path: None,
            label: "Hanzo",
        }],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "codebuff",
        name: "Codebuff",
        kind: AgentKind::Cli,
        bins: &["codebuff"],
        roots: &[],
        app: "",
        linux_app: "",
        discontinued: true,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[
            ProviderSource {
                path: common("~/.config/manicode/settings.json"),
                format: ProviderFormat::ManagedJson,
                agent: "codebuff",
                auth_path: None,
                label: "Codebuff",
            },
            ProviderSource {
                path: common("~/.config/manicode/credentials.json"),
                format: ProviderFormat::FreebuffJson,
                agent: "codebuff",
                auth_path: None,
                label: "Codebuff",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // DeepSeek's harness (`dsh`) writes its sessions under `$DSH_HOME`, which
    // defaults to `~/.dsh`; it keeps no MCP or skill configuration to read.
    // DeepSeek Harness is the official Electron desktop app for macOS, Windows
    // x64 and Linux x64 AppImage. It shares `~/.dsh` (`DSH_HOME` not expanded)
    // including `profiles/desktop`; its bundle is `DeepSeek Harness.app` and
    // the Linux entry is `Name=DeepSeek Harness`. UI data is not runtime config.
    Harness {
        id: "deepseek-harness",
        name: "DeepSeek Harness",
        kind: AgentKind::Cli,
        bins: &["dsh"],
        roots: &[common(".dsh")],
        app: "DeepSeek Harness",
        linux_app: "DeepSeek Harness",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[ProviderSource {
            path: common("~/.dsh/settings.yaml"),
            format: ProviderFormat::DshYaml,
            agent: "deepseek-harness",
            auth_path: None,
            label: "DeepSeek Harness",
        }],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // xAI's Grok Build keeps its terminal settings, hooks and skill links in one
    // dot-directory. Its servers are `[mcp_servers.<name>]` tables, the shape the
    // TOML reader already handles for Codex. This row is the terminal Grok
    // Build (TUI); the desktop app is on `cursor`. The Agents Window reads
    // Cursor's MCP file, which is Cursor's.
    Harness {
        id: "grok",
        name: "Grok Build",
        kind: AgentKind::Cli,
        bins: &["grok"],
        roots: &[common(".grok")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // Grok Build keeps its server list in the same file as its hooks and
            // compatibility settings, one `[mcp_servers.<name>]` table per server.
            McpSource {
                path: common("~/.grok/config.toml"),
                format: McpFormat::Toml,
                key: "mcp_servers",
                owners: &["grok"],
                label: "Grok Build",
            },
        ],
        skill_owned: &[
            // Grok Build reads the shared hub and installs links to it here, the same
            // way Forge does; its `[skills] paths` setting can add more directories,
            // which are not declared because the file does not say where they are.
            SkillSource {
                path: common("~/.grok/skills"),
                owners: &["grok"],
                label: "Grok Build",
            },
        ],
        provider_owned: &[
            // Grok Build, Jan, Open Interpreter, Jcode and Smallcode keep
            // Codex-style TOML providers under one of several table spellings; the
            // reader covers the shapes each declares.
            ProviderSource {
                path: common("~/.grok/config.toml"),
                format: ProviderFormat::CodexToml,
                agent: "grok",
                auth_path: None,
                label: "Grok Build",
            },
        ],
        plugin_owned: &[
            // Grok's plugin root also holds the marketplace cache and its index; only
            // the installed plugin directories are rows.
            PluginSource {
                path: common("~/.grok/plugins"),
                format: PluginFormat::Directory,
                keys: &[],
                disabled_keys: &[],
                ignore: &["marketplaces", "known_marketplaces.json"],
                manifest: None,
                default_enabled: None,
                owners: &["grok"],
                label: "Grok",
            },
        ],
        hook_owned: &[
            // Grok's terminal hooks are one `{ "hooks": … }` file per hook under
            // `~/.grok/hooks/`; `config.toml` carries no hook map.
            HookSource {
                path: common("~/.grok/hooks"),
                format: HookFormat::JsonDirectory,
                keys: &["hooks"],
                ignore: &[],
                owners: &["grok"],
                label: "Grok",
            },
        ],
    },
    // MiniMax Code's CLI is `mcode`. Its desktop app bundles the same engine and
    // its app-support folder holds only caches, so this one data directory
    // covers both. The directory is `~/.minimax` on every platform, relocatable
    // through MINIMAX_DATA_DIR, which the scanner does not expand.
    Harness {
        id: "minimax",
        name: "MiniMax Code",
        kind: AgentKind::Cli,
        bins: &["mcode"],
        roots: &[common(".minimax")],
        app: "MiniMax Code",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // MiniMax Code keeps its servers beside its skills in the data directory.
            McpSource {
                path: common("~/.minimax/mcp.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["minimax"],
                label: "MiniMax Code",
            },
        ],
        skill_owned: &[
            // MiniMax Code's installed skills. Its `.builtin-skills` folder is the seed
            // set the app ships and rewrites, not a user library, so it stays out.
            SkillSource {
                path: common("~/.minimax/skills"),
                owners: &["minimax"],
                label: "MiniMax Code",
            },
        ],
        provider_owned: &[
            // MiniMax Code.
            ProviderSource {
                path: common("~/.minimax/config.yaml"),
                format: ProviderFormat::MinimaxYaml,
                agent: "minimax",
                auth_path: None,
                label: "MiniMax Code",
            },
        ],
        plugin_owned: &[PluginSource {
            path: common("~/.minimax/plugins"),
            format: PluginFormat::Directory,
            keys: &[],
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: &["minimax"],
            label: "MiniMax",
        }],
        hook_owned: &[],
    },
    // Devin for Terminal moved its MCP file out of `config.json` in v3000.3. It
    // shares that file with Devin Desktop (the renamed Windsurf), so both own it.
    Harness {
        id: "devin",
        name: "Devin for Terminal",
        kind: AgentKind::Cli,
        bins: &["devin"],
        roots: &[unix(".config/devin"), windows("AppData/Roaming/devin")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[ProviderSource {
            path: common("~/.config/devin/config.json"),
            format: ProviderFormat::ManagedJson,
            agent: "devin",
            auth_path: None,
            label: "Devin for Terminal",
        }],
        plugin_owned: &[],
        hook_owned: &[
            HookSource {
                path: unix(".config/devin/config.json"),
                format: HookFormat::JsonNested,
                keys: &["hooks"],
                ignore: &[],
                owners: &["devin"],
                label: "Devin",
            },
            HookSource {
                path: windows("AppData/Roaming/devin/config.json"),
                format: HookFormat::JsonNested,
                keys: &["hooks"],
                ignore: &[],
                owners: &["devin"],
                label: "Devin",
            },
        ],
    },
    // Tabnine's CLI keeps its settings and its skill library in one agent
    // directory under ~/.tabnine.
    Harness {
        id: "tabnine",
        name: "Tabnine CLI",
        kind: AgentKind::Cli,
        bins: &["tabnine"],
        roots: &[common(".tabnine")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // Tabnine's CLI settings hold the server map beside its other settings.
            McpSource {
                path: common("~/.tabnine/agent/settings.json"),
                format: McpFormat::Json,
                key: "mcpServers",
                owners: &["tabnine"],
                label: "Tabnine CLI",
            },
        ],
        skill_owned: &[SkillSource {
            path: common("~/.tabnine/agent/skills"),
            owners: &["tabnine"],
            label: "Tabnine CLI",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.tabnine/agent/settings.json"),
            format: ProviderFormat::ManagedJson,
            agent: "tabnine",
            auth_path: None,
            label: "Tabnine CLI",
        }],
        plugin_owned: &[PluginSource {
            path: common("~/.tabnine/extensions"),
            format: PluginFormat::Directory,
            keys: &[],
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: &["tabnine"],
            label: "Tabnine",
        }],
        hook_owned: &[HookSource {
            path: common("~/.tabnine/agent/settings.json"),
            format: HookFormat::JsonNested,
            keys: &["hooks"],
            ignore: &[],
            owners: &["tabnine"],
            label: "Tabnine",
        }],
    },
    // Rovo Dev's commands run through Atlassian's `acli`; its user state is one
    // directory.
    Harness {
        id: "rovodev",
        name: "Rovo Dev",
        kind: AgentKind::Cli,
        bins: &["acli"],
        roots: &[common(".rovodev")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.rovodev/mcp.json"),
            format: McpFormat::Json,
            key: "mcpServers",
            owners: &["rovodev"],
            label: "Rovo Dev",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.rovodev/skills"),
            owners: &["rovodev"],
            label: "Rovo Dev",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.rovodev/config.yml"),
            format: ProviderFormat::ManagedYaml,
            agent: "rovodev",
            auth_path: None,
            label: "Rovo Dev",
        }],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // AiderDesk is a desktop app, but its MCP file and skills are plain files
    // in one home directory, so the bundle name is only a detection signal.
    Harness {
        id: "aider-desk",
        name: "AiderDesk",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".aider-desk")],
        app: "AiderDesk",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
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
        ],
        skill_owned: &[SkillSource {
            path: common("~/.aider-desk/skills"),
            owners: &["aider-desk"],
            label: "AiderDesk",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.aider-desk/settings.json"),
            format: ProviderFormat::ArrayProviders,
            agent: "aider-desk",
            auth_path: None,
            label: "AiderDesk",
        }],
        plugin_owned: &[PluginSource {
            path: common("~/.aider-desk/extensions"),
            format: PluginFormat::Directory,
            keys: &[],
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: &["aider-desk"],
            label: "AiderDesk",
        }],
        hook_owned: &[],
    },
    // Interpreter (Interpreter Workstation, Electron) shares
    // ~/.openinterpreter (OIX home, INTERPRETER_HOME when set) with the CLI.
    // Its macOS bundle is Interpreter.app and the Linux entry is
    // Name=Interpreter. Electron UI preferences are not runtime config.
    Harness {
        id: "openinterpreter",
        name: "Open Interpreter",
        kind: AgentKind::Cli,
        bins: &["interpreter"],
        roots: &[common(".openinterpreter")],
        app: "Interpreter",
        linux_app: "Interpreter",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.openinterpreter/config.toml"),
            format: McpFormat::Toml,
            key: "mcp_servers",
            owners: &["openinterpreter"],
            label: "Open Interpreter",
        }],
        skill_owned: &[SkillSource {
            path: common("~/.openinterpreter/skills"),
            owners: &["openinterpreter"],
            label: "Open Interpreter",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.openinterpreter/config.toml"),
            format: ProviderFormat::CodexToml,
            agent: "openinterpreter",
            auth_path: None,
            label: "Open Interpreter",
        }],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // gptme documents only the XDG location, so no Windows directory is
    // guessed for the CLI. The Tauri desktop app runs the same gptme-server
    // against ~/.config/gptme; its macOS bundle and Linux entry are both
    // `gptme`, and its app-only config directory is in `desktop_roots`.
    Harness {
        id: "gptme",
        name: "gptme",
        kind: AgentKind::Cli,
        bins: &["gptme"],
        roots: &[unix(".config/gptme")],
        app: "gptme",
        linux_app: "gptme",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // The gptme desktop app is a Tauri app (identifier org.gptme.tauri) that
        // runs the same gptme-server and reads ~/.config/gptme, declared on the
        // agent above. Its own app-config directory holds only crash-log.jsonl,
        // which is never parsed; it is declared so the macOS and Linux desktop
        // surfaces have an app-only root. Windows has no bundle or desktop-entry
        // signal, and a crash-log-only directory is not an install signal, so no
        // Windows desktop root is declared.
        desktop_roots: &[
            macos("Library/Application Support/org.gptme.tauri"),
            linux(".config/org.gptme.tauri"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // gptme nests its `[[mcp.servers]]` tables under `[mcp]`. The TOML writer
            // does not follow a path, so its rows are read-only.
            McpSource {
                path: unix("~/.config/gptme/config.toml"),
                format: McpFormat::Toml,
                key: "mcp.servers",
                owners: &["gptme"],
                label: "gptme",
            },
            // The local overlay merges into config.toml by server name.
            McpSource {
                path: unix("~/.config/gptme/config.local.toml"),
                format: McpFormat::Toml,
                key: "mcp.servers",
                owners: &["gptme"],
                label: "gptme (local)",
            },
        ],
        skill_owned: &[SkillSource {
            path: unix("~/.config/gptme/skills"),
            owners: &["gptme"],
            label: "gptme",
        }],
        provider_owned: &[
            // gptme merges config.local.toml over config.toml over the read-only
            // config.runtime.toml defaults, and keys from `[[providers]]` / `[env]`
            // or its `credentials.toml` store select both custom and built-in
            // providers. Sources are read in override order so a merged declaration
            // keeps the more specific file as its source.
            ProviderSource {
                path: unix("~/.config/gptme/config.local.toml"),
                format: ProviderFormat::GptmeToml,
                agent: "gptme",
                auth_path: None,
                label: "gptme (local)",
            },
            ProviderSource {
                path: unix("~/.config/gptme/config.toml"),
                format: ProviderFormat::GptmeToml,
                agent: "gptme",
                auth_path: None,
                label: "gptme",
            },
            ProviderSource {
                path: unix("~/.config/gptme/config.runtime.toml"),
                format: ProviderFormat::GptmeToml,
                agent: "gptme",
                auth_path: None,
                label: "gptme (runtime)",
            },
            ProviderSource {
                path: unix("~/.config/gptme/credentials.toml"),
                format: ProviderFormat::GptmeCredentialsToml,
                agent: "gptme",
                auth_path: None,
                label: "gptme (credentials)",
            },
        ],
        plugin_owned: &[
            // gptme's `plugins.enabled` filters the plugins discovered on its
            // configured `plugins.paths`; those paths are user-chosen and out of
            // scope, so only the names the filter enables are known here.
            PluginSource {
                path: unix(".config/gptme/config.toml"),
                format: PluginFormat::TomlAllowList,
                keys: &["plugins.enabled"],
                disabled_keys: &[],
                ignore: &[],
                manifest: None,
                default_enabled: None,
                owners: &["gptme"],
                label: "gptme",
            },
        ],
        hook_owned: &[],
    },
    // OpenClaw ships desktop companions that share ~/.openclaw with the CLI:
    // the native macOS menu bar app `OpenClaw.app`, the Linux Tauri companion
    // with entry `Name=OpenClaw` (identifier ai.openclaw.linux), and the
    // separate Windows Hub (`OpenClaw Companion`, data dir OpenClawTray).
    // Windows has no bundle or entry signal, so the Hub root only shows it as
    // config-only. The opt-in macOS Tauri test build `OpenClaw-Tauri` is not
    // declared.
    Harness {
        id: "openclaw",
        name: "OpenClaw",
        kind: AgentKind::Cli,
        bins: &["openclaw"],
        roots: &[common(".openclaw")],
        app: "OpenClaw",
        linux_app: "OpenClaw",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // Shared ~/.openclaw stays on the row above; these app-only roots hold
        // macOS client state and Linux Tauri data, plus the Windows Hub data.
        desktop_roots: &[
            macos("Library/Application Support/OpenClaw"),
            linux(".config/ai.openclaw.linux"),
            linux(".local/share/ai.openclaw.linux"),
            windows("AppData/Roaming/OpenClawTray"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            // OpenClaw writes JSON5, so comments and trailing commas are stripped
            // before parsing, and its servers sit under the nested `mcp.servers` key.
            McpSource {
                path: common("~/.openclaw/openclaw.json"),
                format: McpFormat::Jsonc,
                key: "mcp.servers",
                owners: &["openclaw"],
                label: "OpenClaw",
            },
        ],
        skill_owned: &[SkillSource {
            path: common("~/.openclaw/skills"),
            owners: &["openclaw"],
            label: "OpenClaw",
        }],
        provider_owned: &[ProviderSource {
            path: common("~/.openclaw/openclaw.json"),
            format: ProviderFormat::PiModels,
            agent: "openclaw",
            auth_path: None,
            label: "OpenClaw",
        }],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "raycast",
        name: "Raycast",
        kind: AgentKind::Desktop,
        // No CLI of its own; the launcher is the product.
        bins: &[],
        // The same path on macOS and Windows; Raycast ignores XDG_CONFIG_HOME.
        roots: &[common(".config/raycast")],
        app: "Raycast",
        // Raycast ships for Mac, Windows and iOS, not Linux.
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[
            // Raycast's own skills folder. Its other documented defaults are the
            // shared hub, Claude's directory and ~/.config/agents/skills, which are
            // recorded as shared readers, not as a second Raycast source.
            SkillSource {
                path: common("~/.config/raycast/skills"),
                owners: &["raycast"],
                label: "Raycast",
            },
        ],
        provider_owned: &[
            // Raycast's custom model providers; Raycast watches the file.
            ProviderSource {
                path: common("~/.config/raycast/ai/providers.yaml"),
                format: ProviderFormat::RaycastYaml,
                agent: "raycast",
                auth_path: None,
                label: "Raycast",
            },
        ],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // Sourcegraph Cody reaches EOL on 31 January 2027
    // (https://sourcegraph.com/blog/sunsetting-cody-future-of-code-intelligence).
    // Keep `discontinued: false` until 1 February 2027; then flip it so a scan
    // reports Cody only while ~/.sourcegraph still exists. Cody is distinct from
    // Amp. MCP is declared only for the vendor-documented stores:
    // ~/.sourcegraph/cody_settings.json (JetBrains/CLI fallback, HOCON parsed by
    // Typesafe Config) and the `cody.mcpServers` key in VS Code user settings.
    // The wrong guess ~/.sourcegraph/cody/mcp.json is deliberately absent.
    // Cody documents no user-level skills, providers, plugins or hooks.
    Harness {
        id: "cody",
        name: "Sourcegraph Cody",
        kind: AgentKind::Cli,
        bins: &["cody"],
        roots: &[common(".sourcegraph")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[
            McpSource {
                path: common("~/.sourcegraph/cody_settings.json"),
                format: McpFormat::Hocon,
                key: "cody.mcpServers",
                owners: &["cody"],
                label: "Sourcegraph Cody",
            },
            McpSource {
                path: macos("~/Library/Application Support/Code/User/settings.json"),
                format: McpFormat::Jsonc,
                key: "cody.mcpServers",
                owners: &["cody"],
                label: "Sourcegraph Cody",
            },
            McpSource {
                path: linux("~/.config/Code/User/settings.json"),
                format: McpFormat::Jsonc,
                key: "cody.mcpServers",
                owners: &["cody"],
                label: "Sourcegraph Cody",
            },
            McpSource {
                path: windows("AppData/Roaming/Code/User/settings.json"),
                format: McpFormat::Jsonc,
                key: "cody.mcpServers",
                owners: &["cody"],
                label: "Sourcegraph Cody",
            },
        ],
        skill_owned: &[],
        provider_owned: &[],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // T3 Code's desktop app, `t3` CLI/server and web UI share one `<t3-home>`
    // (default ~/.t3, state in ~/.t3/userdata), so this is one row rather than
    // an app/CLI pair. `bins` stays empty per issue #15; detection is the root
    // and the app bundle / Linux desktop entry. The product is beta today, and
    // its current official bundle and Linux entry are literally named
    // "T3 Code (Beta)" (apps/desktop/package.json, DesktopEnvironment.ts); the
    // date-checked AUR stable package writes "T3 Code". Revisit both signals at
    // 1.0. Its own surfaces:
    // - MCP: ~/.t3/userdata/settings.json `mcpServers` (saved transport shape
    //   or flat docs shape; see McpFormat::T3Json)
    // - orchestration: roles harness + orchestrator. Hosted agents are capability
    //   hosts from vendor docs and configured hosts from `providerInstances`
    //   (opencode, antigravity). `antigravity` maps to the `antigravity-cli` row,
    //   which owns Antigravity.app; T3 starts that CLI driver.
    // - skills: hosted provider CLIs load their own; `disabledSkills` is a
    //   hide-list, not an owned skill directory (not read)
    // - providers: hosted agents keep their sign-ins; T3's secret store
    //   ~/.t3/userdata/secrets/ is opaque and never read
    // - no user-level plugin or hook file
    Harness {
        id: "t3code",
        name: "T3 Code",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".t3")],
        app: "T3 Code (Beta)",
        linux_app: "T3 Code (Beta)",
        discontinued: false,
        roles: BOTH,
        hosts: &["claude", "codex", "opencode", "antigravity-cli"],
        host_sources: &[HostSource {
            path: common("~/.t3/userdata/settings.json"),
            format: HostFormat::ProviderInstances,
        }],
        // Packaged Electron writes userData to Application Support/t3code-v2
        // (DesktopUserData.ts); issue #15 observed the product-named beta
        // folder on macOS. Both are app-owned macOS state roots; Windows app
        // data (%APPDATA%\\t3code-v2) is not declared separately from ~/.t3.
        desktop_roots: &[
            macos("Library/Application Support/t3code-v2"),
            macos("Library/Application Support/T3 Code (Beta)"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.t3/userdata/settings.json"),
            format: McpFormat::T3Json,
            key: "mcpServers",
            owners: &["t3code"],
            label: "T3 Code",
        }],
        skill_owned: &[],
        provider_owned: &[],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // Paseo's desktop app, CLI/daemon and mobile client share one daemon home,
    // `$PASEO_HOME` (default ~/.paseo), so this is one row rather than an app
    // and CLI pair. `bins` stays empty per issue #14; detection is the root and
    // the Paseo app bundle / Linux `Name=Paseo` entry. Paseo hosts other agents
    // whose own files keep their owners. Its own surfaces:
    // - plugins: ~/.paseo/config.json `plugins` map, gated by `pluginsEnabled`
    // - skills: no user skill source; Paseo installs its bundled orchestration
    //   skills into hosted agents' hubs (~/.agents/skills, ~/.claude/skills,
    //   ~/.gemini/config/skills) and does not read user skills there
    // - no user-level MCP server list, hooks (plugin code only), or provider
    //   source (hosted agents keep their credentials).
    // Orchestration: roles harness + orchestrator. Hosted agents are capability
    // hosts from vendor docs and configured hosts from `agents.providers` keys
    // (`omp` enabled on this machine). One provider key maps to one registry row.
    Harness {
        id: "paseo",
        name: "Paseo",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".paseo")],
        app: "Paseo",
        linux_app: "Paseo",
        discontinued: false,
        roles: BOTH,
        hosts: &[
            "claude",
            "codex",
            "copilot",
            "opencode",
            "pi",
            "omp",
            "antigravity-cli",
            "vibe",
            "muse",
        ],
        host_sources: &[HostSource {
            path: common("~/.paseo/config.json"),
            format: HostFormat::AgentProviders,
        }],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[],
        plugin_owned: &[PluginSource {
            path: common("~/.paseo/config.json"),
            format: PluginFormat::PaseoJson,
            keys: &["plugins"],
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: &["paseo"],
            label: "Paseo",
        }],
        hook_owned: &[],
    },
    // FreeMilk (freemilk.ai, formerly Milq and PhoneCode) is one Mac Catalyst
    // app whose iPhone build shares the same account; there is no CLI, so
    // `bins` is empty and detection is the data root and the app bundle. Its
    // own surfaces (read from the installed app 2.6.0 on 2026-12-26; the
    // vendor publishes no developer documentation):
    // - MCP: ~/Library/Application Support/FreeMilk/PCIntegrations/integrations.json
    //   is a JSON array of integrations; `kind` is an object of one member
    //   (`mcp`, `http` or `device`) and only `mcp` entries are remote servers,
    //   addressed by `kind.mcp.server.url` (see McpFormat::FreeMilkJson).
    //   Read-only, and no secret is in the file: `auth` names header only, and
    //   sign-in tokens and API keys live in the macOS Keychain.
    // - skills: ~/Library/Application Support/FreeMilk/PCSkills holds the
    //   user's own added skills; the app also reads ~/.claude/skills
    //   ("Claude Skills") and ~/.codex/skills with ~/.agents/skills ("Codex
    //   Skills") behind its own switches, which are UserDefaults values and
    //   not read here.
    // - the 33 skills it always ships (game 29, game3d 3, ios 1) are three
    //   flat category folders inside the app bundle, declared as built-in
    //   sources under the bundle's desktop root; the app has no switch for them.
    // - providers: the FreeMilk account and an optional OpenAI sign-in keep
    //   their tokens in the Keychain; there is no local provider list.
    // - no user-level plugin or hook file.
    Harness {
        id: "freemilk",
        name: "FreeMilk",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[macos("Library/Application Support/FreeMilk")],
        app: "FreeMilk",
        // Mac and iPhone only; no Linux build is published yet.
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // The app bundle holds FreeMilk's shipped skill library (read as
        // built-ins) and the data directory holds PCSkills and the
        // integrations list; both are declared, because `desktop_roots`
        // replaces `roots` for the desktop surface and the built-in sources
        // must sit under one of the agent's roots.
        desktop_roots: &[
            macos("Library/Application Support/FreeMilk"),
            macos("/Applications/FreeMilk.app"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: macos("~/Library/Application Support/FreeMilk/PCIntegrations/integrations.json"),
            format: McpFormat::FreeMilkJson,
            key: "",
            owners: &["freemilk"],
            label: "FreeMilk",
        }],
        skill_owned: &[SkillSource {
            path: macos("~/Library/Application Support/FreeMilk/PCSkills"),
            owners: &["freemilk"],
            label: "FreeMilk",
        }],
        provider_owned: &[],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // Zero (zero.twigpine.com, Twigpine; MIT) is a Go terminal agent. Paths were
    // read from the installed 0.15.1 binary on 2026-12-30; Unix only for now
    // (Windows paths were not probed). Its MCP list includes two compiled-in
    // defaults (`exa` on, `aimlapi` off) that are not in config.json.
    Harness {
        id: "zero",
        name: "Zero",
        kind: AgentKind::Cli,
        bins: &["zero"],
        roots: &[unix(".config/zero"), unix(".local/share/zero")],
        app: "",
        linux_app: "",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: unix("~/.config/zero/config.json"),
            format: McpFormat::ZeroJson,
            key: "mcp.servers",
            owners: &["zero"],
            label: "Zero",
        }],
        skill_owned: &[SkillSource {
            path: unix("~/.local/share/zero/skills"),
            owners: &["zero"],
            label: "Zero",
        }],
        provider_owned: &[ProviderSource {
            path: unix("~/.config/zero/config.json"),
            format: ProviderFormat::ZeroJson,
            agent: "zero",
            auth_path: None,
            label: "Zero",
        }],
        plugin_owned: &[PluginSource {
            path: unix("~/.config/zero/plugins"),
            format: PluginFormat::ZeroDirectory,
            keys: &[],
            disabled_keys: &[],
            ignore: &["plugins.lock", ".zero-install.lock"],
            manifest: Some("plugin.json"),
            default_enabled: None,
            owners: &["zero"],
            label: "Zero",
        }],
        hook_owned: &[HookSource {
            path: unix("~/.config/zero/hooks.json"),
            format: HookFormat::ZeroJson,
            keys: &["hooks"],
            ignore: &[],
            owners: &["zero"],
            label: "Zero",
        }],
    },
    // LM Studio (`LM Studio.app`, ai.elementlabs.lmstudio) and Bionic
    // (`Bionic.app`, ai.elementlabs.bionic) share one LM Studio home. Both keep
    // their own subtree and primary configs; see docs/mcps.md. The default home is
    // ~/.lmstudio; `~/.lmstudio-home-pointer` relocates it when present.
    Harness {
        id: "lmstudio",
        name: "LM Studio",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".lmstudio")],
        app: "LM Studio",
        linux_app: "LM-Studio", // published .desktop Name= (hyphenated)
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // `desktop_roots` replaces `roots` for the desktop surface, so the
        // shared home is repeated here beside the macOS app-only directory.
        desktop_roots: &[
            common(".lmstudio"),
            macos("Library/Application Support/LM Studio"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[SkillSource {
            path: common("~/.lmstudio/skills"),
            owners: &["lmstudio"],
            label: "LM Studio",
        }],
        provider_owned: &[],
        plugin_owned: &[],
        hook_owned: &[],
    },
    Harness {
        id: "bionic",
        name: "Bionic",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".lmstudio/apps/bionic")],
        app: "Bionic",
        linux_app: "Bionic",
        discontinued: false,
        roles: HARNESS_ONLY,
        hosts: &[],
        host_sources: &[],
        // `desktop_roots` replaces `roots` for the desktop surface, so the
        // shared home is repeated here beside the macOS app-only directory.
        desktop_roots: &[
            common(".lmstudio/apps/bionic"),
            macos("Library/Application Support/Bionic"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[McpSource {
            path: common("~/.lmstudio/apps/bionic/.internal/ng-mcp.json"),
            format: McpFormat::BionicJson,
            key: "servers",
            owners: &["bionic"],
            label: "Bionic",
        }],
        skill_owned: &[],
        provider_owned: &[ProviderSource {
            path: common("~/.lmstudio/apps/bionic/external-api-models.json"),
            format: ProviderFormat::BionicJson,
            agent: "bionic",
            auth_path: None,
            label: "Bionic",
        }],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // CodeNomad is a desktop app that runs OpenCode. It owns no agent config
    // list: `~/.config/codenomad/config.yaml` holds server settings only and
    // `runtime.json` holds an attach token that is never read. Its orchestration
    // relation is capability only; OpenCode's own row owns the OpenCode config,
    // and there is no Shared Readers entry (spike 162 decision).
    Harness {
        id: "codenomad",
        name: "CodeNomad",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".config/codenomad")],
        app: "CodeNomad",
        linux_app: "",
        discontinued: false,
        roles: &[AgentRole::Orchestrator],
        hosts: &["opencode"],
        host_sources: &[],
        // The common config root keeps config-only detection on every
        // platform; the app-support directory is the macOS desktop root.
        desktop_roots: &[
            common(".config/codenomad"),
            macos("Library/Application Support/CodeNomad"),
        ],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // OpenChamber is a desktop app that provides an OpenCode session UI and runs
    // OpenCode. Its `~/.config/openchamber/settings.json` root holds app
    // settings only (issue #19); it owns no MCP, skills, providers, plugins or
    // hooks list, has no Shared Readers entry and declares no host source until
    // local evidence of a configured hosted agent exists. Linux and Windows
    // install signals are not verified, so only the macOS bundle is declared.
    Harness {
        id: "openchamber",
        name: "OpenChamber",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".config/openchamber")],
        app: "OpenChamber",
        linux_app: "",
        discontinued: false,
        roles: &[AgentRole::Orchestrator],
        hosts: &["opencode"],
        host_sources: &[],
        desktop_roots: &[common(".config/openchamber")],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[],
        provider_owned: &[],
        plugin_owned: &[],
        hook_owned: &[],
    },
    // Intent (intentapp.dev, SHV Labs; formerly Intent by Augment) is a free
    // desktop orchestrator that runs other agent harnesses. It has its own
    // row; `augment` keeps `~/.augment` (Auggie CLI). `~/.intent` is the user
    // tier: skills at `~/.intent/skills`, plugin folders at
    // `~/.intent/plugins/<name>/` and the daemon-owned enabled registry at
    // `~/.intent/plugins.json` (`{plugins: {[name]: {enabled, ...}}}`). Its
    // other surfaces:
    // - MCP: `mcp.servers` lives in the secrets file `~/intent/.secrets.json`
    //   (a 0600 flat JSON secret store), never read; recorded in
    //   `OPAQUE_MCP_SOURCES` so the count is unknown, never zero.
    // - providers: the daemon `config.toml` holds only enabled flags, order
    //   and CLI paths, with no credentials; the hosted agents keep their own
    //   sign-ins. No provider source.
    // - hooks: no user-level hook file documented.
    // Binding: `Intent.app` on macOS and `Name=Intent` on Linux (alpha); the
    // Windows build has no verified bundle or entry signal, so detection
    // there is config-only. Hosts are the providers the vendor docs list;
    // `host_sources` stays empty because no configured-hosts file is read.
    Harness {
        id: "intent",
        name: "Intent",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".intent")],
        app: "Intent",
        linux_app: "Intent",
        discontinued: false,
        roles: &[AgentRole::Orchestrator],
        hosts: &[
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
        ],
        host_sources: &[],
        desktop_roots: &[],
        vendor_mcp_cli: None,
        usage_aliases: &[],
        mcp_owned: &[],
        skill_owned: &[SkillSource {
            path: common("~/.intent/skills"),
            owners: &["intent"],
            label: "Intent",
        }],
        provider_owned: &[],
        plugin_owned: &[PluginSource {
            path: common("~/.intent/plugins.json"),
            format: PluginFormat::JsonMap,
            keys: &["plugins"],
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: &["intent"],
            label: "Intent",
        }],
        hook_owned: &[],
    },
];
