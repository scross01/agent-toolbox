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

use crate::model::AgentKind;
use crate::platform::{common, linux, macos, unix, windows, ScanPath};

pub struct AgentDef {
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpFormat {
    Json,
    Jsonc,
    Toml,
    /// A YAML mapping of server name to entry.
    Yaml,
    /// A YAML sequence of entries that name themselves; Continue writes this.
    YamlList,
}

impl McpFormat {
    /// Whether `edit` can plan a toggle for a file in this format. The YAML
    /// readers are read-only: rewriting YAML without a comment- and order-
    /// preserving editor would break the write contract.
    pub fn writable(self) -> bool {
        match self {
            McpFormat::Json | McpFormat::Jsonc | McpFormat::Toml => true,
            McpFormat::Yaml | McpFormat::YamlList => false,
        }
    }

    /// Whether a toggle can be planned for a file of this format whose server
    /// map sits under `key`. A bare map (AiderDesk) has no key to upsert under,
    /// and the writers do not follow a dotted key, so both are read-only: the
    /// UI must not offer an edit the editor would refuse.
    pub fn writable_under(self, key: &str) -> bool {
        self.writable() && !key.is_empty() && !key.contains('.')
    }
}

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

/// Vendors that keep their server list in a SQLite database instead of a file.
/// One row per server, with env/args/headers as JSON text columns.
#[derive(Debug)]
pub struct McpDbSource {
    pub path: ScanPath,
    /// Table holding one row per server; see `mcp::read_db` for the columns.
    pub table: &'static str,
    pub owners: &'static [&'static str],
    pub label: &'static str,
}

pub struct SkillSource {
    pub path: ScanPath,
    pub owners: &'static [&'static str],
    pub label: &'static str,
}

impl SkillSource {
    /// Whether this source groups skills into category folders rather than
    /// holding one directory per skill. See `CATALOG_SKILL_SOURCES`.
    pub fn is_catalog(&self) -> bool {
        CATALOG_SKILL_SOURCES.contains(&self.path.raw)
    }
}

