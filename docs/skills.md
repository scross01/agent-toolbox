# Skills: what the scan reads

Agent Toolbox lists the Agent Skills each agent can load from its global
(`$HOME`) configuration. The engine is `crates/atb-core/src/skills.rs`; the
directory list is `crates/atb-core/src/registry/skill_sources.rs`, and the
shared-hub readers are `SHARED_READERS` in `crates/atb-core/src/registry.rs`.
This document records, agent by agent, what each vendor documents for its
user-level skill configuration and whether this build reads it.

Scope is the user's home directory. Project skill folders
(`.agents/skills/`, `.claude/skills/`, `.opencode/skills/`, … inside a
repository) are out of scope, as they are for MCP and plugins; where a vendor
documents only a project path, the table says so instead of inventing a home
path.

Three rules frame every row:

- A source must sit under a root the owning agent declares in
  `crates/atb-core/src/registry/agents.rs`. A vendor path outside those roots
  is not addable without first correcting the registry.
- A skill is a directory containing `SKILL.md`. A **flat** source lists
  immediate children; a **catalog** source (Augure CLI, Augure Desktop,
  MiMoCode, Hermes) descends through category folders until it finds a
  `SKILL.md`, but never into a skill's own resources. A catalog walk skips
  hidden folders except `.system`.
- A vendor's bundled library is read separately as a **built-in**: it has no
  install record, no copy count and no drift, and never adds to the installed
  total.

A `SKILL.md` that holds a plaintext credential raises one secret finding per
skill (up to three fields named, the value never shown); the per-agent table of
where each agent keeps credentials instead is in `docs/mcps.md`.

## How a skill copy is identified

Identity is the pair **(name, resolved real path)**. A skill reached through
the shared hub, through a symlink into it, and through an independent copy is
therefore classified rather than counted twice:

| State | Meaning |
|---|---|
| single | One real path, one agent |
| shared | One real path, several agents load it |
| duplicate | Several real paths with identical content |
| drift | Several real paths with different content. Line endings and runs of whitespace are normalised away first, so a reformatted copy is a duplicate, not drift |

A broken symlink is still reported as a copy, with no content. A setting that
switches a skill off for one app leaves the copy installed and marks it
`disabled` for that app; the setting belongs to the app, not the copy.

## What is read today

