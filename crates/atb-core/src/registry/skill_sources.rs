//! Skill sources: the directories an agent loads skills from, the hubs several
//! agents share, and the settings files that switch a skill off per agent.

use super::{SkillSource, SkillToggleFormat, SkillToggleSource};
use crate::platform::{common, linux, macos, unix, windows};

/// Skill libraries that group skills into category folders instead of one
/// directory per skill. Augure's CLI keeps its built-ins under a hidden
/// `.system` folder, and its desktop app nests skills up to two categories deep
/// (`mlops/inference/...`), so neither is readable one level down. Every other
/// source is flat and must stay that way: descending into a skill's own
/// `references/` could count example skills as installed ones.
pub(super) const CATALOG_SKILL_SOURCES: &[&str] = &[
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
