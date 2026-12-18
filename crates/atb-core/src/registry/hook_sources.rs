//! Hook sources: files where an agent declares the commands it runs on its own
//! lifecycle events.

use super::{HookFormat, HookSource};
use crate::platform::{common, unix, windows};

pub const HOOK_SOURCES: &[HookSource] = &[
    HookSource {
        path: common("~/.claude/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["claude"],
        label: "Claude Code",
    },
    HookSource {
        path: common("~/.codex/hooks.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["codex"],
        label: "Codex",
    },
    // Inline [hooks] in config.toml uses the same event schema.
    HookSource {
        path: common("~/.codex/config.toml"),
        format: HookFormat::TomlNested,
        keys: &["hooks"],
        owners: &["codex"],
        label: "Codex",
    },
    HookSource {
        path: common("~/.cursor/hooks.json"),
        format: HookFormat::JsonFlat,
        keys: &["hooks"],
        owners: &["cursor"],
        label: "Cursor",
    },
    // Factory keeps an event-keyed hooks file as well as the settings block.
    HookSource {
        path: common("~/.factory/hooks.json"),
        format: HookFormat::JsonFlat,
        keys: &["hooks"],
        owners: &["factory"],
        label: "Factory Droid",
    },
    HookSource {
        path: common("~/.factory/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["factory"],
        label: "Factory Droid",
    },
    // agy reads `~/.gemini/config/hooks.json`, a top-level map of hook sets.
    // `~/.gemini/settings.json` is Gemini CLI's file, not agy's.
    HookSource {
        path: common("~/.gemini/config/hooks.json"),
        format: HookFormat::JsonHookSet,
        keys: &[],
        owners: &["antigravity-cli"],
        label: "Antigravity CLI",
    },
    // Hermes shell hooks: event -> [ { command, timeout } ].
    HookSource {
        path: unix("~/.hermes/config.yaml"),
        format: HookFormat::YamlNested,
        keys: &["hooks"],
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
        owners: &["hermes"],
        label: "Hermes",
    },
    HookSource {
        path: common("~/.augment/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["augment"],
        label: "Augment",
    },
    HookSource {
        path: common("~/.junie/config.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["junie"],
        label: "Junie",
    },
    HookSource {
        path: common("~/.tabnine/agent/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["tabnine"],
        label: "Tabnine",
    },
    HookSource {
        path: common("~/.codebuddy/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["codebuddy"],
        label: "CodeBuddy",
    },
    HookSource {
        path: common("~/.qoder/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["qoder"],
        label: "Qoder",
    },
    HookSource {
        path: common("~/.commandcode/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["commandcode"],
        label: "Command Code",
    },
    HookSource {
        path: common("~/.iflow/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["iflow"],
        label: "iFlow",
    },
    HookSource {
        path: common("~/.qwen/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["qwen"],
        label: "Qwen",
    },
    HookSource {
        path: common("~/.copilot/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["copilot"],
        label: "GitHub Copilot",
    },
    HookSource {
        path: common("~/.copilot/hooks"),
        format: HookFormat::JsonDirectory,
        keys: &["hooks"],
        owners: &["copilot"],
        label: "GitHub Copilot",
    },
    HookSource {
        path: unix(".config/devin/config.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["devin"],
        label: "Devin",
    },
    HookSource {
        path: windows("AppData/Roaming/devin/config.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["devin"],
        label: "Devin",
    },
    // Grok's terminal hooks are one `{ "hooks": … }` file per hook under
    // `~/.grok/hooks/`; `config.toml` carries no hook map.
    HookSource {
        path: common("~/.grok/hooks"),
        format: HookFormat::JsonDirectory,
        keys: &["hooks"],
        owners: &["grok"],
        label: "Grok",
    },
    HookSource {
        path: common("~/.kimi/config.toml"),
        format: HookFormat::TomlArray,
        keys: &["hooks"],
        owners: &["kimi"],
        label: "Kimi",
    },
    HookSource {
        path: common("~/.kimi-code/config.toml"),
        format: HookFormat::TomlArray,
        keys: &["hooks"],
        owners: &["kimi"],
        label: "Kimi",
    },
    HookSource {
        path: common("~/.vibe/hooks.toml"),
        format: HookFormat::TomlArray,
        keys: &["hooks"],
        owners: &["vibe"],
        label: "Vibe",
    },
    HookSource {
        path: common("~/.jan/config.toml"),
        format: HookFormat::TomlArray,
        keys: &["hooks"],
        owners: &["jan"],
        label: "Jan",
    },
    HookSource {
        path: common("~/.jcode/config.toml"),
        format: HookFormat::TomlFlat,
        keys: &["hooks"],
        owners: &["jcode"],
        label: "Jcode",
    },
    HookSource {
        path: unix(".config/poolside/settings.yaml"),
        format: HookFormat::YamlNested,
        keys: &["hooks"],
        owners: &["poolside"],
        label: "Poolside",
    },
];