| Surface | Agent | Path | Shape |
|---|---|---|---|
| skills | claude | `~/.claude/skills` | flat directory |
| skills | shared | `~/.agents/skills` | flat directory, the de-facto hub |
| skills | shared | `~/.config/agents/skills` | flat directory |
| skills | commandcode | `~/.commandcode/skills` | flat directory |
| skills | codex | `~/.codex/skills` | flat directory (legacy location) |
| skills | opencode | `~/.config/opencode/skills` | flat directory |
| skills | zot | `$ZOT_HOME/skills` (`~/Library/Application Support/zot`, `~/.local/state/zot`, `%LOCALAPPDATA%\zot`) | flat directory |
| skills | kilo | `~/.kilocode/skills`, `~/.kilo/skills` | flat directories |
| skills | antigravity-cli | `~/.gemini/skills`, `~/.gemini/config/skills` | flat directories |
| skills | vibe | `~/.vibe/skills` | flat directory |
| skills | zcode | `~/.zcode/skills` | flat directory |
| skills | copilot | `~/.copilot/skills` | flat directory |
| skills | factory | `~/.factory/skills` | flat directory |
| skills | antigravity | `~/.agent/skills` | flat directory |
| skills | crush | `~/.config/crush/skills`, `%LOCALAPPDATA%\crush\skills` | flat directories |
| skills | kimi | `~/.kimi/skills`, `~/.kimi-code/skills` | flat directories |
| skills | cursor | `~/.cursor/skills` | flat directory |
| skills | omp | `~/.omp/agent/skills` | flat directory |
| skills | pi | `~/.pi/agent/skills` | flat directory |
| skills | amp | `~/.config/amp/skills` | flat directory |
| skills | mimocode | `~/.config/mimocode/skills` | catalog |
| skills | qwen | `~/.qwen/skills` | flat directory |
| skills | poolside | `~/.config/poolside/skills` | flat directory |
| skills | augure-cli | `~/.augure/skills` | catalog |
| skills | augure-desktop | `~/.augure-desktop/skills` | catalog |
| skills | hermes | `~/.hermes/skills` | catalog |
| skills | openhands | `~/.openhands/skills` | flat directory |
| skills | openworker | `~/.config/coworker/skills` | flat directory |
| skills | smallcode | `~/.smallcode/skills`, `~/.config/smallcode/skills` | flat directories |
| skills | kiro | `~/.kiro/skills` | flat directory |
| skills | cline | `~/.cline/skills` | flat directory |
| skills | roocode | `~/.roo/skills` | flat directory |
| skills | augment | `~/.augment/skills` | flat directory |
| skills | qoder | `~/.qoder/skills` | flat directory |
| skills | trae | `~/.trae/skills` | flat directory |
| skills | goose | `~/.goose/skills` | flat directory (legacy) |
| skills | zencoder | `~/.zencoder/skills` | flat directory (legacy) |
| skills | cherry | platform `CherryStudio/Data/Agents/.claude/skills` (Linux native and Flatpak) | flat directory |
| skills | windsurf | `~/.codeium/windsurf/skills` | flat directory |
| skills | junie | `~/.junie/skills` | flat directory |
| skills | codebuddy | `~/.codebuddy/skills` | flat directory |
| skills | forge | `~/.forge/skills` | flat directory |
| skills | grok | `~/.grok/skills` | flat directory |
| skills | minimax | `~/.minimax/skills` | flat directory |
| skills | devin, windsurf | `~/.config/devin/skills`, `%APPDATA%\devin\skills` | flat directories |
| skills | tabnine | `~/.tabnine/agent/skills` | flat directory |
| skills | rovodev | `~/.rovodev/skills` | flat directory |
| skills | aider-desk | `~/.aider-desk/skills` | flat directory |
| skills | openinterpreter | `~/.openinterpreter/skills` | flat directory (legacy) |
| skills | gptme | `~/.config/gptme/skills` | flat directory |
| skills | openclaw | `~/.openclaw/skills` | flat directory |
| skills | jcode | `~/.jcode/skills` | flat directory |
| skills | goose | `~/.config/goose/skills` | flat directory (platform config dir) |
| skills | hanzo | `~/.hanzo/dev/skills`, `~/.code/skills` | flat directories |
| skills | trae | `~/.trae-cn/skills` | flat directory (China build) |
| skills | warp | `~/.warp/skills` | flat directory |
| skills | continue | `~/.continue/skills` | flat directory |
| skills | ollama | `~/.ollama/skills` | flat directory |
| skills | muse | `~/.config/muse/skills` | flat directory |
| skills | antigravity-cli | `~/.gemini/antigravity-cli/skills`, `~/.gemini/antigravity/skills` (App surface) | flat directories |
| skills | jan | `~/.jan/skills`, platform Jan data `agent-workspace/skills` (Cowork; Linux Flatpak under `~/.var/app/ai.jan.Jan/data/Jan/data`) | flat directories |
| skills | freemilk | `~/Library/Application Support/FreeMilk/PCSkills` | flat directory, skills added in the Integrations tab |
| built-in | freemilk | `/Applications/FreeMilk.app/Contents/Resources/Skills/game`, `…/Skills/game3d`, `…/Skills/ios` | flat directories, one per project kind, shipped in the app bundle (29 + 3 + 1 = 33 skills) |
| built-in | minimax | `~/.minimax/.builtin-skills` | flat directory |
| built-in | augure-cli | `~/.augure/skills/.system` | inside its catalog |
| built-in | augure-desktop | `~/.augure-desktop/skills/.system` | inside its catalog |
| built-in | codex | `~/.codex/skills/.system` | flat directory |
| built-in | antigravity-cli | `~/.gemini/antigravity-cli/builtin/skills`, `…/builtin/contrib/skills`, `~/.gemini/antigravity/builtin/skills`, `~/.gemini/antigravity/builtin/contrib/skills` | flat directories (CLI and App surfaces) |
| built-in | openinterpreter | `~/.openinterpreter/skills/.system` | flat directory |
| built-in | copilot | `~/Library/Application Support/com.github.githubapp/app-skills` (macOS), `~/.local/share/com.github.githubapp/app-skills` (Linux), `%APPDATA%\com.github.githubapp\app-skills` (Windows) | flat directory, shipped by the GitHub Copilot app |

### Files that switch a skill off

| Agent | File | Key | Matching |
|---|---|---|---|
| Augure Desktop | `~/.augure-desktop/config.yaml` | `skills.disabled` | exact |
| Codex | `~/.codex/config.toml` | `skills.config` (`path`/`name`, `enabled`) | ordered rules, last wins |
| Hermes | `~/.hermes/config.yaml` | `skills.disabled` | exact |
| Gemini CLI | `~/.gemini/settings.json` | `skills.disabled` | exact |
| Qwen Code | `~/.qwen/settings.json` | `skills.disabled` | case-insensitive |
| GitHub Copilot | `~/.copilot/settings.json` | `disabledSkills` | case-insensitive |
| Crush | `~/.config/crush/crush.json` | `options.disabled_skills` | exact |
| Claude Code | `~/.claude/settings.json` | `skillOverrides` | only `"off"` disables |
| Mistral Vibe | `~/.vibe/config.toml` | `disabled_skills`, `enabled_skills` | names, globs, `re:` |
| FreeMilk | `~/Library/Application Support/FreeMilk/PCSkills/skills.json` | `off` | `<source>/<path>`: a `claude` or `codex` id is one copy's home-relative path, anything else is a skill name |
| FreeMilk | `~/Library/Preferences/ai.milq.mobile.plist` (UserDefaults) | `freemilk.skills.usesClaudeSkills`, `freemilk.skills.usesCodexSkills` | whole hub: `false` removes `~/.claude/skills`, or `~/.codex/skills` and `~/.agents/skills`; a switch that is absent is on |

The GitHub Copilot app shares `~/.copilot/settings.json`; GitHub documents
`disabledSkills` for Copilot CLI, and the app's own UI settings are opaque and
not read.

A missing toggle file is not a source with unknown contents: it means nothing
is switched off. A file that cannot be read is a finding; a file in an
unrecognised shape makes that agent's disabled set unknown, not empty. `~/.gemini/settings.json` belongs to the legacy `gemini` (Gemini CLI) row,
which shares `~/.gemini` with `antigravity-cli`. Antigravity's own settings file
`~/.gemini/antigravity-cli/settings.json` is read for providers; its skills are
read from `~/.gemini/config/skills/`, `~/.gemini/skills/` and its own surfaces.

