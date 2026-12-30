//! Skill sources: the directories an agent loads skills from, the hubs several
//! agents share, and the settings files that switch a skill off per agent.

use super::{SkillSource, SkillToggleFormat, SkillToggleSource};
use crate::platform::{common, linux, macos, unix, windows};

/// Skill libraries that group skills into category folders instead of one
/// directory per skill. Augure's CLI and desktop app nest skills up to two
/// categories deep (`mlops/inference/...`), so neither is readable one level
/// down. Every other source is flat and must stay that way: descending into a
/// skill's own `references/` could count example skills as installed ones.
///
/// A catalog walk may descend into a vendor's hidden `.system` folder; those
/// skills are read as built-in and never counted as installed copies (see
/// `BUILTIN_SKILL_SOURCES`). Every other hidden folder in a catalog is
/// skipped, and flat sources are not filtered: Hermes keeps archived skill
/// versions under `.archive/` (including its macOS, Linux and Windows
/// variants) beside `.curator_backups/`, `.hub/` and `.locks/`, none of which
/// are active skills.
pub(super) const CATALOG_SKILL_SOURCES: &[&str] = &[
    "~/.augure/skills",
    "~/.augure-desktop/skills",
    "~/.config/mimocode/skills",
    // Hermes groups skills into category folders (`mlops/axolotl/SKILL.md`).
    "~/.hermes/skills",
];

