//! Plugin sources: where an agent's own configuration declares or installs the
//! plugins it loads.

use super::{PluginFormat, PluginSource};
use crate::platform::{common, macos, unix, windows};

/// The fields every source that does not need directory or deny-list rules
/// leaves at their neutral value. Kept as a macro so adding a field does not
/// mean editing twenty literals by hand.
macro_rules! source {
    ($path:expr_2021, $format:expr_2021, $keys:expr_2021, $owners:expr_2021, $label:expr_2021) => {
        PluginSource {
            path: $path,
            format: $format,
            keys: $keys,
            disabled_keys: &[],
            ignore: &[],
            manifest: None,
            default_enabled: None,
            owners: $owners,
            label: $label,
        }
    };
}

pub const PLUGIN_SOURCES: &[PluginSource] = &[
    // Claude Code enables plugins from its settings map; the marketplace
    // directories only cache them.
    source!(
        common("~/.claude/settings.json"),
        PluginFormat::JsonMap,
        &["enabledPlugins"],
        &["claude"],
        "Claude Code"
    ),
    // Codex declares one TOML table per plugin, keyed name@marketplace.
    source!(
        common("~/.codex/config.toml"),
        PluginFormat::TomlTable,
        &["plugins"],
        &["codex"],
        "Codex"
    ),
    // OpenCode's config key has been both spellings; read both arrays.
    source!(
        common("~/.config/opencode/opencode.json"),
        PluginFormat::JsonArray,
        &["plugin", "plugins"],
        &["opencode"],
        "OpenCode"
    ),
    source!(
        common("~/.config/opencode/opencode.jsonc"),
        PluginFormat::JsonArray,
        &["plugin", "plugins"],
        &["opencode"],
        "OpenCode"
    ),
    // .../plugins/ is discovered automatically by OpenCode.
    source!(
        common("~/.config/opencode/plugins"),
        PluginFormat::Directory,
        &[],
        &["opencode"],
        "OpenCode"
    ),
    source!(
        common("~/.config/amp/plugins"),
        PluginFormat::Directory,
        &[],
        &["amp"],
        "Amp"
    ),
    // Antigravity CLI (agy) reads Gemini CLI's `.gemini` home, one directory
    // per installed plugin. A plugin's own skills/ is not a plugin row.
    source!(
        common("~/.gemini/config/plugins"),
        PluginFormat::Directory,
        &[],
        &["antigravity-cli"],
        "Antigravity CLI"
    ),
    // Augure Desktop's roots are macOS-only (registry/agents.rs), so these
    // sources are macos(...) too; a common(...) path would fail the ownership
    // test on Linux and Windows.
    source!(
        macos("~/.augure-desktop/plugins"),
        PluginFormat::Directory,
        &[],
        &["augure-desktop"],
        "Augure Desktop"
    ),
    source!(
        macos("~/.augure-desktop/desktop-plugins"),
        PluginFormat::Directory,
        &[],
        &["augure-desktop"],
        "Augure Desktop"
    ),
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
    // Cursor installs local plugins one directory per plugin.
    source!(
        common("~/.cursor/plugins/local"),
        PluginFormat::Directory,
        &[],
        &["cursor"],
        "Cursor"
    ),
    // Pi and Oh-My-Pi discover extension files from these directories.
    source!(
        common("~/.pi/agent/extensions"),
        PluginFormat::Directory,
        &[],
        &["pi"],
        "Pi"
    ),
    source!(
        common("~/.omp/agent/extensions"),
        PluginFormat::Directory,
        &[],
        &["omp"],
        "Oh-My-Pi"
    ),
    source!(
        common("~/.omp/plugins"),
        PluginFormat::Directory,
        &[],
        &["omp"],
        "Oh-My-Pi"
    ),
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
    source!(
        common("~/.minimax/plugins"),
        PluginFormat::Directory,
        &[],
        &["minimax"],
        "MiniMax"
    ),
    // Installed markers live under data/; cache/ and marketplaces/ do not.
    source!(
        common("~/.zcode/cli/plugins/data"),
        PluginFormat::Directory,
        &[],
        &["zcode"],
        "ZCode"
    ),
    PluginSource {
        path: common("~/.qwen/extensions"),
        format: PluginFormat::Directory,
        keys: &[],
        disabled_keys: &[],
        ignore: &[],
        manifest: Some("qwen-extension.json"),
        default_enabled: None,
        owners: &["qwen"],
        label: "Qwen",
    },
    source!(
        common("~/.junie/extensions"),
        PluginFormat::Directory,
        &[],
        &["junie"],
        "Junie"
    ),
    source!(
        common("~/.tabnine/extensions"),
        PluginFormat::Directory,
        &[],
        &["tabnine"],
        "Tabnine"
    ),
    source!(
        common("~/.codebuddy/plugins"),
        PluginFormat::Directory,
        &[],
        &["codebuddy"],
        "CodeBuddy"
    ),
    source!(
        common("~/.codebuddy/settings.json"),
        PluginFormat::JsonMap,
        &["enabledPlugins"],
        &["codebuddy"],
        "CodeBuddy"
    ),
    source!(
        common("~/.commandcode/plugins"),
        PluginFormat::Directory,
        &[],
        &["commandcode"],
        "Command Code"
    ),
    source!(
        common("~/.commandcode/settings.json"),
        PluginFormat::JsonArray,
        &["plugins"],
        &["commandcode"],
        "Command Code"
    ),
    source!(
        common("~/.cline/plugins"),
        PluginFormat::Directory,
        &[],
        &["cline"],
        "Cline"
    ),
    source!(
        common("~/.aider-desk/extensions"),
        PluginFormat::Directory,
        &[],
        &["aider-desk"],
        "AiderDesk"
    ),
    source!(
        common("~/.config/mimocode/mimocode.json"),
        PluginFormat::JsonArray,
        &["plugin"],
        &["mimocode"],
        "MiMoCode"
    ),
    source!(
        common("~/.config/mimocode/mimocode.jsonc"),
        PluginFormat::JsonArray,
        &["plugin"],
        &["mimocode"],
        "MiMoCode"
    ),
    source!(
        common("~/.config/mimocode/plugins"),
        PluginFormat::Directory,
        &[],
        &["mimocode"],
        "MiMoCode"
    ),
    // Goose's extensions map holds built-in and stdio entries; the reader
    // takes each entry's `enabled` flag.
    source!(
        unix(".config/goose/config.yaml"),
        PluginFormat::YamlMap,
        &["extensions"],
        &["goose"],
        "Goose"
    ),
    source!(
        windows("AppData/Roaming/Block/goose/config/config.yaml"),
        PluginFormat::YamlMap,
        &["extensions"],
        &["goose"],
        "Goose"
    ),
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
    source!(
        common("~/.vibe/plugins"),
        PluginFormat::Directory,
        &[],
        &["vibe"],
        "Vibe"
    ),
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
    source!(
        common("~/.smallcode/plugins"),
        PluginFormat::Directory,
        &[],
        &["smallcode"],
        "SmallCode"
    ),
    source!(
        unix(".config/smallcode/plugins"),
        PluginFormat::Directory,
        &[],
        &["smallcode"],
        "SmallCode"
    ),
    // Qoder's install directory is not documented; its settings map is.
    source!(
        common("~/.qoder/settings.json"),
        PluginFormat::JsonMap,
        &["enabledPlugins"],
        &["qoder"],
        "Qoder"
    ),
    source!(
        common("~/.factory/settings.json"),
        PluginFormat::JsonMap,
        &["enabledPlugins"],
        &["factory"],
        "Factory Droid"
    ),
    // Copilot CLI, the GitHub Copilot app and VS Code's Copilot harness share
    // this nested store: <marketplace>/<plugin> and _direct/<plugin>.
    source!(
        common("~/.copilot/installed-plugins"),
        PluginFormat::NestedDirectory,
        &[],
        &["copilot"],
        "GitHub Copilot"
    ),
    // VS Code's own marketplace plugin store. `installed.json` is an
    // externally readable installed list; enablement and local plugin folders
    // live in VS Code storage/settings and are not read.
    source!(
        common("~/.vscode/agent-plugins/installed.json"),
        PluginFormat::VsCodeInstalled,
        &["installed"],
        &["vscode"],
        "VS Code"
    ),
];