## The shared hub and its readers

`~/.agents/skills` is the cross-tool convention, and `~/.claude/skills` is
read by Claude-compatible tools. `SHARED_READERS` records who loads each
source; a row read by an agent that does not own the file is marked *shared*,
never *owned*.

| Hub | Recorded readers |
|---|---|
| `~/.agents/skills` | codex, commandcode, cursor, antigravity-cli, antigravity, kilo, augure-cli, mimocode, roocode, cline, augment, kiro, zencoder, opencode, crush, vibe, zcode, omp, poolside, qwen, amp, goose, factory, openhands, pi, kimi, unsloth, smallcode, freebuff-cli, qoder, zot, copilot, warp, cherry, junie, hanzo, devin, openinterpreter, openclaw, minimax, tabnine, rovodev, zed, gptme, jcode, trae, grok, codebuff, raycast, freemilk, zero, bionic (off until enabled in Bionic) |
| `~/.claude/skills` | opencode, crush, goose, amp, unsloth, freebuff-cli, zot, cursor, augment, warp, cherry, kimi, kilo, gptme, minimax, grok, codebuff, raycast, freemilk, bionic (off until enabled in Bionic) |
| `~/.codex/skills` | cursor, kimi, minimax, freemilk, bionic (off until enabled in Bionic) |
| `~/.agent/skills` | factory, omp (the source itself is owned by antigravity) |
| `~/.config/agents/skills` | amp, crush, kimi, goose, cherry, raycast, bionic (off until enabled in Bionic) |
| `~/.gemini/config/skills` | antigravity, gemini, bionic (off until enabled in Bionic) |
| `~/.gemini/skills` | gemini, bionic (off until enabled in Bionic; the source itself is owned by antigravity-cli) |
| `~/.lmstudio/skills` | bionic (the source itself is owned by lmstudio) |

## Skills, agent by agent

Status: `match` reads what the vendor documents; `missing` reads none of it;
`partial` reads some of it; `unverified` is a declared source with no vendor
page behind it; `none documented` means the vendor documents no user-level
skill configuration, so an empty count is correct; `out of scope` means the
vendor only documents project-level skills.

