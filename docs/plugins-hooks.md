# Plugins and hooks: what the scan reads

Agent Toolbox lists the plugins and hooks each agent declares in its own
configuration. The engine is `crates/atb-core/src/extensions.rs`; the file
list is `crates/atb-core/src/registry/plugin_sources.rs` and
`hook_sources.rs`. This document records, agent by agent, what each vendor
documents for its global (`$HOME`) configuration and whether this build reads
it.

Scope is the user's home directory. Project-local plugin and hook files are
out of scope, as they are for MCP and skills; where a vendor documents only a
project file, the table says so rather than inventing a home path.

Two rules frame every row:

- A source must sit under a root the owning agent declares in
  `crates/atb-core/src/registry/agents.rs`. A vendor path outside those roots
  is not addable without first correcting the registry.
- A directory source lists immediate children. A vendor-aware directory reader
  filters reserved child names (`ignore`) and can require a manifest
  (`manifest`); a plugin one level deeper uses a nested reader (see Reader
  shapes).

Paths marked **(local)** existed on the audit machine. That is evidence a
scan of this home would find something there, not a documentation citation.
Empty directories are still sources: an empty `~/.minimax/plugins` means the
agent reads that path, not that it has no plugin system.

## What is read today

| Surface | Agent | Path | Shape |
|---|---|---|---|
| plugins | claude | `~/.claude/settings.json` | `enabledPlugins` map |
| plugins | codex | `~/.codex/config.toml` | `[plugins.<name>]` tables |
| plugins | opencode | `~/.config/opencode/opencode.json(c)` | `plugin` / `plugins` array |
| plugins | opencode | `~/.config/opencode/plugins/` | directory |
| plugins | amp | `~/.config/amp/plugins/` | directory |
| plugins | antigravity-cli | `~/.gemini/config/plugins/` | directory |
| plugins | antigravity | `~/.gemini/antigravity-ide/plugins/` | directory |
| plugins | gemini | `~/.gemini/extensions/` | directory + `gemini-extension.json` |
| plugins | augure-desktop | `~/.augure-desktop/plugins/`, `desktop-plugins/` | directories (unverified) |
| plugins | hermes | `~/.hermes/config.yaml` | `plugins.enabled` allow-list, `plugins.disabled` deny-list |
| plugins | hermes | `~/.hermes/plugins/` | directory + `plugin.yaml`; reserved sub-categories ignored |
| plugins | cursor | `~/.cursor/plugins/local/` | directory |
| plugins | pi | `~/.pi/agent/extensions/` | directory |
| plugins | omp | `~/.omp/agent/extensions/`, `~/.omp/plugins/` | directories |
| plugins | grok | `~/.grok/plugins/` | directory; `marketplaces/` and the index ignored |
| plugins | minimax | `~/.minimax/plugins/` | directory |
| plugins | zcode | `~/.zcode/cli/plugins/data/` | directory, `name@marketplace` |
| plugins | qwen | `~/.qwen/extensions/` | directory + `qwen-extension.json` |
| plugins | junie | `~/.junie/extensions/` | directory |
| plugins | tabnine | `~/.tabnine/extensions/` | directory |
| plugins | codebuddy | `~/.codebuddy/plugins/` | directory |
| plugins | codebuddy | `~/.codebuddy/settings.json` | `enabledPlugins` map |
| plugins | commandcode | `~/.commandcode/plugins/` | directory |
| plugins | commandcode | `~/.commandcode/settings.json` | `plugins` array |
| plugins | cline | `~/.cline/plugins/` | directory |
| plugins | aider-desk | `~/.aider-desk/extensions/` | directory |
| plugins | mimocode | `~/.config/mimocode/mimocode.json(c)` | `plugin` array |
| plugins | mimocode | `~/.config/mimocode/plugins/` | directory |
| plugins | goose | `~/.config/goose/config.yaml`, Windows `%APPDATA%\Block\goose\config\config.yaml` | `extensions` map |
| plugins | vibe | `~/.vibe/config.toml` | `enabled_plugins` allow-list, `disabled_plugins` deny-list |
| plugins | vibe | `~/.vibe/plugins/` | directory |
| plugins | gptme | `~/.config/gptme/config.toml` | `plugins.enabled` allow-list |
| plugins | smallcode | `~/.smallcode/plugins/`, `~/.config/smallcode/plugins/` | directories |
| plugins | qoder | `~/.qoder/settings.json` | `enabledPlugins` map |
| plugins | factory | `~/.factory/settings.json` | `enabledPlugins` map |
| plugins | paseo | `~/.paseo/config.json` | `plugins` map, gated by root `pluginsEnabled` |
| plugins | intent | `~/.intent/plugins.json` | `plugins` map with per-entry `enabled` |
| hooks | claude | `~/.claude/settings.json` | `hooks` nested |
| hooks | codex | `~/.codex/hooks.json`, `~/.codex/config.toml` | `hooks` nested / TOML (`[hooks.state]` trust metadata skipped) |
| hooks | cursor | `~/.cursor/hooks.json` | `hooks` flat |
| hooks | factory | `~/.factory/hooks.json`, `settings.json` | flat / nested |
| hooks | antigravity-cli | `~/.gemini/config/hooks.json` | top-level hook-set map |
| hooks | gemini | `~/.gemini/settings.json` | `hooks` nested |
| hooks | hermes | `~/.hermes/config.yaml` | `hooks:` YAML event map |
| hooks | hermes | `~/.hermes/hooks/` | `<name>/HOOK.yaml` + `handler.py`, `events:` list |
| hooks | augment | `~/.augment/settings.json` | `hooks` nested |
| hooks | junie | `~/.junie/config.json` | `hooks` nested |
| hooks | tabnine | `~/.tabnine/agent/settings.json` | `hooks` nested |
| hooks | codebuddy | `~/.codebuddy/settings.json` | `hooks` nested |
| hooks | qoder | `~/.qoder/settings.json` | `hooks` nested |
| hooks | commandcode | `~/.commandcode/settings.json` | `hooks` nested |
| hooks | iflow | `~/.iflow/settings.json` | `hooks` nested |
| hooks | qwen | `~/.qwen/settings.json` | `hooks` nested |
| hooks | copilot | `~/.copilot/settings.json` | `hooks` nested |
| hooks | copilot | `~/.copilot/hooks/` | one `{ "hooks": … }` JSON file each |
| hooks | devin | `~/.config/devin/config.json`, Windows `%APPDATA%\devin\config.json` | `hooks` nested |
| hooks | grok | `~/.grok/hooks/` | one `{ "hooks": … }` JSON file each |
| hooks | kimi | `~/.kimi/config.toml`, `~/.kimi-code/config.toml` | `[[hooks]]` array |
| hooks | vibe | `~/.vibe/hooks.toml` | `[[hooks]]` array |
| hooks | jan | `~/.jan/config.toml` | `[[hooks]]` array |
| hooks | jcode | `~/.jcode/config.toml` | `[hooks]` event map |
| hooks | poolside | `~/.config/poolside/settings.yaml` | `hooks:` YAML event map |

