//! Plugin sources: where an agent's own configuration declares or installs the
//! plugins it loads.

use super::{PluginFormat, PluginSource};
use crate::platform::{common, macos};

pub const PLUGIN_SOURCES: &[PluginSource] = &[
    // Claude Code enables plugins from its settings map; the marketplace
    // directories only cache them.
    PluginSource {
        path: common("~/.claude/settings.json"),
        format: PluginFormat::JsonMap,
        keys: &["enabledPlugins"],
        owners: &["claude"],
        label: "Claude Code",
    },
    // Codex declares one TOML table per plugin, keyed name@marketplace.
    PluginSource {
        path: common("~/.codex/config.toml"),
        format: PluginFormat::TomlTable,
        keys: &["plugins"],
        owners: &["codex"],
        label: "Codex",
    },
    // OpenCode's config key has been both spellings; read both arrays.
    PluginSource {
        path: common("~/.config/opencode/opencode.json"),
        format: PluginFormat::JsonArray,
        keys: &["plugin", "plugins"],
        owners: &["opencode"],
        label: "OpenCode",
    },
    PluginSource {
        path: common("~/.config/opencode/opencode.jsonc"),
        format: PluginFormat::JsonArray,
        keys: &["plugin", "plugins"],
        owners: &["opencode"],
        label: "OpenCode",
    },
    // .../plugins/ is discovered automatically by OpenCode.
    PluginSource {
        path: common("~/.config/opencode/plugins"),
        format: PluginFormat::Directory,
        keys: &[],
        owners: &["opencode"],
        label: "OpenCode",
    },
    PluginSource {
        path: common("~/.config/amp/plugins"),
        format: PluginFormat::Directory,
        keys: &[],
        owners: &["amp"],
        label: "Amp",
    },
    // Antigravity CLI (agy) reads Gemini CLI's `.gemini` home, one directory
    // per installed plugin. A plugin's own skills/ is not a plugin row.
    PluginSource {
        path: common("~/.gemini/config/plugins"),
        format: PluginFormat::Directory,
        keys: &[],
        owners: &["antigravity-cli"],
        label: "Antigravity CLI",
    },
    // Augure Desktop's roots are macOS-only (registry/agents.rs), so these
    // sources are macos(...) too; a common(...) path would fail the ownership
    // test on Linux and Windows.
    PluginSource {
        path: macos("~/.augure-desktop/plugins"),
        format: PluginFormat::Directory,
        keys: &[],
        owners: &["augure-desktop"],
        label: "Augure Desktop",
    },
    PluginSource {
        path: macos("~/.augure-desktop/desktop-plugins"),
        format: PluginFormat::Directory,
        keys: &[],
        owners: &["augure-desktop"],
        label: "Augure Desktop",
    },
];