| Agent | Documented user-level skills | Scan reads | Status | Source |
|---|---|---|---|---|
| aider | none | — | none documented | [docs](https://aider.chat/docs/config/options.html) |
| aider-desk | `~/.aider-desk/skills/` | same | match | [docs](https://aiderdesk.dev/docs/configuration/settings) |
| amp | `~/.config/agents/skills/`, `~/.agents/skills/`, `~/.config/amp/skills/`, `~/.claude/skills/` | all four | match; `amp.skills.path` is user-chosen and not read | [docs](https://ampcode.com/docs/customize/skills) |
| antigravity | `~/.gemini/config/skills/` (App, IDE and CLI) and legacy `~/.gemini/antigravity/skills/`; `.agent/skills` is a workspace compatibility dir | `~/.gemini/config/skills` as a shared reader, plus `~/.agent/skills` | partial: the legacy IDE path is read under `antigravity-cli` as the App surface, and `~/.agent` is documented as a workspace folder rather than a home-level one | [docs](https://antigravity.google/docs/ide/skills) |
| antigravity-cli | `~/.gemini/config/skills/`, `~/.gemini/skills/`, `~/.gemini/antigravity-cli/skills/`, App `~/.gemini/antigravity/skills/` and App built-ins | all of them | match | [docs](https://antigravity.google/docs/customization-discovery/) |
| gemini | `~/.gemini/skills/`, `~/.gemini/config/skills/` | both as shared readers | match for the shared directories; no own skill directory is declared | [docs](https://raw.githubusercontent.com/google-gemini/gemini-cli/main/docs/cli/skills.md) |
| augure-cli | `~/.augure/skills/` (category folders) | same, as a catalog, plus `.system` built-ins | match | [docs](https://augureai.ca/docs/cli) |
| augure-desktop | `~/.augure-desktop/skills/` (category folders) | same, as a catalog, plus `.system` built-ins | match | [docs](https://augureai.ca/docs) |
| augment | `~/.augment/skills/`, `~/.claude/skills/`, `~/.agents/skills/` | all three | match | [docs](https://docs.augmentcode.com/cli/skills) |
| cherry | app-data `Agents/.claude/skills/`, plus `~/.agents/skills` when export is on | both | match | [docs](https://cherryai.com/docs/en/advanced-basic/extensions/skills/) |
| claude | `~/.claude/skills/` | same | match | [docs](https://code.claude.com/docs/en/skills) |
| cline | `~/.cline/skills/`, `~/.agents/skills/` | both | match | [docs](https://docs.cline.bot/customization/skills) |
| codebuddy | `~/.codebuddy/skills/` | same | match | [docs](https://www.codebuddy.ai/docs/cli/skills) |
| codebuff | `~/.claude/skills/`, `~/.agents/skills/` | both, as shared readers | match | [docs](https://staging-api.freebuff.com/docs/tips/skills) |
| codex | `~/.agents/skills/`; deprecated `~/.codex/skills/` still loads; admin `/etc/codex/skills` | the first two; the admin path is outside `$HOME` | partial | [docs](https://learn.chatgpt.com/docs/customization/overview) |
| cody | none (project-local custom commands only) | — | none documented | [docs](https://sourcegraph.com/docs/cody) |
| commandcode | `~/.commandcode/skills/`, `~/.agents/skills/` | both | match | [docs](https://commandcode.ai/docs/skills) |
| continue | `~/.continue/skills/` | same | match | [repo](https://github.com/continuedev/continue) |
| copilot | `~/.copilot/skills/`, `~/.agents/skills/`; the GitHub Copilot app also ships flat `app-skills/` under its data dir | the two personal directories, and the app's `app-skills/` as built-ins, never counted as installed | partial: the bundled directory path is not documented by GitHub and is unverified on macOS | [docs](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference), [app](https://docs.github.com/en/copilot/how-tos/github-copilot-app/customize-github-copilot-app), [built-ins](https://docs.github.com/en/copilot/reference/github-copilot-app-reference/built-in-skills) |
| crush | `~/.config/crush/skills/`, `~/.agents/skills/`, `~/.claude/skills/`, `~/.config/agents/skills/` | all four | match | [docs](https://crush.charm.land/integrations/skills/) |
| cursor | `~/.cursor/skills/`, `~/.agents/skills/`, `~/.claude/skills/`, `~/.codex/skills/` | all four | match | [docs](https://cursor.com/docs) |
| deepseek-harness | none | — | none documented | [docs](https://deepseek-harness.github.io/deepseek-harness/) |
| devin | `~/.config/devin/skills/`, `~/.agents/skills/`, `~/.codeium/<channel>/skills/`, `~/.kiro/skills/` | first two, and the windsurf channel | partial: next/insiders channels and the Kiro reader are not declared | [docs](https://docs.devin.ai/cli/extensibility/skills/overview) |
| factory | `~/.factory/skills/`, `~/.agents/skills/`, `~/.agent/skills/` | all three | match | [docs](https://docs.factory.com/harness/skills) |
| forge | `~/forge/skills/` (vendor README) or `~/.forge/skills/` (recovery tooling) | `~/.forge/skills` | partial: the two documented global roots disagree | [repo](https://github.com/tailcallhq/forgecode/) |
| muse | Muse Code: `~/.config/muse/skills/`, `~/.agents/skills/`, `~/.claude/skills/`, `~/.codex/skills/` | `~/.config/muse/skills` and the shared hub | partial: the Claude and Codex readers are not recorded | [docs](https://meta-models.github.io/muse-code-sdk/next/guides/extend/skills/) |
| ollama | `~/.ollama/skills/` (the agent's user skill root, per its bundled skill-creator) | same | match | [source](https://github.com/ollama/ollama/blob/main/agent/skills.go) |
| freebuff | Desktop reads project `.agents/skills`; global skills sync through the app/cloud | no global directory | unverified | [docs](https://freebuff.com/docs/skills) |
| freebuff-cli | `~/.agents/skills/`, `~/.claude/skills/` | both | match | [docs](https://freebuff.com/docs/skills) |
| freemilk | The Skills tab's three groups: "Claude Skills" (`~/.claude/skills/`), "Codex Skills" (`~/.codex/skills/` and `~/.agents/skills/`), "Built-In Skills" (33 skills in the app bundle, no switch), plus the user's own `~/Library/Application Support/FreeMilk/PCSkills/`, where skills added in the Integrations tab are kept | `PCSkills` as its own source, the three hubs as shared readers, and the bundle's three category folders as built-ins; a skill switched off in the app is read from `PCSkills/skills.json`, and the two whole-hub switches from the app's UserDefaults, each marked for FreeMilk alone | match: a hub switched off removes that hub's copies, so a skill another hub also provides stays on | [site](https://www.freemilk.ai) |
| gptme | `~/.config/gptme/skills/`, `~/.claude/skills/`, `~/.agents/skills/` | all three | match | [docs](https://gptme.org/docs/skills.html) |
| goose | `~/.agents/skills/`, `~/.claude/skills/`, `.goose/skills/`, platform config skills | all four | match | [docs](https://goose-docs.ai/docs/guides/context-engineering/using-skills/) |
| grok | `~/.grok/skills/`, `~/.agents/skills/`, `~/.claude/skills/`, `~/.cursor/skills/` | own dir, with the hub and Claude recorded as shared readers | partial: the Cursor-compat reader is not recorded | [docs](https://docs.grok.com/build/features/skills-plugins-marketplaces) |
| hanzo | `~/.agents/skills/`, `$CODE_HOME/skills/` (`~/.code/skills`), `~/.hanzo/dev/skills`, legacy `~/.codex/skills` | hub, `~/.code/skills`, `~/.hanzo/dev/skills` | partial: the legacy Codex directory is not declared | [docs](https://docs.hanzo.ai/docs/dev/usage/skills/) |
| hermes | `~/.hermes/skills/` (category folders), `skills.external_dirs` | `~/.hermes/skills` as a catalog | match; external dirs are user-chosen and not read; hidden metadata folders such as `.archive/` (archived versions, all OS variants), `.curator_backups/`, `.hub/` and `.locks/` are ignored | [docs](https://hermesagent.com/docs/user-guide/features/skills) |
| iflow | `~/.iflow/skills/` | same | match | [docs](https://platform.iflow.cn/en/cli/examples/skill) |
| jan | `~/.jan/skills/`; project `~/.jan/projects/<slug>/skills`; Cowork store `<data>/agent-workspace/skills` | `~/.jan/skills` and the Cowork store | match for the user and Cowork scopes; project skills are out of scope | [docs](https://docs.jan.ai/agent/skills) |
| intent | `~/.intent/skills/`, `~/.agents/skills/`, `~/.claude/skills/`, `~/.augment/skills/` | all four | match | [docs](https://intentapp.dev/docs) |
| jcode | `~/.jcode/skills/`, `~/.agents/skills/` | both | match | [docs](https://jcode.sh/docs) |
| junie | `~/.junie/skills/`, `~/.agents/skills/` | both | match | [docs](https://junie.jetbrains.com/docs/agent-skills.html) |
| kilo | `~/.kilo/skills/`, `~/.kilocode/skills/`, `~/.agents/skills/`, `~/.claude/skills/` (compat) | all four | match | [docs](https://kilo.ai/docs/customize/skills) |
| kimi | `~/.kimi/skills/`, `~/.kimi-code/skills/`, `~/.claude/skills/`, `~/.codex/skills/`, `~/.config/agents/skills/`, `~/.agents/skills/` | all six | match | [docs](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/skills.html) |
| kiro | `~/.kiro/skills/`, `~/.agents/skills/` | both | match | [docs](https://kiro.dev/docs/skills/) |
| minimax | `~/.minimax/skills/`, `~/.agents/skills/`, `~/.claude/skills/`, `~/.codex/skills/` | own dir, with the other three as shared readers | match | [docs](https://code.minimax.io/docs/cli/configuration) |
| mimocode | `~/.config/mimocode/skills/` (recursive), `~/.agents/skills/`, `~/.claude/skills/` (opt-in), `~/.codex/skills/` (opt-in), built-ins under its data dir | own catalog, hub, Claude | partial: the Codex reader and the data-dir built-ins are not declared | [docs](https://mimo.xiaomi.com/mimocode/skills) |
| nanocoder | platform config dir (`~/.config/nanocoder`, `~/Library/Preferences/nanocoder`, `%APPDATA%\nanocoder`) | same | match | [docs](https://docs.nanocollective.org/nanocoder/docs/v1.32.0/features/skills/) |
| omp | `~/.omp/agent/skills/`, `~/.agents/skills/`, `~/.agent/skills/` | all three | match | [docs](https://omp.sh/docs/skills) |
| openclaw | `~/.openclaw/skills/` (managed), `~/.agents/skills/` | both | match | [docs](https://docs.openclaw.ai/skills) |
| opencode | `~/.config/opencode/skills/`, `~/.claude/skills/`, `~/.agents/skills/` | all three | match | [docs](https://opencode.ai/docs/skills/) |
| openhands | `~/.agents/skills/`, legacy `~/.openhands/skills/` | both | match | [docs](https://docs.openhands.dev/overview/skills) |
| openinterpreter | `~/.agents/skills/`, legacy `~/.openinterpreter/skills/`, bundled `.system` | own legacy and hub | partial: bundled skills under `.system` are not declared as built-in | [docs](https://www.openinterpreter.com/docs/terminal/skills) |
| openworker | `~/.config/coworker/skills/` | same | match | [docs](https://openworker.com) |
| paseo | none read: Paseo installs its four bundled orchestration skills into `~/.agents/skills/`, `~/.claude/skills/`, `~/.gemini/config/skills/` (legacy `~/.codex/skills/`) for the hosted agents, which keep the reader rows; it does not discover or load user skills | — | none documented | [docs](https://paseo.sh/docs/skills) |
| codenomad | none read: CodeNomad runs OpenCode; OpenCode's row owns its skills directory | — | none documented | — |
| openchamber | none read: OpenChamber runs OpenCode; OpenCode's row owns its skills directory | — | none documented | — |
| pi | `~/.pi/agent/skills/`, `~/.agents/skills/` | both | match | [docs](https://docs.pi.dev/latest/skills) |
| poolside | `~/.config/poolside/skills/`, `~/.agents/skills/` | both | match | [docs](https://docs.poolside.ai/skills) |
| qoder | `~/.qoder/skills/`, `~/.agents/skills/` (on by default since 1.1.11) | both | match | [docs](https://docs.qoder.com/cli/Skills.md) |
| qwen | `~/.qwen/skills/`, `~/.agents/skills/` | both | match | [docs](https://qwenlm.github.io/qwen-code-docs/en/users/features/skills/) |
| raycast | `~/.config/raycast/skills/`, `~/.agents/skills/`, `~/.claude/skills/`, `~/.config/agents/skills/` | all four | match; custom Skill Folders are stored in Raycast's encrypted settings DB and are not discoverable (add one with the registry overlay) | [docs](https://manual.raycast.com/ai/skills) |
| roocode | `~/.roo/skills/`, `~/.agents/skills/` | both | match | [docs](https://roocodeinc.github.io/Roo-Code/features/mcp/using-mcp-in-roo) |
| rovodev | `~/.rovodev/skills/`, `~/.agents/skills/` | both | match | [docs](https://support.atlassian.com/rovo/docs/extend-rovo-dev-cli-with-agent-skills/) |
| smallcode | `~/.smallcode/skills/`, `~/.config/smallcode/skills/`, `~/.agents/skills/`, `~/.claude/skills/` | all four | match | [repo](https://github.com/Doorman11991/smallcode) |
| t3code | none of its own; hosted provider CLIs (Claude, Codex, OpenCode, …) load their own skills | — | none documented; `settings.json` `disabledSkills` hides named skills from provider sessions and is not read | [docs](https://github.com/pingdotgg/t3code/blob/main/docs/user/tools.md) |
| tabnine | `~/.tabnine/agent/skills/`, `~/.agents/skills/` | both | match | [docs](https://docs.tabnine.com/main/getting-started/tabnine-cli/features/agent-skills) |
| trae | `~/.trae/skills/`; `~/.trae-cn/skills/` (China build); `~/.agents/skills` when enabled | all three | match | [docs](https://docs.trae.cn/ide_skills) |
| unsloth | skills stored in `studio.db` | none | unknown: a database surface, not a directory | [docs](https://unsloth.ai/docs/basics/mcp) |
| vibe | `~/.vibe/skills/`, `~/.agents/skills/` | both | match | [docs](https://docs.mistral.ai/vibe/code/cli/skills) |
| vscode | through the Copilot harness: `~/.copilot/skills/`, `~/.agents/skills/` | through the copilot sources; these are not attributed to `vscode` | partial: Local harness profile skills and configured `chat.agentSkillsLocations` are not read; current Copilot harness paths are read | [docs](https://code.visualstudio.com/docs/agent-customization/agent-skills) |
| warp | `~/.warp/skills/`, `~/.agents/skills/`, `~/.claude/skills/` | all three | match | [docs](https://docs.warp.dev/agents/capabilities/skills/) |
| windsurf | Devin Desktop (formerly Windsurf): `~/.codeium/windsurf/skills/`, `~/.config/devin/skills/`, `~/.agents/skills/` | the first two | partial: the shared-hub reader is not recorded | [docs](https://docs.devin.ai/cli/extensibility/skills/overview) |
| zcode | `~/.zcode/skills/`, `~/.agents/skills/` | both | match | [docs](https://www.zcode.network/en/docs/skill/) |
| zed | `~/.agents/skills/` | same, as a shared reader | match | [docs](https://zed.dev/docs/ai/skills.html) |
| zencoder | `~/.agents/skills/`, `~/.claude/skills/`, legacy `~/.zencoder/skills/` | all three | match | [docs](https://docs.zencoder.ai/features/skills) |
| zero | `~/.local/share/zero/skills/`, `~/.agents/skills/` | both | match for the shared hub; unverified for the own directory (observed from `zero skills add`/`list` in 0.15.1); no skill off-switch found | [site](https://zero.twigpine.com) |
| lmstudio | `~/.lmstudio/skills/` plus built-ins in `~/.lmstudio/.internal/skills` (9 bundled skills, separate from Bionic) | same; built-ins reported apart | unverified: observed from installed 0.4.32 (2026-12-30) | [docs](https://lmstudio.ai/) |
| bionic | shared `~/.lmstudio/skills/` (Bionic's user-global folder) plus built-ins in `~/.lmstudio/apps/bionic/.internal/skills` (14 bundled skills); other-app dirs are discovered but all off until listed in `skills.enabledOtherHarnessDirectories`; `skills.globalSkillOverrides` is not read | shared root as a reader, built-ins reported apart, and other-app dirs as shared with an off state | unverified: observed from installed 1.2.9 (2026-12-30); `hub/skills` is not counted as installed | [docs](https://lmstudio.ai/) |
| zot | `$ZOT_HOME/skills/`, `~/.claude/skills/`, `~/.agents/skills/` | all three | match | [docs](https://www.zot.sh/docs/skills) |

No user-level skill surface (a missing row is correct): aider, chatgpt, nod,
and deepseek-harness. Aider has no skills directory: conventions are read-only
context files loaded with `--read`.

Raycast also reads any folder the user adds under Settings → AI → Skills →
Skill Folders. That list lives in Raycast's encrypted settings database, so it
cannot be discovered on disk; a custom folder reaches this scan through
`~/.config/agent-toolbox/registry.toml` as a `[[skills]]` source, which is
re-read on every scan.

## Where discovery diverges

**FreeMilk's own directory and its bundled library.** FreeMilk keeps the skills the user added in `~/Library/Application Support/FreeMilk/PCSkills`, reads the three hubs at home level — "Claude Skills" gates `~/.claude/skills`, "Codex Skills" gates `~/.codex/skills` and `~/.agents/skills` — and always ships its own library: 33 skills inside the app bundle, one flat category folder per project kind (`game` 29, `game3d` 3, `ios` 1). The category folders are declared as built-in sources (they are outside `$HOME`, under the bundle declared as FreeMilk's desktop root), so they are reported apart and never counted as installed copies. The app has no switch for them. An individual skill is switched off in `PCSkills/skills.json`, beside the skills themselves: `off` lists `<source>/<path>` ids, where a `claude` or `codex` id names one hub copy by its home-relative path and any other id names a skill by its last component. A switched-off shared skill is marked for FreeMilk only — the owner keeps its copy loaded and installed — and the user's own added skills (`PCSkills/<name>`) are FreeMilk's copies like any other. The two whole-hub switches live in UserDefaults (`~/Library/Preferences/ai.milq.mobile.plist`, read as a property list): a switch that is false removes the hub's directories from what FreeMilk loads, so a skill a still-enabled hub also provides — `context7-mcp`, held by both `~/.agents/skills` and `~/.claude/skills` — stays on, and a skill loaded only from the switched-off hubs is marked off for FreeMilk alone. A switch that is absent is on, as the app defaults it; the project folders FreeMilk also reads (`.claude/skills`, `.agents/skills`, `.codex/skills`) are out of scope. The vendor publishes no developer documentation; the paths and the counts were read from the installed app 2.6.0 on 2026-12-26.

**Remaining vendor directories with no source.** Freebuff Desktop's global
read is unconfirmed (its docs describe project `.agents/skills` and cloud
sync), and Unsloth keeps skills in `studio.db`, which no filesystem reader
covers. Forge is the inverse case: this build reads `~/.forge/skills`, while
the vendor README names `~/forge/skills`.

**Antigravity ownership of `~/.gemini`.** The `antigravity-cli` row (named
Antigravity) owns `~/.gemini`; the App, IDE and VS Code extension share
`~/.gemini/config`. `~/.gemini/antigravity/skills` is now read as the App's
per-surface directory under that row, and the App built-ins under
`~/.gemini/antigravity/builtin/` are declared too. The IDE row reads
`config/skills` as a shared reader and owns `~/.agent/skills`; `~/.agent/skills`
is documented as a workspace compatibility folder but read at home level, which
the vendor does not confirm. The legacy `gemini` row reads `~/.gemini/skills`
and `~/.gemini/config/skills` as shared readers without owning them; its
`skills.disabled` toggle lives in `~/.gemini/settings.json`.

**Bundled libraries.** Open Interpreter's `.system` is declared as built-in.
The GitHub Copilot app's `app-skills/` directories for all three platforms are
declared as built-ins; GitHub lists built-ins but not the path. Linux is
observed, Windows corroborated, and macOS derived and unverified. The app's
WebView settings and localstorage are not read. MiMoCode's
`~/.local/share/mimocode/builtin_skills/<version>/skills` is still not: every
release keeps its own copy and no file names the active one, so declaring a
version would be a guess. Those skills are simply not counted. Repository and
project `.github/skills`, `.claude/skills` and `.agents/skills` are out of
scope, and `XDG_DATA_HOME` relocation is not expanded.

**Environment-relocated homes are not expanded.** `VIBE_HOME`,
`KIMI_CODE_HOME`, `MIMOCODE_HOME`, `MINIMAX_DATA_DIR`, `ZOT_HOME`,
`PI_CODING_AGENT_DIR`, `JCODE_HOME`, `GOOSE_PATH_ROOT`, `NANOCODER_CONFIG_DIR`
and `AIDER_DESK_HOME_DIR` all move a declared source. The scan reads the
default location.

**VS Code shares the Copilot harness paths.** `~/.copilot/skills` and
`~/.agents/skills` stay owned by `copilot`; `vscode` is not a shared reader.
VS Code's Copilot harness uses the native harness folders;
`chat.agentSkillsLocations` and profile-local skill locations are
deprecated/not read; project `.github/skills` and `.agents/skills` are out of
scope. The Local harness is deprecated and removed by February 2027.

**Recursive vendors are read one level deep.** Codex, MiMoCode, Factory,
Command Code, Pi and OMP document recursive discovery under a skills root; the
flat reader takes immediate children only, which misses grouped skills.

## Reader shapes

| Shape | Agents | Reader |
|---|---|---|
| Flat directory | most rows above | immediate children of the source |
| Catalog | Augure CLI, Augure Desktop, MiMoCode | descend to `SKILL.md`, stop at a skill |
| Built-in | MiniMax, Augure, Codex, Antigravity, GitHub Copilot app | separate table, never counted as a copy |
| Toggle names | Augure Desktop, Hermes, Gemini CLI, Qwen, GitHub Copilot, Crush | exact or case-insensitive name list |
| Toggle rules | Codex | ordered `[[skills.config]]`, last match wins |
| Toggle overrides | Claude Code | `skillOverrides` map, `"off"` only |
| Toggle filters | Mistral Vibe | exact, glob and `re:` patterns, allow-list wins |

Still absent:

| Shape | Agents | What it needs |
|---|---|---|
| Recursive flat scan | Codex, MiMoCode, Factory, Command Code, Pi, OMP | a depth limit that stops at `SKILL.md` |
| Code-embedded skills | OpenCode plugins, Kilo plugins, Cline plugins | inventory by path; never parse or execute |
| Database skills | Unsloth | a `studio.db` table reader |
| Remote catalogs | OpenCode `skills` URLs, Kilo `skills.urls` | HTTP catalogs are user-chosen, not local files |

## Local corroboration

Observed on the audit machine, names only:

- `~/.agents/skills` and `~/.claude/skills` both hold a `context7-mcp` skill; the
  hub is the install target most tools share.
- `~/.config/goose/skills` holds `find-skills`, `impeccable` and
  `web-design-guidelines`; `~/.goose/skills` does not exist.
- `~/.hanzo/dev/skills` holds `code-review`, `dev`, `hanzo-mcp`, `hanzo-oss`,
  `ui`.
- `~/.jcode/skills` holds `find-skills`; `~/.gemini/antigravity/skills` is empty,
  and `~/.gemini/antigravity/builtin/skills` holds 21 bundled skill directories.
- `~/.augure/skills/.system` exists, and `~/.augure-desktop/skills` is present.
- `~/.minimax/.builtin-skills` exists beside the installed `~/.minimax/skills`.
- `~/.local/share/com.github.githubapp/app-skills` exists with 15 bundled
  skill directories on the audit machine; no value was copied and no skill
  file was modified.
- `~/.local/share/mimocode/builtin_skills/<version>/skills` exists for many
  versions, none declared.

No skill file was modified to produce this audit.

## Evidence

Vendor pages, by group:

- Anthropic: [skills](https://code.claude.com/docs/en/skills),
  [.claude directory](https://code.claude.com/docs/en/claude-directory)
- OpenAI: [customization, skills and MCP](https://learn.chatgpt.com/docs/customization/overview)
- OpenCode: [skills](https://opencode.ai/docs/skills/)
- Cursor: [skills](https://cursor.com/docs)
- GitHub: [Copilot CLI config directory](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference),
  [add skills](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills),
  [GitHub Copilot app](https://docs.github.com/en/copilot/concepts/agents/github-copilot-app),
  [customize the app](https://docs.github.com/en/copilot/how-tos/github-copilot-app/customize-github-copilot-app),
  [built-in skills](https://docs.github.com/en/copilot/reference/github-copilot-app-reference/built-in-skills),
  [VS Code agent skills](https://code.visualstudio.com/docs/agent-customization/agent-skills),
  [Agent Skills reference](https://code.visualstudio.com/docs/agents/reference/agent-skills-reference),
  [migrate customizations](https://code.visualstudio.com/docs/agent-customization/migrate-customizations)
- Google: [Antigravity customization discovery](https://antigravity.google/docs/customization-discovery/),
  [IDE skills](https://antigravity.google/docs/ide/skills),
  [CLI migration](https://antigravity.google/docs/cli/gcli-migration/)
- Qwen: [skills](https://qwenlm.github.io/qwen-code-docs/en/users/features/skills/)
- Amp: [skills](https://ampcode.com/docs/customize/skills),
  [settings](https://ampcode.com/docs/cli/settings)
- Goose: [skills](https://goose-docs.ai/docs/guides/context-engineering/using-skills/)
- Augment: [skills](https://docs.augmentcode.com/cli/skills)
- Mistral: [Vibe skills](https://docs.mistral.ai/vibe/code/cli/skills)
- Charm: [Crush skills](https://crush.charm.land/integrations/skills/)
- Poolside: [skills](https://docs.poolside.ai/skills)
- Kimi: [skills](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/skills.html)
- ZCode: [skills](https://www.zcode.network/en/docs/skill/)
- Factory: [skills](https://docs.factory.com/harness/skills)
- Junie: [agent skills](https://junie.jetbrains.com/docs/agent-skills.html)
- Cline: [skills](https://docs.cline.bot/customization/skills)
- Roo Code: [skills](https://roocodeinc.github.io/Roo-Code/features/mcp/using-mcp-in-roo)
- Kilo: [skills](https://kilo.ai/docs/customize/skills)
- Zot: [skills](https://www.zot.sh/docs/skills)
- Hermes: [skills](https://hermesagent.com/docs/user-guide/features/skills)
- Command Code: [skills](https://commandcode.ai/docs/skills)
- Pi: [skills](https://docs.pi.dev/latest/skills)
- Oh-My-Pi: [skills](https://omp.sh/docs/skills)
- Devin: [skills](https://docs.devin.ai/cli/extensibility/skills/overview)
- Tabnine: [agent skills](https://docs.tabnine.com/main/getting-started/tabnine-cli/features/agent-skills)
- Rovo Dev: [agent skills](https://support.atlassian.com/rovo/docs/extend-rovo-dev-cli-with-agent-skills/)
- AiderDesk: [settings](https://aiderdesk.dev/docs/configuration/settings)
- Open Interpreter: [skills](https://www.openinterpreter.com/docs/terminal/skills)
- gptme: [skills](https://gptme.org/docs/skills.html)
- OpenClaw: [skills](https://docs.openclaw.ai/skills)
- Zed: [skills](https://zed.dev/docs/ai/skills.html)
- Warp: [skills](https://docs.warp.dev/agents/capabilities/skills/)
- iFlow: [skills](https://platform.iflow.cn/en/cli/examples/skill)
- Trae: [skills](https://docs.trae.cn/ide_skills)
- MiniMax: [configuration](https://code.minimax.io/docs/cli/configuration)
- MiMoCode: [skills](https://mimo.xiaomi.com/mimocode/skills)
- Nanocoder: [skills](https://docs.nanocollective.org/nanocoder/docs/v1.32.0/features/skills/)
- Hanzo: [skills](https://docs.hanzo.ai/docs/dev/usage/skills/)
- Jcode: [docs](https://jcode.sh/docs)
- SmallCode: [repository](https://github.com/Doorman11991/smallcode)
- Muse: [skills](https://meta-models.github.io/muse-code-sdk/next/guides/extend/skills/)
- Ollama: [agent skills source](https://github.com/ollama/ollama/blob/main/agent/skills.go)
- Forge: [repository](https://github.com/tailcallhq/forgecode/)