Two enablement models are read directly. Claude, CodeBuddy, Qoder, Factory and
Codex give each plugin an entry whose `enabled` flag (or bool) is the state.
Hermes, Vibe and gptme use allow-lists: a name in `enabled` is enabled, and a
name in the sibling deny-list is disabled even when both mention it. gptme's
`plugins.paths` is a discovery setting, not a plugin list, and is never read as
one. Every other source leaves `enabled` unknown rather than guessing.

LM Studio and Bionic ship bundled extension packs under
`~/.lmstudio/extensions/plugins` (`rag-v1`, `js-code-sandbox`), but expose no
verified user-level plugin or hook configuration file, so both surfaces are
unsupported for both rows.

## Plugins

Status: `match` reads the documented user-level file; `missing` reads none of
it; `partial` reads some of it; `unverified` is a source with no vendor page
behind it; `none documented` means the vendor documents no user-level plugin
configuration, so an empty count is correct.

| Agent | Documented user-level plugins | Scan reads | Status | Source |
|---|---|---|---|---|
| aider | none | — | none documented | [docs](https://aider.chat/docs/config/options.html) |
| aider-desk | `~/.aider-desk/extensions/` (TS/JS file or folder) | same | match | [docs](https://aiderdesk.dev/docs/extensions) |
| amp | `~/.config/amp/plugins/` (TS/JS modules) | same | match | [docs](https://ampcode.com/docs/customize/plugins) |
| antigravity | `~/.gemini/antigravity-ide/plugins/` (`plugin.json` per plugin) | same | match on the audit host; the VS Code extension shares the profile | [docs](https://antigravity.google/docs/) |
| antigravity-cli | agy: `~/.gemini/config/plugins/` | `~/.gemini/config/plugins/` | match for agy; Gemini CLI's extensions are read under `gemini` | [agy](https://antigravity.google/docs/hooks/) |
| augure-desktop | none documented | `~/.augure-desktop/plugins/`, `desktop-plugins/` | unverified | [docs](https://augureai.ca/docs) |
| augment | no global plugin directory; hooks ship inside an enabled plugin | — | none documented | [docs](https://docs.augmentcode.com/cli/hooks) |
| claude | `~/.claude/settings.json` → `enabledPlugins` | same | match | [docs](https://code.claude.com/docs/en/plugins-reference) |
| cline | `~/.cline/plugins/` (JS/TS plugin objects) | same | match | [docs](https://docs.cline.bot/sdk/plugins) |
| codebuddy | `~/.codebuddy/plugins/`; `settings.json` → `enabledPlugins` | both | match | [docs](https://www.codebuddy.ai/docs/cli/plugins-reference) |
| codex | `~/.codex/config.toml` → `[plugins.<name>]`, `[marketplaces.*]` | `[plugins]` | match | [docs](https://developers.openai.com/codex/config-reference) |
| cody | none | — | none documented | [docs](https://sourcegraph.com/docs/cody) |
| commandcode | `~/.commandcode/plugins/`, `~/.agents/plugins/`, `settings.json` → `plugins[]` | the first and last | partial: `~/.agents/plugins/` is outside the declared root | [docs](https://commandcode.ai/docs/settings) |
| copilot | `~/.copilot/installed-plugins/<marketplace>/<plugin>/` and `~/.copilot/installed-plugins/_direct/<plugin>/` (shared by Copilot CLI, the GitHub Copilot app and VS Code's Copilot harness) | the nested store, read under `copilot` | partial: installed copies are read; the CLI enablement state in `config.json` / `settings.json` is not read | [docs](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-plugin-reference), [app](https://docs.github.com/en/copilot/how-tos/github-copilot-app/customize-github-copilot-app) |
| crush | `~/.config/crush/plugins/*.sh` | — | missing | [docs](https://crush.charm.land/plugins/index) |
| cursor | `~/.cursor/plugins/local/<plugin>/`; marketplace cache undocumented | `~/.cursor/plugins/local/` | match for the documented local scope | [docs](https://cursor.com/docs/plugins.md) |
| deepseek-harness | `~/.dsh/profiles/<name>/package.json` + `cordis.patch.yml`; `~/.dsh/cordis.patch.yml` | — | missing | [docs](https://deepseek-harness.github.io/deepseek-harness/en/develop/basic/config.md) |
| devin | no global path documented (`devin plugins install`) | — | none documented | [docs](https://docs.devin.ai/cli/extensibility/plugins/overview.md) |
| factory | `.factory-plugin/plugin.json`; install directory not documented; `enabledPlugins` in settings | `enabledPlugins` | partial; the install tree is unverified | [docs](https://docs.factory.ai/harness/plugins) |
| forge | `~/forge/plugins/` (README) / `~/.forge` canonical config; `[plugins]` in `.forge.toml` | — | missing (path needs confirming) | [PR](https://github.com/antinomyhq/forgecode/pull/2919) |
| freemilk | none | — | none documented | [site](https://www.freemilk.ai) |
| goose | `~/.config/goose/config.yaml` → `extensions:` map | same | match | [docs](https://github.com/block/goose/blob/main/documentation/docs/guides/config-files.md) |
| gptme | `plugins.paths` directories; `plugins.enabled` filter | `plugins.enabled` | partial: paths are user-chosen and unchecked | [docs](https://gptme.org/docs/plugins.html) |
| grok | `~/.grok/plugins/`, marketplace installs below it, `[plugins] paths` | `~/.grok/plugins/` direct children | partial: marketplaces and `paths` are not enumerated | [docs](https://docs.grok.com/build/features/skills-plugins-marketplaces) |
| hermes | `~/.hermes/plugins/` (one directory per plugin, `plugin.yaml`), allow-list `plugins.enabled` | directory, allow-list and deny-list | match | [docs](https://hermesagent.com/docs/user-guide/features/plugins) |
| intent | `~/.intent/plugins/<name>/`; daemon registry `~/.intent/plugins.json` (`plugins` map with per-entry `enabled`) | `~/.intent/plugins.json` | match for the registry; hand-placed folders absent from `plugins.json` are not listed | [docs](https://intentapp.dev/docs) |
| iflow | no manifest system; packages install into `~/.iflow/` subdirectories | — | none documented | [docs](https://platform.iflow.cn/en/cli/configuration/settings) |
| jan | `~/.jan/projects/<slug>/plugins/<name>/`; `[plugins]` toggles in `config.toml` | — | out of scope: project-scoped | [docs](https://docs.jan.ai/agent/plugins) |
| junie | `~/.junie/extensions/` (bundles; `extensions-default-location` override) | same | match | [docs](https://junie.jetbrains.com/docs/junie-cli-extensions.html) |
| kilo | `~/.config/kilo/plugin/` (singular); `kilo.json(c)` → `plugin[]` | — | missing | [docs](https://kilo.ai/docs/automate/extending/plugins) |
| kimi | no global plugin directory; kimi-code manifests only | — | none documented | [docs](https://moonshotai.github.io/kimi-cli/en/configuration/config-files.html) |
| kiro | none file-based (Powers are marketplace/UI) | — | none documented | [docs](https://kiro.dev/docs/hooks) |
| mimocode | `~/.config/mimocode/mimocode.json(c)` → `plugin[]`, `plugins/` dir, `hooks/*.ts` | the arrays and directory | partial: code hooks are not inventoried | [docs](https://mimo.xiaomi.com/mimocode/config-files) |
| minimax | `~/.minimax/plugins/` (local marketplace) | same | match | [docs](https://code.minimax.io/docs/cli/configuration) |
| muse | `~/.local/share/muse/plugins/` | — | missing (no declared root) | [docs](https://meta-models.github.io/muse-code-sdk/next/guides/plugins/concepts/hooks/) |
| nanocoder | project-only `.nanocoder/plugins/*.mjs` | — | out of scope | [docs](https://docs.nanocollective.org/nanocoder/docs/v1.32.0/configuration/) |
| openclaw | `~/.openclaw/openclaw.json` → `plugins` (JSON5) | — | missing | [docs](https://docs.openclaw.ai/) |
| opencode | `~/.config/opencode/opencode.json(c)` → `plugin[]`, `plugins/` dir | both | match | [docs](https://opencode.ai/docs/plugins/) |
| openhands | no global plugin directory documented | — | none documented | [docs](https://docs.openhands.dev/openhands/usage/customization/hooks) |
| openinterpreter | no vendor page publishes the global plugin shape | — | unverified | [docs](https://docs.openinterpreter.com/) |
| omp | `~/.omp/agent/extensions/`; `config.yml` → `extensions`, `disabledExtensions`; `~/.omp/plugins/` | both directories | partial: the config keys are not read | [docs](https://omp.sh/docs/extension-authoring) |
| paseo | `~/.paseo/config.json` → `plugins` map, root `pluginsEnabled` switch | same | match | [docs](https://paseo.sh/docs/plugins/reference) |
| pi | `~/.pi/agent/extensions/` (`*.ts`, `*.js`); `settings.json` → `extensions`, `packages` | the directory | partial: the settings keys are not read | [docs](https://docs.pi.dev/latest/extensions) |
| qoder | `~/.qoder/plugins/` (inferred); `enabledPlugins` in `settings.json` | `enabledPlugins` | partial: the install directory is unverified | [docs](https://docs.qoder.com/cli/settings-reference.md) |
| qwen | `~/.qwen/extensions/<name>/qwen-extension.json` | same | match | [docs](https://qwenlm.github.io/qwen-code-docs/en/users/extension/introduction/) |
| raycast | `~/.config/raycast/extensions/` (installed AI Extensions, a `package.json` per bundle) | — | missing: an extension is not a plugin the agent config declares, store ids are uuids, and the enabled state is in the encrypted DB | [docs](https://manual.raycast.com/ai/ai-extensions) |
| smallcode | `~/.smallcode/plugins/<name>/`, `~/.config/smallcode/plugins/<name>/` | both | match | [repo](https://github.com/Doorman11991/smallcode) |
| tabnine | `~/.tabnine/extensions/<name>/` | same | match | [docs](https://docs.tabnine.com/main/getting-started/tabnine-cli/features/extensions.md) |
| vibe | `~/.vibe/plugins/<name>/`; `enabled_plugins` / `disabled_plugins` | directory and both lists | match | [docs](https://docs.mistral.ai/vibe/code/cli/plugins) |
| vscode | VS Code-managed `~/.vscode/agent-plugins/installed.json` (`installed[]` entries), plus CLI-discovered plugins through the Copilot harness | `~/.vscode/agent-plugins/installed.json`; CLI-discovered plugins via the `copilot` source, not a second source | partial: VS Code enablement (`agentPlugins.enablement` in application storage and `chat.plugins.enabledPlugins`), local plugin folders (`chat.pluginLocations`), workspace overrides and Local harness plugin behavior are not read | [docs](https://code.visualstudio.com/docs/agent-customization/agent-plugins) |
| zcode | `~/.zcode/cli/plugins/` (marketplace/cache/data); runtime config `plugins` block (`enabled`, `dirs`) | `data/` directories | partial: the runtime config block is not read | [docs](https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/10-plugins.md) |
| zero | `~/.config/zero/plugins/<id>/plugin.json` | same; `enabled` read from the manifest (default true), lockfiles ignored | unverified: observed from installed 0.15.1 (2026-12-30) | [site](https://zero.twigpine.com) |
| zot | `$ZOT_HOME/extensions/<name>/extension.json` | — | missing | [docs](https://github.com/patriceckhart/zot/blob/main/docs/extensions.md) |

No documented user-level plugin surface (a missing row is correct): aider,
augment, chatgpt, cherry, codebuff, continue, devin, freebuff, freebuff-cli,
hanzo, iflow, jcode, kimi, kiro, nod, ollama, openhands, openworker,
poolside, roocode, rovodev, t3code, trae, unsloth, warp, windsurf, zed,
zencoder.

## Hooks

| Agent | Documented user-level hooks | Scan reads | Status | Source |
|---|---|---|---|---|
| aider | none (only `--lint-cmd`, `--test-cmd`) | — | none documented | [docs](https://aider.chat/docs/config/options.html) |
| aider-desk | `~/.aider-desk/hooks/` (JS modules) | — | missing; executable code | [docs](https://aiderdesk.dev/docs/extensions) |
| amp | none: registered in plugin code (`amp.on`) | — | none documented | [docs](https://ampcode.com/docs/customize/plugins) |
| antigravity-cli | agy: `~/.gemini/config/hooks.json` | `~/.gemini/config/hooks.json` | match for agy; Gemini CLI's settings hooks are read under `gemini` | [docs](https://antigravity.google/docs/hooks/) |
| augure-cli | none of its own; Codex fork | — | none documented | [docs](https://augureai.ca/docs/cli) |
| augment | `~/.augment/settings.json` → `hooks` | same | match | [docs](https://docs.augmentcode.com/cli/hooks) |
| claude | `~/.claude/settings.json` → `hooks` | same | match | [docs](https://code.claude.com/docs/en/hooks-guide) |
| cline | `~/.cline/hooks/`, `~/Documents/Cline/Hooks/` — executables named by event | — | missing; executable code | [repo](https://github.com/cline/cline/.clinerules/hooks/README.md) |
| codebuddy | `~/.codebuddy/settings.json` → `hooks` | same | match | [docs](https://www.codebuddy.ai/docs/cli/hooks) |
| codex | `~/.codex/hooks.json`, `~/.codex/config.toml` → `[hooks.*]` | both | match | [docs](https://learn.chatgpt.com/docs/hooks) |
| cody | none | — | none documented | [docs](https://sourcegraph.com/docs/cody) |
| commandcode | `~/.commandcode/settings.json` → `hooks` | same | match | [docs](https://commandcode.ai/docs/hooks) |
| continue | `~/.continue/settings.json` → `hooks` (implemented, undocumented) | — | missing; treat as unverifiable | [PR](https://github.com/continuedev/continue/pull/11029) |
| copilot | `~/.copilot/hooks/*.json`; `settings.json` → `hooks` (Copilot CLI personal files); the GitHub Copilot app's hooks are repository or plugin-supplied only | both CLI sources | match for Copilot CLI; partial for the app: its documented hooks are repository-level or plugin-supplied, both out of scope | [docs](https://docs.github.com/en/copilot/reference/hooks-reference), [app](https://docs.github.com/en/copilot/how-tos/github-copilot-app/customize-github-copilot-app) |
| crush | `~/.config/crush/crushrc` (shell), legacy `crush.json` → `hooks` | — | missing; `crushrc` is code, not data | [docs](https://crush.charm.land/integrations/hooks/index) |
| cursor | `~/.cursor/hooks.json` | same | match | [docs](https://cursor.com/docs/hooks.md) |
| devin | `~/.config/devin/config.json` → `hooks`; project `.devin/hooks.v1.json` | the global file | match for the global scope | [docs](https://docs.devin.ai/cli/extensibility/hooks/overview.md) |
| factory | `~/.factory/hooks.json` (flat) **and** `~/.factory/settings.json` → `hooks` | both | match | [docs](https://docs.factory.ai/harness/hooks) |
| freebuff | `~/.agents/hooks.json` (Desktop only) | — | missing; outside declared root | [repo](https://github.com/CodebuffAI/freebuff) |
| freemilk | none | — | none documented | [site](https://www.freemilk.ai) |
| gptme | `[[hooks.scripts]]` in `~/.config/gptme/config.toml` | — | missing; a different shape from `[[hooks]]` | [docs](https://gptme.org/docs/) |
| grok | `~/.grok/hooks/*.json` | same | match | [docs](https://docs.grok.com/build/features/hooks) |
| hanzo | `~/.code/config.toml` → `[[projects."<path>".hooks]]`; docs also say `~/.hanzo/dev/config.toml` | — | missing; conflict / outside root | [docs](https://github.com/hanzoai/dev/blob/master/docs/config.md) |
| hermes | `~/.hermes/hooks/<name>/HOOK.yaml` + `handler.py`; `hooks:` in `config.yaml` | both; gateway hooks are `handler` rows | match | [docs](https://hermesagent.com/docs/user-guide/features/hooks) |
| iflow | `~/.iflow/settings.json` → `hooks` | same | match | [docs](https://platform.iflow.cn/en/cli/configuration/settings) |
| jan | `~/.jan/config.toml` → `[[hooks]]` | same | match | [docs](https://docs.jan.ai/agent/hooks) |
| jcode | `~/.jcode/config.toml` → `[hooks]` (event → command string) | same | match | [docs](https://jcode.sh/docs) |
| junie | `~/.junie/config.json` → `hooks` | same | match | [docs](https://junie.jetbrains.com/docs/junie-cli-hooks.html) |
| kilo | none: plugin code returns a `Hooks` object | — | none documented | [docs](https://kilo.ai/docs/automate/extending/plugins) |
| kimi | `~/.kimi/config.toml`, `~/.kimi-code/config.toml` → `[[hooks]]` | both | match | [docs](https://moonshotai.github.io/kimi-cli/en/customization/hooks) |
| kiro | `~/.kiro/hooks/*.json` (one file, many hooks; `enabled`) | — | missing | [docs](https://kiro.dev/docs/hooks) |
| mimocode | `~/.config/mimocode/hooks/*.ts` (file hooks, undocumented) | — | missing; executable code | [discussion](https://github.com/XiaomiMiMo/MiMo-Code/discussions/1949) |
| minimax | plugin-carried hooks only; no global hook file documented | — | none documented | [docs](https://github.com/MiniMax-AI/minimax-code/blob/main/docs/hooks.md) |
| muse | `~/.config/muse/settings.json` → `hooks` | — | missing (no declared root) | [docs](https://meta-models.github.io/muse-code-sdk/next/guides/plugins/concepts/hooks/) |
| nanocoder | `agents.config.json` → `nanocoder.hooks` (global under Preferences/XDG) | — | missing; outside declared root | [docs](https://docs.nanocollective.org/nanocoder/docs/v1.32.0/features/hooks/) |
| openclaw | `~/.openclaw` internal `HOOK.md` dirs; `hooks.internal.entries` | — | missing | [docs](https://docs.openclaw.ai/) |
| opencode | none: hooks are plugin methods (`tool.execute.before`, …) | — | none documented | [docs](https://opencode.ai/docs/plugins/) |
| openhands | `.openhands/hooks.json` only in the working folder | — | out of scope | [docs](https://docs.openhands.dev/openhands/usage/customization/hooks) |
| openinterpreter | no vendor page publishes the shape | — | unverified | [docs](https://docs.openinterpreter.com/) |
| omp | `~/.omp/agent/hooks/pre/*.ts`, `post/*` | — | missing; executable code | [repo](https://github.com/can1357/oh-my-pi/blob/main/docs/hooks.md) |
| paseo | none: plugin hooks are code (`server.addHook`); `daemon.enableTerminalAgentHooks` installs hooks into hosted agents' files | — | none documented | [docs](https://paseo.sh/docs/plugins/hooks) |
| pi | none: extensions call `pi.on(...)` | — | none documented | [docs](https://docs.pi.dev/latest/extensions) |
| poolside | `~/.config/poolside/settings.yaml` → `hooks:` | same | match | [docs](https://docs.poolside.ai/hooks) |
| qoder | `~/.qoder/settings.json` → `hooks` | same | match | [docs](https://docs.qoder.com/cli/hooks) |
| qwen | `~/.qwen/settings.json` → `hooks` | same | match | [docs](https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/) |
| raycast | none documented | — | none documented | [docs](https://manual.raycast.com/ai) |
| roocode | none documented (open feature PRs) | — | none documented | [docs](https://roocodeinc.github.io/Roo-Code/features/mcp/using-mcp-in-roo) |
| rovodev | `~/.rovodev/config.yml` → `eventHooks.events` | — | missing | [docs](https://support.atlassian.com/rovo/docs/manage-rovo-dev-cli-settings/) |
| smallcode | plugin manifest `hooks`; `[hooks]` in `smallcode.toml` | — | missing | [repo](https://github.com/Doorman11991/smallcode) |
| tabnine | `~/.tabnine/agent/settings.json` → `hooks`, `hooksConfig` | `hooks` | match | [docs](https://docs.tabnine.com/main/getting-started/tabnine-cli/features/hooks/configuration) |
| vibe | `~/.vibe/hooks.toml` → `[[hooks]]` | same | match | [docs](https://docs.mistral.ai/vibe/code/cli/hooks) |
| vscode | Copilot harness personal hooks in `~/.copilot/hooks/*.json` and `~/.copilot/settings.json` → `hooks` | via the `copilot` sources; owned by `copilot`, not attributed to `vscode`; Local harness hooks are deprecated and not read | match for the Copilot harness; Local harness hooks are deprecated and not read | [docs](https://code.visualstudio.com/docs/agent-customization/hooks) |
| windsurf | Devin Desktop's legacy `~/.codeium/windsurf/hooks.json`; the vendor docs now redirect to Devin Local | — | missing; legacy path, no current vendor page | [docs](https://docs.windsurf.com/windsurf/cascade/hooks) |
| zcode | plugin-carried hooks only; no global hook file documented | — | none documented | [docs](https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/10-plugins.md) |
| zero | `~/.config/zero/hooks.json` → top-level `enabled` and `hooks[]` with `event`/`enabled` | same | unverified: observed from installed 0.15.1 (2026-12-30) | [site](https://zero.twigpine.com) |
| zot | none: extension JSON-RPC `subscribe` events | — | none documented | [docs](https://github.com/patriceckhart/zot/blob/main/docs/extensions.md) |

No documented user-level hook surface (a missing row is correct): aider,
amp, augure-desktop, chatgpt, cherry, codebuff, deepseek-harness, forge,
intent,
freebuff-cli, goose, kilo, nod, ollama, opencode, openworker, pi, roocode,
t3code, trae, unsloth, warp, zcode, zed, zencoder, zot.

## Where discovery diverges

**A file that belongs to another product.** `~/.gemini` is shared by
Antigravity's App/CLI/IDE/VS Code extension surfaces and the legacy Gemini CLI.
The `antigravity-cli` row (named Antigravity) owns
`~/.gemini/config/hooks.json`, read as a top-level hook-set map
(`{ "<name>": { "<Event>": [ … ] } }`), and `~/.gemini/config/plugins/`;
`~/.gemini/antigravity-ide/plugins/` is read for the `antigravity` IDE row.
`~/.gemini/settings.json` is Gemini CLI's file and belongs to the new
binary-only `gemini` row: its `hooks` key is read as nested hooks, its
`mcpServers` as MCP, and its `plugins` come from `~/.gemini/extensions/`. The
IDE documents the same global `~/.gemini/config/hooks.json` (plus a workspace
`.agents/hooks.json`); the CLI row owns the shared source, so the IDE's shared
hooks stay attributed to Antigravity rather than being double-owned.

**Configuration that is a program, not data.** Amp, Kilo, OpenCode, Pi and
Zot register hooks in code. Inventorying the plugin file is possible;
inventing hook rows by reading the source is not, and this build correctly
reports none. Cline's hooks are executable files named by event, MiMoCode's
are TypeScript modules, AiderDesk's are JS modules, OMP's live under
`hooks/pre` and `hooks/post`, and Crush's main config is a shell script. These
can be listed by path only, which no reader does yet.

**A plugin directory is not a flat list.** The directory reader now accepts
reserved child names and an optional manifest. Hermes uses both: `plugin.yaml`
separates general plugins from `platforms/`, `image_gen/`, `delegation/`,
`memory/`, `context_engine/` and `model-providers/`; Grok ignores
`marketplaces/` and `known_marketplaces.json`; Qwen requires
`qwen-extension.json`. The nested reader now reads Copilot's two-level store:
it treats the bucket as marketplace, treats `_direct` as no marketplace, and
requires a plugin manifest. Grok's marketplace installs still sit one level
below the directory the reader walks and remain absent.

**The GitHub Copilot app has no separate user-level plugin or hook file.** Its
Customize plugins live in the shared nested store, read under `copilot`, and
its repository and plugin-supplied hooks are project-level or inside the
plugin tree, both out of scope. Personal Copilot CLI hooks remain the declared
shared sources.

**VS Code shares the Copilot store.** The Copilot harness files under
`~/.copilot` stay owned by `copilot`; `vscode` is not a shared reader. The
`vscode` row owns only its own MCP/provider files and
`~/.vscode/agent-plugins/installed.json`. Profile selection, Local harness
files, workspace/repository settings and SecretStorage are out of scope. The
Local harness is deprecated and removed by February 2027.

**Enablement is not uniform.** Hermes (allow-list, deny-list wins), Vibe and
gptme (allow/deny lists) are read as state, not as names. Claude, Codex,
CodeBuddy, Qoder and Factory read a per-entry flag. VS Code `installed.json`
has no enabled field, and Copilot CLI installed-plugin enablement is in
settings/config files this build does not read; both keep `enabled: None`. A
plain directory source still leaves `enabled` unknown: Cursor, Cline, Tabnine,
Jan, Devin and the marketplace caches have their own enable/disable storage
that this build does not read, and Vibe's manifest-level `defaultEnabled` is
not visible from the directory alone.

**Paths outside a declared root.** Muse declares no roots, so
`~/.local/share/muse/plugins` and `~/.config/muse/settings.json` cannot be
sourced until roots are added. Nanocoder's global config lives under
`~/Library/Preferences/nanocoder` / `~/.config/nanocoder`, not under its
declared `~/.nanocoder`. Freebuff's Desktop hooks live in `~/.agents`, Hanzo's
documented `~/.code/config.toml` contradicts `~/.hanzo`, and Command Code
documents a second plugin root in `~/.agents/plugins/`. Each needs a registry
decision before a source can exist.

**Sources with no vendor page.** Augure Desktop's two plugin directories,
Qoder's install directory and Factory's install tree are not backed by
documentation. They are described as unverified rather than counted as
configured protection.

## Reader shapes

Added for this pass, in `crates/atb-core/src/extensions.rs`:

| Shape | Agents | Reader |
|---|---|---|
| YAML event map | Hermes `hooks:`, Poolside `hooks:` | `Syntax::Yaml` + `YamlNested` |
| YAML plugin map | Goose `extensions:` | `YamlMap`, per-entry `enabled` |
| YAML allow-list | Hermes `plugins.enabled` / `plugins.disabled` | `YamlAllowList`, deny-list wins |
| TOML allow-list | Vibe `enabled_plugins` / `disabled_plugins`, gptme `plugins.enabled` | `TomlAllowList` |
| TOML array of hook tables | Kimi, Kimi Code, Vibe, Jan | `TomlArray`, event in `event`/`type` |
| TOML flat hook map | Jcode | `TomlFlat`, one command string or an array per event |
| Directory of hook files | Grok, Copilot | `JsonDirectory`, one provenance line per file |
| Directory of manifests | Hermes gateway hooks | `YamlEventDirectory`, `HOOK.yaml` `events:` |
| Antigravity hook sets | Antigravity | `JsonHookSet`, one level of named sets |
| TOML array of plugin specifiers | (available for future sources) | `TomlArray` via `array_plugin_name` |
| Directory filters | Hermes, Grok, Qwen | `ignore`, `manifest`, `default_enabled` |
| Nested plugin directories | Copilot | `NestedDirectory`; bucket then plugin directory, manifest check; `_direct` has no marketplace |
| Installed-plugin manifest | VS Code | `VsCodeInstalled`; `installed[]` entries, name from `name` / `relativePath` / `pluginUri` |

Hook rows are presence, not payload: each row names the event, the declared
`enabled` state when the source has one, and the file it is in. The command,
matcher and timeout are deliberately not extracted, so no hook command is
stored, displayed or redacted. Duplicate declarations of the same event with
the same state in one file are one row.

Still absent:

| Shape | Agents | What it needs |
|---|---|---|
| JSON5 | OpenClaw `openclaw.json` | JSON5 (comments, trailing commas); JSONC is not enough |
| Executable / code hooks | Cline, MiMoCode, AiderDesk, OMP, Pi | inventory by path; never parse or execute |
| Nested marketplace layout | Grok marketplace installs | one more directory level, with the marketplace as a display dimension |
| Plugin-tree manifests | Factory `.factory-plugin/`, Cursor marketplace | a manifest check per installed tree |
| `projects.<path>` keyed hooks | Hanzo | a keyed-project reader, and a root decision |

## Remaining registry decisions

1. Muse roots (`~/.local/share/muse`, `~/.config/muse`) so its plugin directory
   and settings file can be read.
2. Nanocoder's real global root (`~/.config/nanocoder` / Preferences), and
   whether to add it beside `~/.nanocoder`.
3. Freebuff's `~/.agents` hooks root.
4. Hanzo's documented root (`~/.code` vs `~/.hanzo`).
5. Forge's plugin directory.
6. (Resolved) Antigravity IDE vs CLI ownership of `~/.gemini`: the CLI row owns
   the shared root and sources; the IDE row owns its per-surface data root
   and plugin directory, and the legacy Gemini CLI row owns `settings.json`
   and `~/.gemini/extensions/` without declaring a root.

## Local corroboration

Observed on the audit machine, paths only:

- Hermes: `~/.hermes/plugins/` with 8 plugin directories,
  `~/.hermes/config.yaml` with 6 names in `plugins.enabled` and `qqbot` in
  `plugins.disabled`, and a `hooks:` block for `on_session_start`,
  `pre_llm_call`, `post_llm_call`, …; `~/.hermes/hooks/` exists and is empty.
- Pi: `~/.pi/agent/extensions/` with 4 `.ts` files.
- Oh-My-Pi: `~/.omp/agent/extensions/` with 1 `.ts` file.
- Grok: `~/.grok/hooks/` with 2 `.json` files, each `{ "hooks": … }`; no
  `~/.grok/plugins/`.
- Antigravity: `~/.gemini/config/hooks.json` with a `cmux` hook set;
  `~/.gemini/settings.json` has a `hooks` object (Gemini CLI's legacy file,
  read under `gemini`; hook commands are never copied).
- `~/.gemini/antigravity-ide/plugins/Google.securecoder.securecoder/` has a
  `plugin.json` and `skills/`; `~/.gemini/config/plugins/` has three plugin
  directories.
- Cursor: `~/.cursor/plugins/local/` exists and is empty.
- MiniMax: `~/.minimax/plugins/` exists and is empty; `config.yaml` has no
  `hooks` key, and the only hook cache is `v2/plugin-hook-cache`.
- ZCode: `~/.zcode/cli/plugins/data/` with 10 installed plugins.
- Vibe: `~/.vibe/hooks.toml`; Jcode: `~/.jcode/config.toml`; Poolside:
  `~/.config/poolside/settings.yaml` with no `hooks:` block.

No plugin or hook file was modified to produce this audit.

## Evidence

Vendor pages, by group:

- Anthropic: [plugins reference](https://code.claude.com/docs/en/plugins-reference),
  [hooks guide](https://code.claude.com/docs/en/hooks-guide)
- OpenAI: [Codex config](https://developers.openai.com/codex/config-reference),
  [hooks](https://learn.chatgpt.com/docs/hooks)
- Google: [Antigravity hooks](https://antigravity.google/docs/hooks/),
  [Gemini extensions](https://raw.githubusercontent.com/google-gemini/gemini-cli/main/docs/extensions/reference.md)
- Cursor: [plugins](https://cursor.com/docs/plugins.md),
  [hooks](https://cursor.com/docs/hooks.md)
- GitHub: [plugin reference](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-plugin-reference),
  [hooks reference](https://docs.github.com/en/copilot/reference/hooks-reference),
  [customize the app](https://docs.github.com/en/copilot/how-tos/github-copilot-app/customize-github-copilot-app)
- VS Code: [agent plugins](https://code.visualstudio.com/docs/agent-customization/agent-plugins),
  [hooks](https://code.visualstudio.com/docs/agent-customization/hooks),
  [move to Copilot](https://code.visualstudio.com/docs/agents/run/move-to-copilot),
  [migrate customizations](https://code.visualstudio.com/docs/agent-customization/migrate-customizations)
- Qwen: [extensions](https://qwenlm.github.io/qwen-code-docs/en/users/extension/introduction/),
  [hooks](https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/)
- Mistral: [Vibe plugins](https://docs.mistral.ai/vibe/code/cli/plugins),
  [Vibe hooks](https://docs.mistral.ai/vibe/code/cli/hooks)
- xAI: [Grok plugins](https://docs.grok.com/build/features/skills-plugins-marketplaces),
  [Grok hooks](https://docs.grok.com/build/features/hooks),
  [Agents Window hooks](https://docs.grok.com/build/agents-window/hooks)
- Hermes: [plugins](https://hermesagent.com/docs/user-guide/features/plugins),
  [hooks](https://hermesagent.com/docs/user-guide/features/hooks)
- Pi: [extensions](https://docs.pi.dev/latest/extensions);
  Oh-My-Pi: [hooks](https://github.com/can1357/oh-my-pi/blob/main/docs/hooks.md)
- JetBrains: [Junie hooks](https://junie.jetbrains.com/docs/junie-cli-hooks.html),
  [Junie extensions](https://junie.jetbrains.com/docs/junie-cli-extensions.html)
- Moonshot: [Kimi hooks](https://moonshotai.github.io/kimi-cli/en/customization/hooks)
- AWS: [Kiro hooks](https://kiro.dev/docs/hooks)
- Atlassian: [Rovo Dev settings](https://support.atlassian.com/rovo/docs/manage-rovo-dev-cli-settings/)
- Poolside: [hooks](https://docs.poolside.ai/hooks)
- MiniMax: [configuration](https://code.minimax.io/docs/cli/configuration),
  [hooks](https://github.com/MiniMax-AI/minimax-code/blob/main/docs/hooks.md)
- Tabnine: [hooks configuration](https://docs.tabnine.com/main/getting-started/tabnine-cli/features/hooks/configuration)
- Augment: [hooks](https://docs.augmentcode.com/cli/hooks)
- Devin: [hooks](https://docs.devin.ai/cli/extensibility/hooks/overview.md),
  [plugins](https://docs.devin.ai/cli/extensibility/plugins/overview.md)
- Cline: [plugins](https://docs.cline.bot/sdk/plugins),
  [hooks](https://github.com/cline/cline/.clinerules/hooks/README.md)
- Jan: [hooks](https://docs.jan.ai/agent/hooks),
  [plugins](https://docs.jan.ai/agent/plugins)
- Crush: [plugins](https://crush.charm.land/plugins/index),
  [hooks](https://crush.charm.land/integrations/hooks/index)
- Kilo: [plugins](https://kilo.ai/docs/automate/extending/plugins);
  Goose: [config files](https://github.com/block/goose/blob/main/documentation/docs/guides/config-files.md)
- Factory: [plugins](https://docs.factory.ai/harness/plugins),
  [hooks](https://docs.factory.ai/harness/hooks)
- ZCode: [plugins](https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/10-plugins.md)
- Zot: [extensions](https://github.com/patriceckhart/zot/blob/main/docs/extensions.md)
- MiMoCode: [config files](https://mimo.xiaomi.com/mimocode/config-files)
- DeepSeek Harness: [config](https://deepseek-harness.github.io/deepseek-harness/en/develop/basic/config.md)
- SmallCode: [repository](https://github.com/Doorman11991/smallcode)
- gptme: [plugin system](https://gptme.org/docs/plugins.html)
- OpenClaw: [docs](https://docs.openclaw.ai/);
  Open Interpreter: [docs](https://docs.openinterpreter.com/)