pub const AGENTS: &[AgentDef] = &[
    AgentDef {
        id: "claude",
        name: "Claude Code",
        kind: AgentKind::Cli,
        bins: &["claude"],
        roots: &[common(".claude")],
        app: "Claude",
        linux_app: "",
    },
    AgentDef {
        id: "codex",
        name: "Codex",
        kind: AgentKind::Cli,
        bins: &["codex"],
        roots: &[common(".codex")],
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
    },
    AgentDef {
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
    },
    AgentDef {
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
    },
    AgentDef {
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
    },
    AgentDef {
        id: "vibe",
        name: "Mistral Vibe",
        kind: AgentKind::Cli,
        bins: &["vibe"],
        roots: &[common(".vibe")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "poolside",
        name: "Poolside",
        kind: AgentKind::Cli,
        bins: &["pool"],
        roots: &[unix(".config/poolside")],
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
        roots: &[common(".continue")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "ollama",
        name: "Ollama",
        kind: AgentKind::Cli,
        bins: &["ollama"],
        roots: &[common(".ollama")],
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
        roots: &[common(".gemini")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "copilot",
        name: "GitHub Copilot CLI",
        kind: AgentKind::Cli,
        bins: &["copilot"],
        roots: &[common(".copilot")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "qwen",
        name: "Qwen Code",
        kind: AgentKind::Cli,
        bins: &["qwen"],
        roots: &[common(".qwen")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "amp",
        name: "Amp",
        kind: AgentKind::Cli,
        bins: &["amp"],
        roots: &[unix(".local/share/amp"), common(".config/amp")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "aider",
        name: "Aider",
        kind: AgentKind::Cli,
        bins: &["aider"],
        roots: &[common(".aider")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "goose",
        name: "Goose",
        kind: AgentKind::Cli,
        bins: &["goose"],
        // ~/.goose is the older skills directory; both are Goose's own. Windows
        // keeps the app's config under %APPDATA%\Block\goose.
        roots: &[
            unix(".config/goose"),
            windows("AppData/Roaming/Block/goose"),
            common(".goose"),
        ],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "augment",
        name: "Augment",
        kind: AgentKind::Cli,
        bins: &["augment"],
        roots: &[common(".augment")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "cursor",
        name: "Cursor",
        kind: AgentKind::Cli,
        bins: &["cursor-agent"],
        roots: &[common(".cursor")],
        app: "Cursor",
        linux_app: "",
    },
    AgentDef {
        id: "zed",
        name: "Zed",
        kind: AgentKind::IdeExtension,
        bins: &["zed"],
        roots: &[unix(".config/zed"), windows("AppData/Roaming/Zed")],
        app: "Zed",
        linux_app: "",
    },
    AgentDef {
        id: "windsurf",
        name: "Windsurf",
        kind: AgentKind::IdeExtension,
        bins: &[],
        // ~/.codeium/windsurf holds the MCP config and skills on every platform;
        // the IDE's own data is %APPDATA%\Windsurf before the Devin Desktop
        // rename and %APPDATA%\Devin after it, and both are read. The renamed
        // engine also keeps its config and skills in ~/.config/devin on Unix.
        roots: &[
            common(".codeium/windsurf"),
            unix(".config/devin"),
            windows("AppData/Roaming/Windsurf"),
            windows("AppData/Roaming/devin"),
        ],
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
        roots: &[common(".antigravity-ide"), common(".agent")],
        app: "Antigravity",
        linux_app: "",
    },
    AgentDef {
        id: "factory",
        name: "Factory Droid",
        kind: AgentKind::Cli,
        bins: &["droid"],
        roots: &[common(".factory")],
        app: "",
        linux_app: "",
    },
    // Forge keeps everything in one dot-directory: its SQLite conversation
    // store, `.forge.toml` settings and a skills folder that links into the
    // shared hub. It has no MCP configuration to read.
    AgentDef {
        id: "forge",
        name: "Forge",
        kind: AgentKind::Cli,
        bins: &["forge"],
        roots: &[common(".forge")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "kimi",
        name: "Kimi",
        kind: AgentKind::Cli,
        bins: &["kimi"],
        roots: &[common(".kimi"), common(".kimi-code")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "iflow",
        name: "iFlow",
        kind: AgentKind::Cli,
        bins: &["iflow"],
        roots: &[common(".iflow")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "zencoder",
        name: "Zencoder",
        kind: AgentKind::Cli,
        bins: &["zencoder"],
        roots: &[common(".zencoder")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "openhands",
        name: "OpenHands",
        kind: AgentKind::Cli,
        bins: &["openhands"],
        roots: &[common(".openhands")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "kiro",
        name: "Kiro",
        kind: AgentKind::IdeExtension,
        bins: &["kiro"],
        roots: &[common(".kiro")],
        app: "Kiro",
        linux_app: "",
    },
    AgentDef {
        id: "trae",
        name: "Trae",
        kind: AgentKind::IdeExtension,
        bins: &["trae"],
        roots: &[common(".trae")],
        app: "Trae",
        linux_app: "",
    },
    AgentDef {
        id: "junie",
        name: "Junie",
        kind: AgentKind::IdeExtension,
        bins: &["junie"],
        roots: &[common(".junie")],
        app: "",
        linux_app: "",
    },
    AgentDef {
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
    },
    AgentDef {
        id: "nanocoder",
        name: "Nanocoder",
        kind: AgentKind::Cli,
        bins: &["nanocoder"],
        roots: &[common(".nanocoder")],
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
        roots: &[
            macos("Library/Application Support/Code/User"),
            linux(".config/Code/User"),
            windows("AppData/Roaming/Code/User"),
        ],
        app: "Visual Studio Code",
        linux_app: "",
    },
    AgentDef {
        id: "cline",
        name: "Cline",
        kind: AgentKind::IdeExtension,
        bins: &[],
        roots: &[
            macos("Library/Application Support/Code/User/globalStorage/saoudrizwan.claude-dev"),
            common(".cline"),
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
            macos("Library/Application Support/Code/User/globalStorage/rooveterinaryinc.roo-cline"),
            common(".roo"),
        ],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "zcode",
        name: "ZCode",
        kind: AgentKind::Cli,
        bins: &["zcode"],
        roots: &[common(".zcode")],
        app: "ZCode",
        linux_app: "",
    },
    AgentDef {
        id: "hermes",
        name: "Hermes Agent",
        kind: AgentKind::Cli,
        bins: &["hermes"],
        roots: &[unix(".hermes")],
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
        roots: &[common(".commandcode")],
        app: "Command Code",
        linux_app: "",
    },
    AgentDef {
        id: "pi",
        name: "Pi",
        kind: AgentKind::Cli,
        bins: &["pi"],
        roots: &[common(".pi")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "qoder",
        name: "Qoder",
        kind: AgentKind::IdeExtension,
        bins: &["qoder"],
        roots: &[common(".qoder")],
        app: "Qoder",
        linux_app: "",
    },
    AgentDef {
        id: "codebuddy",
        name: "CodeBuddy",
        kind: AgentKind::Cli,
        bins: &["codebuddy"],
        roots: &[common(".codebuddy")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "cherry",
        name: "Cherry Studio",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".cherrystudio")],
        app: "Cherry Studio",
        linux_app: "Cherry Studio",
    },
    AgentDef {
        id: "jan",
        name: "Jan",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".jan")],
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
        roots: &[unix(".config/coworker")],
        app: "OpenWorker",
        linux_app: "",
    },
    AgentDef {
        id: "warp",
        name: "Warp",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".warp"), windows("AppData/Local/warp/Warp")],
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
        roots: &[common(".config/manicode")],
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
        roots: &[common(".jcode")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "omp",
        name: "Oh-My-Pi",
        kind: AgentKind::Cli,
        bins: &["omp"],
        roots: &[common(".omp")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "smallcode",
        name: "Smallcode",
        kind: AgentKind::Cli,
        bins: &["smallcode"],
        roots: &[unix(".config/smallcode"), common(".smallcode")],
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
        roots: &[unix(".augure")],
        app: "",
        linux_app: "",
    },
    AgentDef {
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
    },
    AgentDef {
        id: "unsloth",
        name: "Unsloth",
        kind: AgentKind::Desktop,
        bins: &["unsloth"],
        roots: &[common(".unsloth")],
        app: "Unsloth",
        linux_app: "",
    },
    AgentDef {
        id: "hanzo",
        name: "Hanzo",
        kind: AgentKind::Cli,
        bins: &["hanzo"],
        roots: &[common(".hanzo")],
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
    // DeepSeek's harness (`dsh`) writes its sessions under `$DSH_HOME`, which
    // defaults to `~/.dsh`; it keeps no MCP or skill configuration to read.
    AgentDef {
        id: "deepseek-harness",
        name: "DeepSeek Harness",
        kind: AgentKind::Cli,
        bins: &["dsh"],
        roots: &[common(".dsh")],
        app: "",
        linux_app: "",
    },
    // xAI's Grok Build keeps its terminal settings, hooks and skill links in one
    // dot-directory. Its servers are `[mcp_servers.<name>]` tables, the shape the
    // TOML reader already handles for Codex. Only the terminal surface is
    // declared: the Agents Window reads Cursor's MCP file, which is Cursor's.
    AgentDef {
        id: "grok",
        name: "Grok Build",
        kind: AgentKind::Cli,
        bins: &["grok"],
        roots: &[common(".grok")],
        app: "",
        linux_app: "",
    },
    // MiniMax Code's CLI is `mcode`. Its desktop app bundles the same engine and
    // its app-support folder holds only caches, so this one data directory
    // covers both. The directory is `~/.minimax` on every platform, relocatable
    // through MINIMAX_DATA_DIR, which the scanner does not expand.
    AgentDef {
        id: "minimax",
        name: "MiniMax Code",
        kind: AgentKind::Cli,
        bins: &["mcode"],
        roots: &[common(".minimax")],
        app: "MiniMax Code",
        linux_app: "",
    },
    // Devin for Terminal moved its MCP file out of `config.json` in v3000.3. It
    // shares that file with the renamed Windsurf engine, so both own it.
    AgentDef {
        id: "devin",
        name: "Devin for Terminal",
        kind: AgentKind::Cli,
        bins: &["devin"],
        roots: &[unix(".config/devin"), windows("AppData/Roaming/devin")],
        app: "",
        linux_app: "",
    },
    // Tabnine's CLI keeps its settings and its skill library in one agent
    // directory under ~/.tabnine.
    AgentDef {
        id: "tabnine",
        name: "Tabnine CLI",
        kind: AgentKind::Cli,
        bins: &["tabnine"],
        roots: &[common(".tabnine")],
        app: "",
        linux_app: "",
    },
    // Rovo Dev's commands run through Atlassian's `acli`; its user state is one
    // directory.
    AgentDef {
        id: "rovodev",
        name: "Rovo Dev",
        kind: AgentKind::Cli,
        bins: &["acli"],
        roots: &[common(".rovodev")],
        app: "",
        linux_app: "",
    },
    // AiderDesk is a desktop app, but its MCP file and skills are plain files
    // in one home directory, so the bundle name is only a detection signal.
    AgentDef {
        id: "aider-desk",
        name: "AiderDesk",
        kind: AgentKind::Desktop,
        bins: &[],
        roots: &[common(".aider-desk")],
        app: "AiderDesk",
        linux_app: "",
    },
    AgentDef {
        id: "openinterpreter",
        name: "Open Interpreter",
        kind: AgentKind::Cli,
        bins: &["interpreter"],
        roots: &[common(".openinterpreter")],
        app: "",
        linux_app: "",
    },
    // gptme documents only the XDG location, so no Windows directory is
    // guessed for it.
    AgentDef {
        id: "gptme",
        name: "gptme",
        kind: AgentKind::Cli,
        bins: &["gptme"],
        roots: &[unix(".config/gptme")],
        app: "",
        linux_app: "",
    },
    AgentDef {
        id: "openclaw",
        name: "OpenClaw",
        kind: AgentKind::Cli,
        bins: &["openclaw"],
        roots: &[common(".openclaw")],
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
const DESKTOP_ROOTS: &[(&str, &[ScanPath])] = &[
    // The app keeps its data under Application Support on macOS, under
    // ~/.config on Linux; ~/.config/freebuff-desktop is the CLI's desktop state.
    (
        "freebuff",
        &[
            macos("Library/Application Support/Freebuff"),
            linux(".config/Freebuff"),
            linux(".config/freebuff-desktop"),
        ],
    ),
    // Claude Code reads ~/.claude.json; the Claude app has its own file.
    (
        "claude",
        &[
            macos("Library/Application Support/Claude"),
            windows("AppData/Roaming/Claude"),
        ],
    ),
    // The app's agents, skill library and database all live under its data dir;
    // ~/.cherrystudio is only its preference file.
    // Linux builds keep the same internal layout under ~/.config.
    (
        "cherry",
        &[
            macos("Library/Application Support/CherryStudio"),
            linux(".config/CherryStudio"),
            windows("AppData/Roaming/CherryStudio"),
        ],
    ),
    ("kilo", &[macos("Library/Application Support/Kilo Desktop")]),
    (
        "commandcode",
        &[macos("Library/Application Support/Command Code")],
    ),
    (
        "unsloth",
        &[macos("Library/Application Support/ai.unsloth.studio")],
    ),
    // The MiMoCode desktop app keeps its engine, skills and preferences here;
    // ~/.mimocode is the npm-installed CLI.
    (
        "mimocode",
        &[macos("Library/Application Support/Xiaomi MiMo AI")],
    ),
    // Jan's settings and data sit in its platform data folder; ~/.jan is only
    // a legacy skills directory. Windows keeps the same layout under %APPDATA%.
    (
        "jan",
        &[
            macos("Library/Application Support/Jan"),
            linux(".local/share/Jan"),
            windows("AppData/Roaming/Jan"),
        ],
    ),
];

/// Every root the registry declares for an agent, CLI and desktop alike: the
/// directories that hold its own data, which a copy resolving into them belongs
/// to. One list, so no caller re-derives it from a different source.
pub fn declared_roots(id: &str) -> Vec<&'static str> {
    declared_roots_on(id, crate::platform::Os::current())
}

pub fn declared_roots_on(id: &str, os: crate::platform::Os) -> Vec<&'static str> {
    let mut roots: Vec<&'static str> = agent(id)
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

pub fn desktop_roots(id: &str) -> &'static [ScanPath] {
    DESKTOP_ROOTS
        .iter()
        .find(|(agent_id, _)| *agent_id == id)
        .map(|(_, roots)| *roots)
        .unwrap_or(&[])
}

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
        path: macos("~/Library/Application Support/Code/User/globalStorage/kilocode.kilo-code/settings/mcp_settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kilo"],
        label: "Kilo Code (VS Code)",
    },
    McpSource {
        path: linux("~/.config/Code/User/globalStorage/kilocode.kilo-code/settings/mcp_settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kilo"],
        label: "Kilo Code (VS Code)",
    },
    McpSource {
        path: windows("AppData/Roaming/Code/User/globalStorage/kilocode.kilo-code/settings/mcp_settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["kilo"],
        label: "Kilo Code (VS Code)",
    },
    McpSource {
        path: common("~/.gemini/settings.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["gemini"],
        label: "Gemini CLI",
    },
    McpSource {
        path: common("~/.copilot/mcp-config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["copilot"],
        label: "Copilot CLI",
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
    // gptme nests its `[[mcp.servers]]` tables under `[mcp]`, so the key is a
    // path and its rows are read-only.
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
];

/// Servers stored in an application database rather than a config file.
pub const MCP_DB_SOURCES: &[McpDbSource] = &[
    McpDbSource {
        path: macos("~/Library/Application Support/CherryStudio/Data/cherrystudio.sqlite"),
        table: "mcp_server",
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    McpDbSource {
        path: linux("~/.config/CherryStudio/Data/cherrystudio.sqlite"),
        table: "mcp_server",
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    McpDbSource {
        path: windows("AppData/Roaming/CherryStudio/Data/cherrystudio.sqlite"),
        table: "mcp_server",
        owners: &["cherry"],
        label: "Cherry Studio",
    },
];

/// Skill libraries that group skills into category folders instead of one
/// directory per skill. Augure's CLI keeps its built-ins under a hidden
/// `.system` folder, and its desktop app nests skills up to two categories deep
/// (`mlops/inference/...`), so neither is readable one level down. Every other
/// source is flat and must stay that way: descending into a skill's own
/// `references/` could count example skills as installed ones.
const CATALOG_SKILL_SOURCES: &[&str] = &[
    "~/.augure/skills",
    "~/.augure-desktop/skills",
    "~/.config/mimocode/skills",
];

pub const SKILL_SOURCES: &[SkillSource] = &[
    // Claude Code's own directory, also loaded by tools with Claude compatibility:
    // OpenCode, Crush, Goose, Amp, Unsloth and the Freebuff CLI read it directly.
    SkillSource {
        path: common("~/.claude/skills"),
        owners: &["claude"],
        label: "Claude Code",
    },
    // The de-facto shared hub. Most tools read it without any extra setting;
    // Oh-My-Pi deliberately does not read another agent's home skills directory.
    SkillSource {
        path: common("~/.agents/skills"),
        owners: &[],
        label: "Shared .agents",
    },
    // CommandCode loads the shared hub and this directory, so either can hold a
    // user skill; this one names a skill as CommandCode's own.
    SkillSource {
        path: common("~/.commandcode/skills"),
        owners: &["commandcode"],
        label: "Command Code",
    },
    // Codex still scans this deprecated user location (`$CODEX_HOME/skills`,
    // `~/.codex/skills` by default) for backward compatibility, and its bundled
    // skill-installer installs here even though the docs now point at
    // `~/.agents/skills`. Legacy, not phantom: a skill here does load.
    SkillSource {
        path: common("~/.codex/skills"),
        owners: &["codex"],
        label: "Codex",
    },
    SkillSource {
        path: common("~/.config/opencode/skills"),
        owners: &["opencode"],
        label: "OpenCode",
    },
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
    SkillSource {
        path: common("~/.gemini/skills"),
        owners: &["gemini"],
        label: "Gemini CLI",
    },
    SkillSource {
        path: common("~/.vibe/skills"),
        owners: &["vibe"],
        label: "Mistral Vibe",
    },
    SkillSource {
        path: common("~/.zcode/skills"),
        owners: &["zcode"],
        label: "ZCode",
    },
    SkillSource {
        path: common("~/.copilot/skills"),
        owners: &["copilot"],
        label: "Copilot CLI",
    },
    SkillSource {
        path: common("~/.factory/skills"),
        owners: &["factory"],
        label: "Factory Droid",
    },
    SkillSource {
        path: common("~/.agent/skills"),
        owners: &["antigravity"],
        label: "Antigravity",
    },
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
    SkillSource {
        path: common("~/.kimi/skills"),
        owners: &["kimi"],
        label: "Kimi",
    },
    SkillSource {
        path: common("~/.cursor/skills"),
        owners: &["cursor"],
        label: "Cursor",
    },
    SkillSource {
        path: common("~/.omp/agent/skills"),
        owners: &["omp"],
        label: "Oh-My-Pi",
    },
    SkillSource {
        path: common("~/.pi/agent/skills"),
        owners: &["pi"],
        label: "Pi",
    },
    SkillSource {
        path: common("~/.config/amp/skills"),
        owners: &["amp"],
        label: "Amp",
    },
    // MiMoCode's own library. Its scan glob is `{skill,skills}/**/SKILL.md`, so
    // skills may sit in category folders and its source is a catalog; a dotted
    // path segment is the one thing it skips (`dot` is off in its scan).
    SkillSource {
        path: common("~/.config/mimocode/skills"),
        owners: &["mimocode"],
        label: "MiMoCode",
    },
    SkillSource {
        path: common("~/.config/agents/skills"),
        owners: &[],
        label: "Shared .config/agents",
    },
    SkillSource {
        path: common("~/.qwen/skills"),
        owners: &["qwen"],
        label: "Qwen Code",
    },
    SkillSource {
        path: unix("~/.config/poolside/skills"),
        owners: &["poolside"],
        label: "Poolside",
    },
    // The Codex-derived CLI keeps its skills inside its own state directory,
    // with its built-ins under `.system`; it also reads the shared hub.
    SkillSource {
        path: unix("~/.augure/skills"),
        owners: &["augure-cli"],
        label: "Augure CLI",
    },
    // The desktop app runs a Hermes engine with its own home-level data, and
    // lays its skill library out as category folders.
    SkillSource {
        path: macos("~/.augure-desktop/skills"),
        owners: &["augure-desktop"],
        label: "Augure Desktop",
    },
    SkillSource {
        path: unix("~/.hermes/skills"),
        owners: &["hermes"],
        label: "Hermes Agent",
    },
    SkillSource {
        path: common("~/.openhands/skills"),
        owners: &["openhands"],
        label: "OpenHands",
    },
    SkillSource {
        path: unix("~/.config/coworker/skills"),
        owners: &["openworker"],
        label: "OpenWorker",
    },
    SkillSource {
        path: common("~/.jan/skills"),
        owners: &["jan"],
        label: "Jan",
    },
    SkillSource {
        path: windows("AppData/Roaming/Jan/data/skills"),
        owners: &["jan"],
        label: "Jan",
    },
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
    SkillSource {
        path: common("~/.kimi-code/skills"),
        owners: &["kimi"],
        label: "Kimi",
    },
    SkillSource {
        path: common("~/.kiro/skills"),
        owners: &["kiro"],
        label: "Kiro",
    },
    SkillSource {
        path: common("~/.cline/skills"),
        owners: &["cline"],
        label: "Cline",
    },
    SkillSource {
        path: common("~/.roo/skills"),
        owners: &["roocode"],
        label: "Roo Code",
    },
    SkillSource {
        path: common("~/.augment/skills"),
        owners: &["augment"],
        label: "Augment",
    },
    SkillSource {
        path: common("~/.qoder/skills"),
        owners: &["qoder"],
        label: "Qoder",
    },
    SkillSource {
        path: common("~/.trae/skills"),
        owners: &["trae"],
        label: "Trae",
    },
    SkillSource {
        path: unix("~/.goose/skills"),
        owners: &["goose"],
        label: "Goose (legacy dir)",
    },
    SkillSource {
        path: common("~/.zencoder/skills"),
        owners: &["zencoder"],
        label: "Zencoder (legacy dir)",
    },
    // Cherry Studio's agent runtime keeps its skill library inside the app data
    // directory; ~/.agents/skills links back into these real folders.
    SkillSource {
        path: macos("~/Library/Application Support/CherryStudio/Data/Agents/.claude/skills"),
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
    SkillSource {
        path: windows("AppData/Roaming/CherryStudio/Data/Agents/.claude/skills"),
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    // The global library of the channel that is installed; stable is the one
    // most machines run, and Next keeps its own directory.
    SkillSource {
        path: common("~/.codeium/windsurf/skills"),
        owners: &["windsurf"],
        label: "Windsurf",
    },
    // Junie's user scope, shared by the CLI and the JetBrains plugin.
    SkillSource {
        path: common("~/.junie/skills"),
        owners: &["junie"],
        label: "Junie",
    },
    SkillSource {
        path: common("~/.codebuddy/skills"),
        owners: &["codebuddy"],
        label: "CodeBuddy",
    },
    // Jan's data folder carries its own /skills/ on every platform; ~/.jan is
    // the agent's user scope.
    SkillSource {
        path: macos("~/Library/Application Support/Jan/data/skills"),
        owners: &["jan"],
        label: "Jan",
    },
    SkillSource {
        path: linux("~/.local/share/Jan/data/skills"),
        owners: &["jan"],
        label: "Jan",
    },
    // Forge keeps its skill library at the top of its own state directory, and
    // installs links into the shared hub there.
    SkillSource {
        path: common("~/.forge/skills"),
        owners: &["forge"],
        label: "Forge",
    },
    // Grok Build reads the shared hub and installs links to it here, the same
    // way Forge does; its `[skills] paths` setting can add more directories,
    // which are not declared because the file does not say where they are.
    SkillSource {
        path: common("~/.grok/skills"),
        owners: &["grok"],
        label: "Grok Build",
    },
    // MiniMax Code's installed skills. Its `.builtin-skills` folder is the seed
    // set the app ships and rewrites, not a user library, so it stays out.
    SkillSource {
        path: common("~/.minimax/skills"),
        owners: &["minimax"],
        label: "MiniMax Code",
    },
    // Devin for Terminal and the renamed Windsurf engine read the same library.
    SkillSource {
        path: unix("~/.config/devin/skills"),
        owners: &["devin", "windsurf"],
        label: "Devin",
    },
    SkillSource {
        path: windows("AppData/Roaming/devin/skills"),
        owners: &["devin", "windsurf"],
        label: "Devin",
    },
    SkillSource {
        path: common("~/.tabnine/agent/skills"),
        owners: &["tabnine"],
        label: "Tabnine CLI",
    },
    SkillSource {
        path: common("~/.rovodev/skills"),
        owners: &["rovodev"],
        label: "Rovo Dev",
    },
    SkillSource {
        path: common("~/.aider-desk/skills"),
        owners: &["aider-desk"],
        label: "AiderDesk",
    },
    SkillSource {
        path: common("~/.openinterpreter/skills"),
        owners: &["openinterpreter"],
        label: "Open Interpreter",
    },
    SkillSource {
        path: unix("~/.config/gptme/skills"),
        owners: &["gptme"],
        label: "gptme",
    },
    SkillSource {
        path: common("~/.openclaw/skills"),
        owners: &["openclaw"],
        label: "OpenClaw",
    },
];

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
}

pub const SKILL_TOGGLE_SOURCES: &[SkillToggleSource] = &[
    SkillToggleSource {
        path: unix("~/.augure-desktop/config.yaml"),
        agent: "augure-desktop",
        key: "skills.disabled",
        format: SkillToggleFormat::YamlNames,
        ignore_case: false,
        label: "Augure Desktop",
    },
    SkillToggleSource {
        path: common("~/.codex/config.toml"),
        agent: "codex",
        key: "skills.config",
        format: SkillToggleFormat::TomlSkillConfig,
        ignore_case: false,
        label: "Codex",
    },
    SkillToggleSource {
        // Hermes is modelled on Unix only, so its settings file is too.
        path: unix("~/.hermes/config.yaml"),
        agent: "hermes",
        key: "skills.disabled",
        format: SkillToggleFormat::YamlNames,
        ignore_case: false,
        label: "Hermes",
    },
    SkillToggleSource {
        path: common("~/.gemini/settings.json"),
        agent: "gemini",
        key: "skills.disabled",
        format: SkillToggleFormat::JsonNames,
        ignore_case: false,
        label: "Gemini CLI",
    },
    SkillToggleSource {
        path: common("~/.qwen/settings.json"),
        agent: "qwen",
        key: "skills.disabled",
        format: SkillToggleFormat::JsonNames,
        // Qwen Code matches a skill name in any letter case.
        ignore_case: true,
        label: "Qwen Code",
    },
    SkillToggleSource {
        path: common("~/.copilot/settings.json"),
        agent: "copilot",
        key: "disabledSkills",
        format: SkillToggleFormat::JsonNames,
        // Copilot CLI matches a skill name in any letter case.
        ignore_case: true,
        label: "Copilot CLI",
    },
    SkillToggleSource {
        path: common("~/.config/crush/crush.json"),
        agent: "crush",
        key: "options.disabled_skills",
        format: SkillToggleFormat::JsonNames,
        ignore_case: false,
        label: "Crush",
    },
    SkillToggleSource {
        path: common("~/.claude/settings.json"),
        agent: "claude",
        key: "skillOverrides",
        format: SkillToggleFormat::JsonSkillOverrides,
        ignore_case: false,
        label: "Claude Code",
    },
    SkillToggleSource {
        path: common("~/.vibe/config.toml"),
        agent: "vibe",
        // The reader also reads the paired `enabled_skills` key.
        key: "disabled_skills",
        format: SkillToggleFormat::TomlSkillFilters,
        ignore_case: false,
        label: "Mistral Vibe",
    },
];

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
        ],
    ),
    ("~/.agent/skills", &["factory", "omp"]),
    (
        "~/.config/agents/skills",
        &["amp", "crush", "kimi", "goose", "cherry"],
    ),
    // MCP is rarely cross-read: the ChatGPT app shares Codex's, and
    // Freebuff/ZCode read the shared file. Oh-My-Pi is deliberately not a
    // reader here: since 19.3.0 it imports only project-level Claude, Codex and
    // OpenCode MCP config, never another tool's home-directory file.
    // Warp reads Codex's file too, once "Auto-spawn servers from third-party
    // agents" is on.
    ("~/.codex/config.toml", &["chatgpt", "warp"]),
    // MiMoCode's Claude Code MCP compatibility is on by default: it survives
    // MIMOCODE_MIMO_ONLY, and only MIMOCODE_DISABLE_CLAUDE_CODE or
    // MIMOCODE_DISABLE_CLAUDE_CODE_MCP turns it off. It merges home
    // `~/.claude.json`'s `mcpServers` into its own `mcp` map, so those servers
    // load there too.
    ("~/.claude.json", &["mimocode", "warp"]),
    // Warp also reads the cross-agent `mcp.json` convention from this file.
    ("~/.agents/.mcp.json", &["warp"]),
    (
        "~/.agents/mcp.json",
        &[
            // Only these two read it; the rest of the `.agents` readers take
            // the adjacent skills/ convention and nothing else.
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
    // It names the IDE surfaces apart from the agent binaries, but they are
    // sessions of the same product and belong on its one row.
    ("vscode-copilot", "vscode"),
    ("cursor-ide", "cursor"),
];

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
    use super::{
        agent, declared_roots_on, usage_agent_id, AGENTS, SKILL_SOURCES, USAGE_ALIASES,
        USAGE_PROVIDER_ROWS,
    };
    use crate::paths;
    use crate::platform::Os;

    /// The symlink-place rule decides whether a link points inside the agent's
    /// own configuration by testing its target against that agent's roots. A
    /// skill source the roots omit would make every link inside it look outside,
    /// so the roots must cover what the scanner reads for the agent.
    #[test]
    fn every_skill_source_sits_under_an_owner_root() {
        let mut outside = Vec::new();
        for source in SKILL_SOURCES {
            for os in source.path.os {
                let path = paths::root(source.path.raw);
                for owner in source.owners {
                    if agent(owner).is_none() {
                        outside.push(format!("{} names unknown agent `{owner}`", source.path.raw));
                        continue;
                    }
                    let roots: Vec<std::path::PathBuf> = declared_roots_on(owner, *os)
                        .into_iter()
                        .map(paths::root)
                        .collect();
                    if !roots.iter().any(|root| path.starts_with(root)) {
                        outside.push(format!(
                            "`{owner}` on {} scans {}, which is outside {:?}",
                            os.label(),
                            source.path.raw,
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
            "a skill source must sit under a declared root of its owner:\n{}",
            outside.join("\n")
        );
    }

    /// A macOS directory must not be reported as an absent probe on Linux or
    /// Windows, and a `%APPDATA%` directory must not be probed on Unix. The
    /// registry is the only list of paths, so it is the place to hold them.
    #[test]
    fn paths_do_not_leak_across_platforms() {
        for os in [Os::Linux, Os::Windows] {
            for id in AGENTS.iter().map(|agent| agent.id) {
                for root in declared_roots_on(id, os) {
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

        assert!(declared_roots_on("cherry", Os::Macos)
            .iter()
            .any(|root| root.starts_with("Library/Application Support")));
        assert!(declared_roots_on("cherry", Os::Linux).contains(&".config/CherryStudio"));
        assert!(declared_roots_on("cherry", Os::Windows).contains(&"AppData/Roaming/CherryStudio"));
    }

    #[test]
    fn sources_are_scoped_to_the_platforms_they_belong_to() {
        let specs: Vec<&crate::platform::ScanPath> = AGENTS
            .iter()
            .flat_map(|agent| agent.roots.iter())
            .chain(
                super::DESKTOP_ROOTS
                    .iter()
                    .flat_map(|(_, roots)| roots.iter()),
            )
            .chain(super::MCP_SOURCES.iter().map(|source| &source.path))
            .chain(super::MCP_DB_SOURCES.iter().map(|source| &source.path))
            .chain(super::SKILL_SOURCES.iter().map(|source| &source.path))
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
            assert!(!platform
                .iter()
                .any(|path| path.starts_with("~/Library/Application Support")));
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

        let specs: Vec<&crate::platform::ScanPath> = AGENTS
            .iter()
            .flat_map(|agent| agent.roots.iter())
            .chain(
                super::DESKTOP_ROOTS
                    .iter()
                    .flat_map(|(_, roots)| roots.iter()),
            )
            .chain(super::MCP_SOURCES.iter().map(|source| &source.path))
            .chain(super::MCP_DB_SOURCES.iter().map(|source| &source.path))
            .chain(super::SKILL_SOURCES.iter().map(|source| &source.path))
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

        let mcp: Vec<&super::McpSource> = super::MCP_SOURCES
            .iter()
            .filter(|source| source.owners == ["zot"])
            .collect();
        assert!(mcp
            .iter()
            .any(|source| source.path.raw.ends_with("zot/mcp.json")));

        let skills: Vec<&super::SkillSource> = super::SKILL_SOURCES
            .iter()
            .filter(|source| source.owners == ["zot"])
            .collect();
        assert!(skills
            .iter()
            .any(|source| source.path.raw.ends_with("zot/skills")));
    }

    /// Grok Build and MiniMax Code each keep their server list and skill links
    /// in one data directory, and neither vendor documents a Windows location
    /// for them, so both are home-relative on every platform.
    #[test]
    fn grok_and_minimax_declare_their_config_and_skills() {
        let grok_mcp = super::MCP_SOURCES
            .iter()
            .find(|source| source.label == "Grok Build")
            .expect("Grok Build declares its server file");
        assert_eq!(grok_mcp.path.raw, "~/.grok/config.toml");
        assert_eq!(grok_mcp.key, "mcp_servers");
        assert!(matches!(grok_mcp.format, super::McpFormat::Toml));
        assert_eq!(grok_mcp.owners, ["grok"]);

        let minimax_mcp = super::MCP_SOURCES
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
            let source = SKILL_SOURCES
                .iter()
                .find(|source| source.path.raw == skills)
                .unwrap_or_else(|| panic!("{id} declares {skills}"));
            assert!(source.owners.contains(&id), "{skills} belongs to {id}");
        }

        assert!(agent("minimax").is_some_and(|def| def.bins.contains(&"mcode")));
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
        let mut catalogs: Vec<&str> = SKILL_SOURCES
            .iter()
            .filter(|source| source.is_catalog())
            .map(|source| source.path.raw)
            .collect();
        catalogs.sort_unstable();
        let mut expected = [
            "~/.config/mimocode/skills",
            "~/.augure/skills",
            "~/.augure-desktop/skills",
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
        for reader in ["copilot", "warp", "cherry", "junie", "hanzo"] {
            assert!(
                super::shared_readers("~/.agents/skills").contains(&reader),
                "{reader} reads the .agents skills hub"
            );
        }
        for reader in ["cursor", "augment", "warp", "cherry", "kimi"] {
            assert!(
                super::shared_readers("~/.claude/skills").contains(&reader),
                "{reader} reads Claude Code's skills directory"
            );
        }
        assert!(super::shared_readers("~/.config/agents/skills").contains(&"goose"));
        // Only the two products that write the shared MCP file read it back;
        // the rest of the `.agents` readers take the skills convention alone.
        assert_eq!(
            super::shared_readers("~/.agents/mcp.json"),
            ["freebuff-cli", "zcode"]
        );
    }

    /// A toggle file is only useful for the agent that owns the skills it
    /// switches off: a stray id would mark copies that app never reads.
    #[test]
    fn skill_toggle_sources_name_their_owning_agent() {
        for source in super::SKILL_TOGGLE_SOURCES {
            assert!(
                agent(source.agent).is_some(),
                "{} names {}",
                source.label,
                source.agent
            );
            assert!(
                SKILL_SOURCES
                    .iter()
                    .any(|s| s.owners.contains(&source.agent)),
                "{} toggles skills it does not own",
                source.label
            );
        }
    }

    /// The capability the UI offers must come from the declared format and key:
    /// a YAML row is readable but its toggle would be refused, and so is a file
    /// whose server map has no key to write under or sits on a dotted path.
    #[test]
    fn only_the_sources_the_editor_can_write_are_writable() {
        for source in super::MCP_SOURCES {
            let yaml = matches!(
                source.format,
                super::McpFormat::Yaml | super::McpFormat::YamlList
            );
            let writable = !yaml && !source.key.is_empty() && !source.key.contains('.');
            assert_eq!(
                source.format.writable_under(source.key),
                writable,
                "{} ({})",
                source.label,
                source.path.raw
            );
        }

        for path in [
            "~/.aider-desk/mcp-servers.json",
            "~/.openclaw/openclaw.json",
            "~/.config/gptme/config.toml",
        ] {
            let source = super::MCP_SOURCES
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

            let source = super::MCP_SOURCES
                .iter()
                .find(|source| source.path.raw == mcp)
                .unwrap_or_else(|| panic!("{id} declares {mcp}"));
            assert!(source.owners.contains(&id), "{mcp} belongs to {id}");
            assert_eq!(source.key, key, "{mcp} key");

            let library = SKILL_SOURCES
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
        let zed: Vec<&str> = super::MCP_SOURCES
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
        assert!(desktop
            .roots
            .iter()
            .any(|root| root.raw == ".augure-desktop"));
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
            .map(|source| source.path.raw)
            .chain(super::MCP_DB_SOURCES.iter().map(|source| source.path.raw))
            .chain(super::SKILL_SOURCES.iter().map(|source| source.path.raw))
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
        // Visual Studio is not VS Code, and DeepSeek TUI is not the harness;
        // neither may be guessed onto a neighbour.
        assert_eq!(usage_agent_id("visualstudio-copilot"), None);
        assert_eq!(usage_agent_id("deepseek-tui"), None);
    }
}