/// Skills a vendor ships inside its own installation, read so an agent's own
/// library is not mistaken for skills the user installed.
///
/// They never enter the merged skills sources: a built-in has no user copy, no install
/// record and no drift, so reading one as a copy would invent an install. Every
/// path must still sit under the owner's declared root. Augure is absent on
/// purpose: its built-ins live under `.system` inside a catalog source, which
/// already reads them.
pub const BUILTIN_SKILL_SOURCES: &[SkillSource] = &[
    // MiniMax Code seeds its library on first run and rewrites it on update.
    SkillSource {
        path: common("~/.minimax/.builtin-skills"),
        owners: &["minimax"],
        label: "MiniMax Code",
    },
    // Augure's catalog source walks its own `.system` folder, so the folder is
    // declared here as well: that is what sets those skills aside as built-in
    // instead of counting them as installed copies.
    SkillSource {
        path: unix("~/.augure/skills/.system"),
        owners: &["augure-cli"],
        label: "Augure CLI",
    },
    SkillSource {
        path: macos("~/.augure-desktop/skills/.system"),
        owners: &["augure-desktop"],
        label: "Augure Desktop",
    },
    // Codex keeps its bundled skills one level below its skills directory, in a
    // hidden `.system` folder; the ordinary walk reads one directory per skill
    // and stops at `.system`, so they are only visible here.
    SkillSource {
        path: common("~/.codex/skills/.system"),
        owners: &["codex"],
        label: "Codex",
    },
    // Antigravity CLI ships its own skills and a contributed set beside them.
    SkillSource {
        path: common("~/.gemini/antigravity-cli/builtin/skills"),
        owners: &["antigravity-cli"],
        label: "Antigravity",
    },
    SkillSource {
        path: common("~/.gemini/antigravity-cli/builtin/contrib/skills"),
        owners: &["antigravity-cli"],
        label: "Antigravity",
    },
    // The Antigravity App ships its own built-in skill sets under the shared profile.
    SkillSource {
        path: common("~/.gemini/antigravity/builtin/skills"),
        owners: &["antigravity-cli"],
        label: "Antigravity",
    },
    SkillSource {
        path: common("~/.gemini/antigravity/builtin/contrib/skills"),
        owners: &["antigravity-cli"],
        label: "Antigravity",
    },
    // Open Interpreter refreshes its embedded bundle here; it is a vendor
    // cache, not a user install.
    SkillSource {
        path: common("~/.openinterpreter/skills/.system"),
        owners: &["openinterpreter"],
        label: "Open Interpreter",
    },
    // The GitHub Copilot app ships its skill library under its Tauri data dir.
    // ~/.copilot is shared with Copilot CLI for personal config; these are the
    // app's own bundled skills, one flat directory per skill, never installed copies.
    SkillSource {
        path: macos("~/Library/Application Support/com.github.githubapp/app-skills"),
        owners: &["copilot"],
        label: "GitHub Copilot app",
    },
    SkillSource {
        path: linux("~/.local/share/com.github.githubapp/app-skills"),
        owners: &["copilot"],
        label: "GitHub Copilot app",
    },
    SkillSource {
        path: windows("AppData/Roaming/com.github.githubapp/app-skills"),
        owners: &["copilot"],
        label: "GitHub Copilot app",
    },
    // FreeMilk ships 33 skills inside the app bundle, one flat directory per
    // project kind (game 29, game3d 3, ios 1: read 2026-12-26 from 2.6.0). The
    // app has no switch for them — they always ship — and they sit outside
    // $HOME, under the bundle declared as FreeMilk's desktop root.
    SkillSource {
        path: macos("/Applications/FreeMilk.app/Contents/Resources/Skills/game"),
        owners: &["freemilk"],
        label: "FreeMilk",
    },
    SkillSource {
        path: macos("/Applications/FreeMilk.app/Contents/Resources/Skills/game3d"),
        owners: &["freemilk"],
        label: "FreeMilk",
    },
    SkillSource {
        path: macos("/Applications/FreeMilk.app/Contents/Resources/Skills/ios"),
        owners: &["freemilk"],
        label: "FreeMilk",
    },
    // LM Studio copies its 9 bundled skills into its home's .internal/skills;
    // Bionic keeps its own, separate 14-skill bundle under apps/bionic.
    SkillSource {
        path: common("~/.lmstudio/.internal/skills"),
        owners: &["lmstudio"],
        label: "LM Studio",
    },
    SkillSource {
        path: common("~/.lmstudio/apps/bionic/.internal/skills"),
        owners: &["bionic"],
        label: "Bionic",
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
        hubs: &[],
    },
    SkillToggleSource {
        path: common("~/.codex/config.toml"),
        agent: "codex",
        key: "skills.config",
        format: SkillToggleFormat::TomlSkillConfig,
        ignore_case: false,
        label: "Codex",
        hubs: &[],
    },
    SkillToggleSource {
        // Hermes is modelled on Unix only, so its settings file is too.
        path: unix("~/.hermes/config.yaml"),
        agent: "hermes",
        key: "skills.disabled",
        format: SkillToggleFormat::YamlNames,
        ignore_case: false,
        label: "Hermes",
        hubs: &[],
    },
    SkillToggleSource {
        path: common("~/.gemini/settings.json"),
        agent: "gemini",
        key: "skills.disabled",
        format: SkillToggleFormat::JsonNames,
        ignore_case: false,
        label: "Gemini CLI",
        hubs: &[],
    },
    SkillToggleSource {
        path: common("~/.qwen/settings.json"),
        agent: "qwen",
        key: "skills.disabled",
        format: SkillToggleFormat::JsonNames,
        // Qwen Code matches a skill name in any letter case.
        ignore_case: true,
        label: "Qwen Code",
        hubs: &[],
    },
    SkillToggleSource {
        path: common("~/.copilot/settings.json"),
        agent: "copilot",
        key: "disabledSkills",
        format: SkillToggleFormat::JsonNames,
        // Copilot CLI matches a skill name in any letter case.
        ignore_case: true,
        label: "GitHub Copilot",
        hubs: &[],
    },
    SkillToggleSource {
        path: common("~/.config/crush/crush.json"),
        agent: "crush",
        key: "options.disabled_skills",
        format: SkillToggleFormat::JsonNames,
        ignore_case: false,
        label: "Crush",
        hubs: &[],
    },
    SkillToggleSource {
        path: common("~/.claude/settings.json"),
        agent: "claude",
        key: "skillOverrides",
        format: SkillToggleFormat::JsonSkillOverrides,
        ignore_case: false,
        label: "Claude Code",
        hubs: &[],
    },
    SkillToggleSource {
        path: common("~/.vibe/config.toml"),
        agent: "vibe",
        // The reader also reads the paired `enabled_skills` key.
        key: "disabled_skills",
        format: SkillToggleFormat::TomlSkillFilters,
        ignore_case: false,
        label: "Mistral Vibe",
        hubs: &[],
    },
    // FreeMilk records a switched-off skill beside its own skills rather than in
    // a settings file: `PCSkills/skills.json` holds `off`, a list of
    // `<source>/<path>` ids (read 2026-12-26 from 2.6.0).
    SkillToggleSource {
        path: macos("~/Library/Application Support/FreeMilk/PCSkills/skills.json"),
        agent: "freemilk",
        key: "off",
        format: SkillToggleFormat::JsonOffPaths,
        ignore_case: false,
        label: "FreeMilk",
        hubs: &[],
    },
    // FreeMilk's two whole-hub switches live in UserDefaults, not in a config
    // file: false for `freemilk.skills.usesClaudeSkills` removes
    // ~/.claude/skills, false for `freemilk.skills.usesCodexSkills` removes
    // ~/.codex/skills and ~/.agents/skills (read 2026-12-26 from 2.6.0).
    SkillToggleSource {
        path: macos("~/Library/Preferences/ai.milq.mobile.plist"),
        agent: "freemilk",
        key: "freemilk.skills.",
        format: SkillToggleFormat::PlistSwitches,
        ignore_case: false,
        label: "FreeMilk",
        hubs: &[],
    },
    // Bionic discovers skills in other apps' directories, but every directory
    // is off until the user lists it in `skills.enabledOtherHarnessDirectories`
    // (an absolute path list in Bionic's settings; observed from 1.2.9).
    SkillToggleSource {
        path: common("~/.lmstudio/apps/bionic/.internal/settings.json"),
        agent: "bionic",
        key: "skills.enabledOtherHarnessDirectories",
        format: SkillToggleFormat::JsonEnabledHubs,
        ignore_case: false,
        label: "Bionic",
        hubs: &[
            "~/.claude/skills",
            "~/.agents/skills",
            "~/.codex/skills",
            "~/.cursor/skills",
            "~/.copilot/skills",
            "~/.gemini/skills",
            "~/.gemini/config/skills",
            "~/.codeium/windsurf/skills",
            "~/.config/opencode/skills",
            "~/.cline/skills",
            "~/.roo/skills",
            "~/.kiro/skills",
            "~/.config/agents/skills",
            "~/.config/amp/skills",
            "~/.pi/agent/skills",
        ],
    },
];
