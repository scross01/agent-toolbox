//! The agent registry: one row per harness, with the binaries, bundles and config
//! roots that prove it is installed.

use super::AgentDef;
use crate::model::AgentKind;
use crate::platform::{common, linux, macos, unix, windows};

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
    // GitHub Copilot is built on Copilot CLI; the CLI and the desktop app share
    // ~/.copilot. The app's own data dir is in DESKTOP_ROOTS for its bundled
    // skills. The display name covers both surfaces.
    AgentDef {
        id: "copilot",
        name: "GitHub Copilot",
        kind: AgentKind::Cli,
        bins: &["copilot"],
        roots: &[common(".copilot")],
        app: "GitHub Copilot",
        linux_app: "GitHub Copilot",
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
        // ~/.trae is the international build; the China build keeps its own
        // home at ~/.trae-cn, where its global skills live.
        roots: &[common(".trae"), common(".trae-cn")],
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
    },
    // The editor itself, which is what holds an MCP list and hosts the Copilot,
    // Cline and Roo Code extensions below. Its `code` launcher is not a second
    // CLI surface, so no binary is declared. `~/.vscode` holds VS Code's managed
    // agent plugin store; `Code/User` holds editor settings and legacy config.
    AgentDef {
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
    },
    AgentDef {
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
            linux(".config/Code/User/globalStorage/rooveterinaryinc.roo-cline"),
            windows("AppData/Roaming/Code/User/globalStorage/rooveterinaryinc.roo-cline"),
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
        // MCP servers and bundled skills live in ~/.warp on every platform;
        // the Warp Agent CLI keeps its own MCP file under ~/.warp_cli.
        roots: &[
            common(".warp"),
            common(".warp_cli"),
            windows("AppData/Local/warp/Warp"),
        ],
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
        // Muse Code keeps its settings and skill roots under ~/.config/muse
        // (XDG on macOS and Linux too).
        roots: &[unix(".config/muse")],
        app: "Muse",
        linux_app: "",
    },
    // Nod runs a local VM (Lima) per install and keeps its settings and skills
    // inside it, so there is no config file on this side. Its MCP connections
    // are the exception: the profile's PostgreSQL database holds them, and
    // `MCP_DB_SOURCES` reads that table.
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
        // Its installed bundles live here; the folder is also the config-only
        // signal when the app bundle is missing.
        roots: &[unix(".freebuff")],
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
        bins: &["agy", "~/.local/bin/agy"],
        // agy superseded Gemini CLI and reads the `.gemini` home: its skills,
        // MCP servers, providers and skill toggles all live there.
        roots: &[common(".gemini")],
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
        // ~/.hanzo is the product home; ~/.code is the CODE_HOME its skill
        // docs still name for the Codex-derived engine.
        roots: &[common(".hanzo"), common(".code")],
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
    // guessed for the CLI. The Tauri desktop app runs the same gptme-server
    // against ~/.config/gptme; its macOS bundle and Linux entry are both
    // `gptme`, and its app-only config directory is in DESKTOP_ROOTS.
    AgentDef {
        id: "gptme",
        name: "gptme",
        kind: AgentKind::Cli,
        bins: &["gptme"],
        roots: &[unix(".config/gptme")],
        app: "gptme",
        linux_app: "gptme",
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
    AgentDef {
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
    },
];
