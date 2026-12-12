//! Hook sources: files where an agent declares the commands it runs on its own
//! lifecycle events.

use super::{HookFormat, HookSource};
use crate::platform::common;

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
    HookSource {
        path: common("~/.factory/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["factory"],
        label: "Factory Droid",
    },
    // agy superseded Gemini CLI and reads the same `.gemini` home.
    HookSource {
        path: common("~/.gemini/settings.json"),
        format: HookFormat::JsonNested,
        keys: &["hooks"],
        owners: &["antigravity-cli"],
        label: "Antigravity CLI",
    },
];
