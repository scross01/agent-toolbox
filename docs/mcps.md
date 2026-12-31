# MCP servers: what the scan reads

Agent Toolbox lists the Model Context Protocol servers each agent declares in
its global (`$HOME`) configuration. The engine is
`crates/atb-core/src/mcp.rs`; the readers are in `crates/atb-core/src/mcp/readers.rs`,
and the file list is `crates/atb-core/src/registry/mcp_sources.rs` with the
shared-hub readers in `SHARED_READERS` (`crates/atb-core/src/registry.rs`).
This document records, agent by agent, what each vendor documents for its
user-level MCP configuration and whether this build reads it.

Scope is the user's home directory. Project files (`.mcp.json`,
`.vscode/mcp.json`, `.cursor/mcp.json`, …) are out of scope, as they are for
skills and plugins. A source must sit under a root the owning agent declares
in `crates/atb-core/src/registry/agents.rs`; a vendor path outside those roots
is not addable without first correcting the registry.

## How a server is read

Each source is a file or an application database, a key that holds the server
map, and one or more owning agents. A server is normalised into a row and then
attributed to every agent that loads the source: its owners first, then the
tools recorded as shared readers. A shared row is another agent's declaration
and is not writable from here.

| Format | Shape |
|---|---|
| JSON, JSONC | a server map under a key; a dotted key follows nesting (`mcp.servers`); an empty key means the file is the map |
| TOML | `[mcp_servers.<name>]` tables, `[[mcp_servers]]` array-of-tables (Vibe), or a dotted path (`mcp.servers`) |
| YAML | a server map (Hermes, Goose, Poolside) or a self-naming sequence (Continue) |
| HOCON | a JSON superset parsed by Typesafe Config (`~/.sourcegraph/cody_settings.json`); read-only |
| FreeMilk integrations list | a JSON array of integrations; `kind` is an object of one member (`mcp`, `http` or `device`), only `mcp` entries are servers, addressed by `kind.mcp.server.url`, with `isOn` as the Enabled switch; read-only |
| Zero defaults plus JSON map | two compiled-in defaults (`exa` enabled, `aimlapi` disabled) merged field-by-field with the `mcp.servers` map in `~/.config/zero/config.json`; the file may be absent; read-only |
| Bionic `servers` array | `~/.lmstudio/apps/bionic/.internal/ng-mcp.json` holds a `servers` array of `{id, name, enabled, connection}` entries; `connection` is streamableHttp (`url`, `headers`, `auth`) or stdio (`command`, `args`, `env`), where `auth` is `none`, `bearerToken` (`token`) or `oauth` (`client.clientSecret`), with `enabled` as the switch; read-only |

The readers accept the field spellings vendors use: `command`/`args`/`env`,
`environment`, `envs`, `url`, `httpUrl`, `serverUrl`, `uri`. A command array is
split into the executable and its leading arguments. A server is *enabled*
unless the file says otherwise (`enabled: false`, `disabled: true`). Transport
is inferred from `command` or the URL.

Rows carry provenance: the file, the line where the entry starts, and the
entry's own snippet. Snippets and findings are redacted: an inline credential
becomes `[redacted]`, while an environment-variable *name* or an auth-store
entry type is configuration and stays. A plaintext credential still raises a
secret finding.

Two rules keep "unknown" distinct from "zero":

- A source that cannot be read, or a key present in a shape the reader does not
  accept, makes the owning agent's count unknown and is shown as `—`. A
  missing file is simply absent.
- A database whose *schema* has moved (no such table or column) is the vendor's
  problem: the count is unknown and no finding is raised. A database that
  cannot be opened at all is the user's: it raises a finding.

Same-named servers across agents are compared once, in the core. Auth fields
(header and environment-variable *values*) are excluded from that comparison,
so two agents holding one server's key under different names are not reported
as diverged.

## Keeping credentials out

A plaintext credential is the one finding a user must act on first. The general rule,
from the MCP specification's local-server security guide, the OWASP MCP
security cheat sheet and the OWASP MCP Top 10:

1. Never hardcode a credential in a client config, a tool definition or a
   skill.
2. Pass secrets per server, not globally; each server gets its own
   least-privileged token.
3. Prefer OAuth (the client stores and refreshes the token in secure storage)
   when the server supports it.
4. Otherwise reference an environment variable or a secret manager using the
   client's syntax.
5. Put OAuth access/refresh tokens in the OS keychain/credential store, never
   in a config file.
6. Rotate and revoke a credential that has been written in plaintext; moving
   it is not enough once it has been on disk.
7. Never print a secret in a log, a finding, an export or a tool output.

The per-agent table below is research, not a promise: confidence is HIGH when
the vendor documents the behaviour on the page linked from this document, MED
when a secondary page or source file shows it, LOW when the shape is documented
but the exact expansion is not. The code table is `SECRET_ADVICE` in
`crates/atb-core/src/secrets.rs`, keyed by registry id; a finding quotes a
syntax only for a HIGH row.

| Agent | Where a plaintext credential lands | Documented way to keep it out | Confidence |
|---|---|---|---|
| Claude Code | `~/.claude.json` user/local server `env`/`headers` | `${VAR}` / `${VAR:-default}` in command, args, env, url, headers; OAuth for remote; OS keychain for OAuth | HIGH |
| Claude Desktop | `claude_desktop_config.json` server `env` | literal values in `env` (no `${VAR}` expansion is documented); a Desktop Extension field marked `sensitive` is stored in the OS keychain | HIGH |
| Codex | `~/.codex/config.toml` env/header values | `bearer_token_env_var`, `env_http_headers`, `http_headers` | HIGH |
| Sourcegraph Cody | `~/.sourcegraph/cody_settings.json` (HOCON) and VS Code `settings.json` `cody.mcpServers` | `${VAR}` / `${?VAR}` in HOCON env/headers | HIGH |
| T3 Code | `~/.t3/userdata/settings.json` `mcpServers` env/headers | `${NAME}`, `${NAME:-default}` or `${env:NAME}`; a value marked Secret moves to T3 Code's secret store | HIGH |
| FreeMilk | `~/Library/Application Support/FreeMilk/PCIntegrations/integrations.json` (`kind.mcp.server.auth` holds header **names** only, never values) | none in the file: the Integrations tab keeps the sign-in token or API key as a macOS Keychain item, beside the entry, and sends the named headers from there | HIGH |
| Cursor | `~/.cursor/mcp.json` env/headers | `${env:NAME}`, `${userHome}`, `${workspaceFolder}`, `envFile`; OAuth | HIGH |
| GitHub Copilot (CLI and app) | `~/.copilot/mcp-config.json` | `${NAME}`, `${NAME:-default}`; OAuth | HIGH |
| VS Code (Copilot) | the editor-managed `Code/User/mcp.json` this build reads from the deprecated Local harness (profile `mcp.json` files are not read); the Copilot harness uses `~/.copilot/mcp-config.json`, read under the `copilot` row | `inputs` (`${input:id}`, stored in SecretStorage); portable Copilot config uses `${NAME}` or `${secret:id}` | HIGH |
| Qwen Code | `~/.qwen/settings.json` | `$VAR` / `${VAR}` in env values | HIGH |
| Amp | `~/.config/amp/settings.json` `amp.mcpServers` | `${VAR_NAME}` in settings values | HIGH |
| Goose | `~/.config/goose/config.yaml` `envs` | `secrets.yaml` file-based secret storage; env references | MED |
| Augment | `~/.augment/settings.json` | `${VAR}`, `${VAR:-default}`, `${workspaceFolder}` | HIGH |
| Mistral Vibe | `~/.vibe/config.toml` | `api_key_env` under `[mcp_servers.auth]`; OAuth tokens in the OS keyring | HIGH |
| Crush | `~/.config/crush/crush.json` | shell-style `$VAR` / `${VAR}` expansion in MCP fields | HIGH |
| Kimi Code | `~/.kimi-code/mcp.json`, `~/.kimi/mcp.json` | `env`/`headers` values; OAuth via `/mcp-config login` | LOW (no reference syntax documented) |
| OpenCode / Kilo / MiMoCode | main JSON config `mcp` (V1) / `mcp.servers` (V2) | `{env:NAME}` substitution; `auth.json` is the separate credential store | HIGH |
| Hermes Agent | `~/.hermes/config.yaml` | `${VAR}` from env/`.env`; `hermes mcp add` writes the bearer value to `~/.hermes/.env` and a reference in config | HIGH |
| Poolside | `~/.config/poolside/settings.yaml` `mcp_servers` env/headers | env/header values; no reference syntax documented | LOW |
| Pi | `~/.pi/agent/mcp.json` | `${VAR}` in env/header values; OAuth | HIGH |
| Oh-My-Pi | `~/.omp/agent/mcp.json` | env/header references inferred from the schema; OAuth | LOW |
| Jan | `<Jan data>/mcp_config.json` | OAuth tokens in `mcp_oauth.json`, 0600, beside it | HIGH |
| gptme | `~/.config/gptme/config.toml` | `credentials.toml` for stored MCP secrets; env references | HIGH |
| Open Interpreter | `~/.openinterpreter/config.toml` | `env:VAR` references in env values | HIGH |
| Command Code | `~/.commandcode/mcp.json` | `${API_KEY}` / `${API_KEY:-default}` resolved at runtime | HIGH |
| Warp | `~/.warp/.mcp.json` | `${VAR_NAME}` substitution | HIGH |
| MiniMax Code | `~/.minimax/mcp.json` | `${VAR}` in header/env values | MED |
| Tabnine CLI | `~/.tabnine/agent/settings.json` | `$VAR` / `${VAR}` interpolation in env and headers | HIGH |
| Rovo Dev | `~/.rovodev/mcp.json` | headers/env; OAuth | LOW (env expansion not documented) |
| Nanocoder | platform config `.mcp.json` | `$VAR` / `${VAR:-default}` in env | HIGH |
| Muse | `~/.config/muse/settings.json` `env` | `${VAR}` in env values (headers are literal) | HIGH |
| OpenClaw | `~/.openclaw/openclaw.json` | "supported secret mechanisms" (exact syntax unverified) | LOW |
| ZCode | `~/.zcode/cli/config.json` | headers/env (expansion unverified) | LOW |
| Zero | `~/.config/zero/config.json` `mcp.servers` `env`/`headers` (and provider `authHeaderValue`) | values are literal; OAuth for remote servers or the OS credential store for provider keys; no env-reference expansion documented | LOW |
| LM Studio / Bionic | root `~/.lmstudio/mcp.json` and Bionic's `ng-mcp.json` `env`/`headers` and `connection.auth` (`bearerToken.token`, OAuth `client.clientSecret`) are literal; OAuth token files live under `credentials/ng-mcp-oauth/` and are never read | OAuth or env references (not verified for Bionic) | LOW |
| Cline / Roo Code / AiderDesk / Qoder / Kiro / Trae / Zencoder / iFlow / Jcode / Smallcode / Augure / Forge | their JSON/TOML env maps | env maps; per-vendor expansion unverified | LOW |
| Cherry Studio / Nod / Unsloth | application database | the app's own store; not a file to edit | n/a |

A credential value that is a reference (`${VAR}`, `$VAR`, `{env:VAR}`,
`env:VAR`, `%VAR%`, `<VAR>`, empty) or a documented placeholder is never
reported. `crates/atb-core/src/secrets.rs` holds that rule; every new vendor
syntax goes there, with a test, before this table mentions it.

HOCON substitutions are resolved from the process environment only (no
`include` or config-path interpolation); quoted strings stay literal, and
resolved literal secrets are redacted by the normal pipeline.

## MCP, agent by agent

Status: `match` reads what the vendor documents; `missing` reads none of it;
`partial` reads some of it; `unverified` is a declared source with no vendor
page behind it; `none documented` means the vendor documents no user-level MCP
configuration; `out of scope` means the vendor only documents a project file.

| Agent | Documented user-level MCP | Scan reads | Status | Source |
|---|---|---|---|---|
| aider | none | — | none documented | [docs](https://aider.chat/docs/config/options.html) |
| aider-desk | `~/.aider-desk/mcp-servers.json` → `mcpServers` (a bare map is also accepted) | same file; a wrapped map is unwrapped, a bare map is read at the root | match | [docs](https://aiderdesk.dev/docs/agent-mode/mcp-servers) |
| amp | `~/.config/amp/settings.json` → `amp.mcpServers` | same | match | [docs](https://ampcode.com/docs/customize/mcp) |
| antigravity | `~/.gemini/antigravity-ide/mcp_config.json`; IDE and VS Code extension also read the shared `~/.gemini/config/mcp_config.json` | the IDE file as owner and the shared profile as reader | match; the IDE file is empty on the audit host, so it reads as a parse finding with an unknown count | [docs](https://antigravity.google/docs/settings/) |
| antigravity-cli | `~/.gemini/config/mcp_config.json` → `mcpServers`; App `~/.gemini/antigravity/mcp_config.json` | both (a symlink to the shared profile is read once) | match; `~/.gemini/settings.json` belongs to `gemini` | [docs](https://antigravity.google/docs/cli/gcli-migration/) |
| gemini | `~/.gemini/settings.json` → `mcpServers` | same | match; legacy Gemini CLI row sharing `~/.gemini` with `antigravity-cli` | [docs](https://raw.githubusercontent.com/google-gemini/gemini-cli/main/docs/cli/settings.md) |
| augure-cli | `~/.augure/config.toml` → `[mcp_servers]` (Codex fork) | same | match | [docs](https://augureai.ca/docs/cli) |
| augure-desktop | `~/.augure-desktop/config.yaml` → `mcp_servers` (Hermes engine) | same | match on macOS; the engine shape is documented, the file is not on the audit machine | [docs](https://augureai.ca/docs) |
| augment | `~/.augment/settings.json` → `mcpServers` | same | match | [docs](https://docs.augmentcode.com/cli/integrations) |
| cherry | `cherrystudio.sqlite` → `mcp_server` table (native or Linux Flatpak) | same | match | [source](https://github.com/CherryHQ/cherry-studio/blob/main/src/main/data/db/schemas/mcpServer.ts) |
| chatgpt | shares `~/.codex/config.toml` | same, as a shared reader | match | [docs](https://learn.chatgpt.com/docs/customization/overview) |
| claude | Claude Code: `~/.claude.json` → top-level `mcpServers` (user) and `projects.<path>.mcpServers` (local); Claude Desktop: `claude_desktop_config.json` → `mcpServers` at `~/Library/Application Support/Claude/` (macOS), `%APPDATA%\Claude\` (Windows) and `~/.config/Claude/` (Linux beta) | Claude Code's top-level `mcpServers` and all three Claude Desktop files | partial: per-project local servers in `~/.claude.json` are not read | [docs](https://code.claude.com/docs/en/mcp), [Desktop](https://code.claude.com/docs/en/desktop-linux), [local servers](https://modelcontextprotocol.io/docs/2026-07-28/develop/connect-local-servers) |
| cline | CLI `~/.cline/data/settings/cline_mcp_settings.json`; IDE `…/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json` | both | match | [docs](https://docs.cline.bot/mcp/mcp-overview) |
| codebuddy | `~/.codebuddy/.mcp.json`, `~/.codebuddy/mcp.json` (deprecated), `~/.codebuddy.json` (legacy) | all three | match | [docs](https://www.codebuddy.ai/docs/cli/mcp) |
| codebuff | `~/.agents/mcp.json` | the file is read, but codebuff is not recorded as a reader | partial | [docs](https://staging-api.freebuff.com/docs/tips/mcp-servers) |
| codex | `~/.codex/config.toml` → `[mcp_servers]` | same | match | [docs](https://learn.chatgpt.com/docs/customization/overview) |
| cody | VS Code user `settings.json` → `cody.mcpServers`; JetBrains/CLI `~/.sourcegraph/cody_settings.json` → `cody.mcpServers` (HOCON) | both, with a HOCON reader | match | [docs](https://sourcegraph.com/docs/cody/capabilities/agentic-context-fetching) |
| commandcode | `~/.commandcode/mcp.json` (user), `settings.json` → inline `mcp.servers` (an array), `~/.commandcode/projects/<p>/mcp.json` (local) | user `mcp.json` only | partial: the inline form is an array the reader does not accept, and the per-project form is out of scope | [docs](https://commandcode.ai/docs/mcp) |
| continue | `~/.continue/config.yaml` → `mcpServers` sequence; legacy `config.json` | both | match | [docs](https://docs.continue.dev/reference) |
| copilot | `~/.copilot/mcp-config.json` → `mcpServers` (shared by Copilot CLI and the GitHub Copilot app) | same | match | [docs](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference), [app](https://docs.github.com/en/copilot/how-tos/github-copilot-app/customize-github-copilot-app) |
| crush | legacy `~/.config/crush/crush.json` → `mcp`; current `crushrc` is Bash | the legacy JSON | partial: `crushrc` is a program, never parsed | [docs](https://crush.charm.land/configuration/) |
| cursor | `~/.cursor/mcp.json` → `mcpServers` | same | match | [docs](https://cursor.com/docs) |
| deepseek-harness | none | — | none documented | [docs](https://deepseek-harness.github.io/deepseek-harness/) |
| devin | `~/.config/devin/mcp_config.json` (Windows `%APPDATA%\devin`), older `config.json` migrated | same | match | [docs](https://docs.devin.ai/cli/extensibility/mcp/configuration) |
| factory | `~/.factory/mcp.json` → `mcpServers` | same | match | [docs](https://docs.factory.com/harness/mcp) |
| forge | `~/.forge/.mcp.json` (recovery tooling) or `~/forge/.mcp.json` (vendor README) → `mcpServers` | `~/.forge/.mcp.json` | partial: the vendor README names a root the registry does not declare | [repo](https://github.com/tailcallhq/forgecode/) |
| freebuff | Desktop reads `~/.agents/mcp.json` → `mcpServers`; `~/.freebuff/mcp.json` holds approvals and connection state only | the shared file, as a shared reader; the sidecar is not read | match | [docs](https://docs.freebuff.page/mcp-servers) |
| freebuff-cli | `~/.agents/mcp.json` → `mcpServers` | same, as a shared reader | match | [docs](https://docs.freebuff.page/mcp-servers) |
| freemilk | Integrations tab: remote MCP servers over https, kept in `~/Library/Application Support/FreeMilk/PCIntegrations/integrations.json` as a JSON array | the `kind.mcp` entries | unverified: no vendor page exists; the file shape was read from an integration configured in the installed app 2.6.0 (2026-12-26) | [site](https://www.freemilk.ai) |
| gptme | `~/.config/gptme/config.toml` → `[[mcp.servers]]`; `config.local.toml` merges by name; `[mcp] enabled` defaults false | both; all gptme ports are marked disabled until the strongest user layer (`local` > `config` > `runtime`) declares `[mcp] enabled = true` | match | [docs](https://gptme.org/docs/mcp.html) |
| goose | `~/.config/goose/config.yaml` → `extensions` (Windows `%APPDATA%\Block\goose\config\config.yaml`) | both | match; non-MCP extension types are skipped | [docs](https://goose-docs.ai/docs/guides/config-files/) |
| grok | `~/.grok/config.toml` → `[mcp_servers]` | same | match | [docs](https://docs.grok.com/build/features/mcp-servers) |
| hanzo | `~/.hanzo/config.toml` or `~/.hanzo/dev/config.toml` → `[mcp_servers]`; `~/.code/config.toml` (CODE_HOME) | all three | match; the legacy Codex file is not attributed | [docs](https://docs.hanzo.ai/docs/dev/configuration/example-config/) |
| hermes | `~/.hermes/config.yaml` → `mcp_servers` | same | match | [docs](https://hermesagent.com/docs/user-guide/features/mcp) |
| iflow | `~/.iflow/settings.json` → `mcpServers` (also `~/.iflow/mcp/config.json`) | `settings.json` | match; the second path is not declared | [docs](https://platform.iflow.cn/en/cli/examples/mcp) |
| jan | platform Jan data `mcp_config.json` → `mcpServers` (Linux Flatpak under `~/.var/app/ai.jan.Jan/data/Jan/data`) | same | match | [docs](https://docs.jan.ai/desktop/integrations/mcp-servers) |
| intent | none readable: Intent keeps `mcp.servers` in the secrets file `~/intent/.secrets.json`, which is never read | — | opaque: the count is unknown, never zero | [docs](https://intentapp.dev/docs) |
| jcode | `~/.jcode/mcp.json`; `~/.claude.json`; project `.mcp.json` | own file and Claude's, as a shared reader | match for the user scope; the project file is out of scope | [docs](https://jcode.sh/docs) |
| junie | `~/.junie/mcp/mcp.json` → `mcpServers` | same | match | [docs](https://junie.jetbrains.com/docs/junie-cli-mcp-configuration.html) |
| kilo | `~/.config/kilo/kilo.json(c)` → `mcp`; legacy `~/.kilocode/cli/global/settings/mcp_settings.json`; VS Code `…/kilocode.kilo-code/settings/mcp_settings.json` | all | match | [docs](https://kilo.ai/docs/automate/mcp/using-in-kilo-code) |
| kimi | `~/.kimi-code/mcp.json`, `~/.kimi/mcp.json` | both | match | [docs](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/mcp) |
| kiro | `~/.kiro/settings/mcp.json` → `mcpServers` | same | match | [docs](https://kiro.dev/docs/mcp/configuration/) |
| minimax | `~/.minimax/mcp.json` → `mcpServers` | same | match | [docs](https://code.minimax.io/docs/code/agents/mcp) |
| mimocode | `~/.config/mimocode/{config,mimocode}.json(c)` → `mcp`; `~/.claude.json` compatibility | the config files and Claude | match | [docs](https://mimo.xiaomi.com/mimocode/mcp-servers) |
| nanocoder | platform config `.mcp.json` (`~/.config/nanocoder`, `~/Library/Preferences/nanocoder`, `%APPDATA%\nanocoder`) | all three | match | [docs](https://docs.nanocollective.org/nanocoder/docs/v1.32.0/configuration/mcp-configuration) |
| omp | `~/.omp/agent/mcp.json`; named profile `~/.omp/profiles/<p>/agent/mcp.json` | the default profile | partial: an active profile is env-selected | [docs](https://omp.sh/docs/mcp) |
| openclaw | `~/.openclaw/openclaw.json` → `mcp.servers` (JSON5) | same, parsed as JSONC | match for comments/trailing commas; unquoted JSON5 keys are not accepted | [docs](https://docs.openclaw.ai/tools/mcp) |
| opencode | `~/.config/opencode/opencode.json(c)` → `mcp` (V1) and `mcp.servers` (V2), including mixed files | same | match for V1, V2 and mixed files | [docs](https://opencode.ai/docs/mcp-servers/) |
| openhands | `~/.openhands/mcp.json` → `mcpServers` | same | match | [docs](https://docs.openhands.dev/openhands/usage/cli/mcp-servers) |
| openinterpreter | `~/.openinterpreter/config.toml` → `[mcp_servers]` | same | match | [docs](https://www.openinterpreter.com/docs/terminal/mcp) |
| openworker | `~/.config/coworker/mcp.json` → `mcpServers` | same | match | [source](https://github.com/andrewyng/openworker/blob/main/coworker/mcp/config.py) |
| paseo | none: Paseo hosts other agents (their own MCP files keep their owners) and `daemon.mcpServer` makes Paseo an MCP server for outside clients | — | none documented | [docs](https://paseo.sh/docs/mcp) |
| codenomad | none: CodeNomad runs OpenCode and owns no MCP list (OpenCode's row keeps its file); `runtime.json` is never read | — | none documented | — |
| openchamber | none: OpenChamber runs OpenCode and owns no MCP list (OpenCode's row keeps its file) | — | none documented | — |
| pi | `~/.pi/agent/mcp.json` → `mcpServers` | same | match | [docs](https://docs.pi.dev/latest/mcp) |
| poolside | `~/.config/poolside/settings.yaml` → `mcp_servers`; stdio fields at the entry level, remote `transport: {type, url, headers}` (headers are a `Name: value` list) | same | match | [docs](https://docs.poolside.ai/mcp-servers) |
| qoder | `~/.qoder/settings.json` → `mcpServers` | same | match | [docs](https://docs.qoder.com/cli/mcp-servers.md) |
| qwen | `~/.qwen/settings.json` → `mcpServers` | same | match | [docs](https://qwenlm.github.io/qwen-code-docs/en/users/features/mcp/) |
| raycast | none readable: MCP servers live in Raycast's encrypted `main.db` (`mcp_servers` table) | the store path is probed; nothing is read | missing: the app store is encrypted and not read, so the count is unknown, never zero | [docs](https://manual.raycast.com/ai/model-context-protocol) |
| roocode | VS Code `…/rooveterinaryinc.roo-cline/settings/mcp_settings.json` | same | match; project `.roo/mcp.json` is out of scope | [docs](https://roocodeinc.github.io/Roo-Code/features/mcp/using-mcp-in-roo) |
| rovodev | `~/.rovodev/mcp.json` → `mcpServers` | same | match | [docs](https://support.atlassian.com/rovo/docs/connect-to-an-mcp-server-in-rovo-dev-cli/) |
| smallcode | `~/.config/smallcode/mcp.json` | same | match | [repo](https://github.com/Doorman11991/smallcode) |
| t3code | `~/.t3/userdata/settings.json` → `mcpServers` (saved transport shape or flat docs shape) | same; `projectSettingsOverrides` is project-scoped and not read | match | [docs](https://github.com/pingdotgg/t3code/blob/main/docs/user/tools.md) |
| tabnine | `~/.tabnine/agent/settings.json` → `mcpServers` | same | match | [docs](https://docs.tabnine.com/main/getting-started/tabnine-agent/mcp-intro-and-setup/mcp-server-config) |
| trae | `~/.trae/mcp.json` → `mcpServers` | same | match | [docs](https://docs.trae.ai/ide/mcp-server-install-links) |
| unsloth | `studio.db` MCP server table | none | missing | [PR](https://github.com/unslothai/unsloth/pull/5750) |
| vibe | `~/.vibe/config.toml` → `[[mcp_servers]]` | same | match | [docs](https://docs.mistral.ai/vibe/code/cli/mcp-servers) |
| vscode | user profile `mcp.json` (deprecated Local harness); Copilot Global is `~/.copilot/mcp-config.json` | default `Code/User/mcp.json` from the deprecated Local harness; the Copilot harness global file is read under `copilot` and is not duplicated on `vscode`; profile files are not read | partial | [docs](https://code.visualstudio.com/docs/agents/reference/mcp-configuration) |
| warp | `~/.warp/.mcp.json`; `~/.agents/.mcp.json`; `~/.claude.json`; `~/.codex/config.toml`; CLI `~/.warp_cli/.mcp.json` | all five | match | [docs](https://docs.warp.dev/agents/capabilities/mcp/) |
| windsurf | Devin Desktop (formerly Windsurf): `~/.codeium/windsurf/mcp_config.json`; engine `~/.config/devin/mcp_config.json` | both | match | [docs](https://docs.devin.ai/cli/extensibility/mcp/configuration) |
| zcode | `~/.zcode/cli/config.json` → `mcp.servers`; `~/.agents/mcp.json` fallback | both | match | [docs](https://www.zcode.network/en/docs/mcp-services/) |
| zed | `~/.config/zed/settings.json` → `context_servers` (Windows `%APPDATA%\Zed`) | both | match | [docs](https://zed.dev/docs/ai/mcp.html) |
| zencoder | `~/.zencoder/mcp.json` | same | match | [docs](https://docs.zencoder.ai/features/mcp-deep-dive) |
| zero | `~/.config/zero/config.json` → `mcp.servers` plus compiled-in defaults `exa` (on) and `aimlapi` (off) | the defaults merged field-by-field with `mcp.servers` overrides; read-only | unverified: README documents `zero mcp` but not the defaults; observed from installed 0.15.1 (2026-12-30) | [site](https://zero.twigpine.com) |
| lmstudio | root `~/.lmstudio/mcp.json` → `mcpServers`, shared with Bionic | same, as an owner of the shared file | unverified: observed from installed 0.4.32 (2026-12-30) | [docs](https://lmstudio.ai/docs/app/plugins/mcp) |
| bionic | `~/.lmstudio/apps/bionic/.internal/ng-mcp.json` → `servers` array plus the shared root `mcp.json` | both; `ng-mcp.json` is read-only | unverified: observed from installed 1.2.9 (2026-12-30); no separate vendor page | [site](https://lmstudio.ai/docs/app/plugins/mcp) |
| zot | `$ZOT_HOME/mcp.json` → `mcpServers` | all three platform paths | match | [docs](https://www.zot.sh/docs/mcp) |
| nod | profile PostgreSQL `discovered_connections` | same, read-only while the app runs | match | [docs](https://docs.n8n.io/) |
| muse | Muse Code: `~/.config/muse/settings.json` → `mcpServers` (legacy `mcp_servers` accepted) | same | match | [docs](https://meta-models.github.io/muse-code-sdk/next/guides/extend/mcp-servers/) |
| ollama | none: an MCP client PR was closed, and its experimental `~/.ollama/mcp-servers.json` never shipped | — | none documented | [PR](https://github.com/ollama/ollama/pull/13700) |

**gptme's global MCP switch.** gptme's `MCPConfig.enabled` defaults to false, so
a `[[mcp.servers]]` entry is declared but does not start until
`[mcp] enabled = true` is set. The user files merge `config.local.toml` over
`config.toml` over `config.runtime.toml`, and the strongest layer that declares
`enabled` wins. The scan applies that gate to every gptme port, including
servers gptme discovers from Claude, Codex and Cursor, because `gptme-util mcp
list` reports MCP disabled in that state. Project `gptme.toml` can override the
switch per workspace and is out of scope. To check an install directly, run
`gptme-util capabilities --format json` and read `config.mcp_enabled`, or
`gptme-util mcp list`, which prints `MCP is disabled in config` when off.

**gptme's MCP import is user-level.** gptme imports servers from Claude Code
(`~/.claude.json`), Codex (`~/.codex/config.toml`), Cursor (`~/.cursor/mcp.json`)
and Claude Desktop from any workspace, including an isolated project directory.
It does not read `~/.agents/mcp.json`. gptme 0.39.0 has no import reader; the
shared readers table records the 0.40 behaviour.

### Application databases

| Agent | Path | Table | Kind |
|---|---|---|---|
| Cherry Studio | platform `CherryStudio/Data/cherrystudio.sqlite`; Linux also the Flatpak mirror under `~/.var/app/com.cherry_ai.CherryStudio/config/CherryStudio` | `mcp_server` | SQLite, read-only |
| Nod | profile `…/profiles/local/database/data` | `discovered_connections` | PostgreSQL, queried while the app runs; nothing is started |

### Bundles

No application currently installs servers in a bundle file. Freebuff Desktop's
`~/.freebuff/mcp.json` holds approvals and connection state, not server
definitions; the app reads definitions from `~/.agents/mcp.json`, so the
sidecar is never read as servers.

## Shared readers

| Source | Recorded readers |
|---|---|
| `~/.agents/mcp.json` | freebuff, freebuff-cli, zcode, codebuff |
| `~/.agents/.mcp.json` | warp |
| `~/.claude.json` | mimocode, warp, gptme, jcode |
| `~/.codex/config.toml` | chatgpt, warp, gptme |
| `~/.cursor/mcp.json` | gptme |
| `~/.gemini/config/mcp_config.json` | antigravity |
| `~/.lmstudio/mcp.json` | lmstudio, bionic (owners of the shared file) |
| `~/.lmstudio/skills` | bionic (Bionic's user-global skill folder is the shared LM Studio home skills/; see [skills](skills.md)) |

Documented readers are deliberately left out of the table when attributing
would overstate this build. Oh-My-Pi imports only project-level Claude, Codex
and OpenCode MCP config (since 19.3.0), never a home-directory file. Hanzo's
read of `~/.codex/config.toml` is a legacy path only, so attributing every
Codex server to Hanzo would be worse than omitting it. gptme also documents
importing Claude Desktop's `claude_desktop_config.json`; those files stay
attributed to `claude` only here.

## Where discovery diverges

**A file that belongs to another product.** `~/.gemini` is one directory
shared by four Antigravity surfaces and the legacy Gemini CLI. The
`antigravity-cli` row (named Antigravity) owns `config/mcp_config.json` and the
App's per-surface `~/.gemini/antigravity/mcp_config.json`; on the audit host
the latter is a symlink to the shared profile, and the MCP reader reads the
same real file once so one server is not listed twice. The `antigravity` row
(named Antigravity IDE) owns `~/.gemini/antigravity-ide/mcp_config.json` and
reads the shared profile as a shared reader; the VS Code extension shares the
same profile. The empty IDE file is a parse finding with an unknown count,
never zero. The legacy `~/.gemini/settings.json` `mcpServers` map belongs to
the new binary-only `gemini` row (Gemini CLI), which shares `~/.gemini` without
declaring a root of its own. `~/.gemini/mcp-server-enablement.json` remains
unread.

**Claude Code and Claude Desktop are two files on one row.** `~/.claude.json`
is Claude Code's file; `claude_desktop_config.json` is Claude Desktop's, at
`~/Library/Application Support/Claude/` (macOS), `%APPDATA%\Claude\` (Windows)
and `~/.config/Claude/` (Linux beta). Both attribute to `claude`; the Desktop
file holds the whole-app `mcpServers` map. Claude Desktop does not document
`${VAR}` expansion, so a plaintext Desktop credential gets Desktop-specific
advice (no `${VAR}`; Desktop Extensions' sensitive fields use the OS keychain),
while Claude Code keeps `${VAR}` advice.

**Cody's HOCON settings and VS Code key.** Sourcegraph Cody reads `cody.mcpServers` from the JetBrains/CLI fallback `~/.sourcegraph/cody_settings.json` (HOCON, parsed with the documented Typesafe Config syntax subset) and from VS Code user `settings.json`, which is JSONC. The project-local `.idea/.sourcegraph/cody_settings.json` and the JetBrains `options/cody.xml` `jsonConfig` are out of scope. The guessed `~/.sourcegraph/cody/mcp.json` is not declared and must not be used.

**FreeMilk's integrations are a list, not a map.** FreeMilk keeps every integration in one JSON array, `PCIntegrations/integrations.json`. Its `kind` is Swift's encoding of an enum with a payload: an object of one member — `mcp` (a remote MCP server, the address under `kind.mcp.server.url`), `http` (an HTTP API, with its base URL and OpenAPI document in the payload) or `device` (the iPhone's own apps, Calendar, Reminders, Contacts, Photos and Maps). Only `mcp` entries are MCP servers; the other two are a different surface and are not counted, and an entry whose `kind` is none of the three, or is not such an object, makes the count unknown with a finding. An entry's `isOn` is the Integrations tab's Enabled switch, read as the row's state, and a file that does not carry it does not say the server is off. `kind.mcp.server.auth` names the headers the server is sent (`auth.headers._0` is Swift's single-element tuple, `["Authorization"]`); the values and the OAuth token are macOS Keychain items (`IntegrationSecretStore`), never in the file, and Agent Toolbox never opens the Keychain, so the row shows no header value. The vendor publishes no developer documentation: the shape was read from an integration configured in the installed app (Exa, 2.6.0, 2026-12-26). `PCIntegrations/<id>/` holds the app's cached `catalog.json` (the server's tool list) and `icon.png` for one integration — app state, not read. Per-project integration switches (`ProjectIntegrationSwitches`) are project-scoped and out of scope, and the file is read-only here: a toggle would have to edit one element of a mixed list.

**T3 Code and Paseo also hold the orchestrator role.** Their `providerInstances` (T3) and `agents.providers` (Paseo) maps are hosted-agent evidence only: an enabled key names a configured hosted harness, not an own MCP or provider list. Hosted agents keep their own files and credentials.

**T3 Code's saved transport shape.** T3 Code's saved `mcpServers` entries use a `{enabled, transport}` shape (env/headers are arrays of `{name, value, sensitive, valueRedacted}` and secrets are replaced by empty redacted values), while the docs' flat `{command, args, env}` / `{url, headers}` shape is also accepted on read; `read_t3_json` handles both. Per-project `projectSettingsOverrides.<projectId>.mcpServers` is out of scope, and T3's credential store `~/.t3/userdata/secrets/` is never read.
**Paseo's configuration declares plugins, not MCP servers.** `~/.paseo/config.json` holds Paseo's own settings, including its `plugins` map; the agents Paseo launches keep their own MCP files, which stay attributed to those rows. Paseo's `daemon.mcpServer` makes Paseo an MCP server for outside clients. Its daemon state `~/.paseo/paseo.db` and E2EE keypairs are not configuration and are not read.

**Zero has built-in MCP defaults.** Zero's MCP list includes two servers compiled into the 0.15.1 binary (`internal/config.DefaultMCPServers`): `exa` (enabled, `https://mcp.exa.ai/mcp`) and `aimlapi` (disabled, `https://mcp.aimlapi.com/mcp`). `~/.config/zero/config.json` is an override layer: a full or partial entry in `mcp.servers` merges field-by-field onto the default, so `{"exa":{"disabled":true}}` keeps the default URL, and `zero mcp remove exa` deletes the override and restores the default. A fresh install with no config file still reports both defaults. The source is read-only in Agent Toolbox; Windows paths are not declared yet.

**LM Studio and Bionic share one home but not one primary MCP file.** Both apps use the LM Studio home (default `~/.lmstudio`; `~/.lmstudio-home-pointer` relocates it when present, and on the audit host it points at `~/.cache/lm-studio`). Both initialise and sync the root `mcp.json` (`mcpServers`, declared shared between `lmstudio` and `bionic`); Bionic records its sync state in `<home>/.internal/last-synced-mcp-state.json`, which is internal state and is never scanned. Bionic's real connections live in `apps/bionic/.internal/ng-mcp.json` (`servers` array, read-only), so both files are read. `~/.lmstudio/hub/skills` is the hub artifact store, not an installed-skill folder, and is not counted. OAuth token files under `credentials/ng-mcp-oauth/` and `credentials/mcp-oauth/` are never read.

**Intent keeps its MCP servers in a secrets file.** Intent stores `mcp.servers` in `~/intent/.secrets.json`, a 0600 flat JSON map that also holds tokens and other credentials. It is a secret store, so it is never opened: `OPAQUE_MCP_SOURCES` records it, Intent's MCP count reads `—` (unknown, never zero), and a probe names the file without reading it. The daemon's non-secret `config.toml` holds only `mcp.enableUserServers` and `mcp.disabledServers` (server ids), not server definitions. The vendor docs describe global and per-workspace MCP servers in Settings → Connections.

**Remaining vendor files with no source.** Unsloth keeps servers in
`studio.db`, and its table was not present in the audit machine's database, so
nothing is declared. Command Code's inline `mcp.servers` is an array, which the
JSON reader does not accept as a server map; declaring it would raise a false
"wrong shape" finding. Forge's vendor README names `~/forge` while the
registry declares `~/.forge`.

**One file, two meanings.** `~/.claude.json` holds Claude Code's own servers and
is also a compatibility source for MiMoCode, Warp, gptme and jcode.
`~/.codex/config.toml` is Codex's, shared with the ChatGPT app, Warp and gptme.

**The GitHub Copilot app shares Copilot CLI's local MCP file.** GitHub
documents that Copilot CLI's local MCP configuration is available in the app;
no separate app MCP file is documented or scanned. GitHub-verified MCP
connectors are cloud-side and are not local config; repository MCP settings are
out of scope. `COPILOT_HOME` and `XDG_DATA_HOME` relocation remain unexpanded.
The rows are marked shared; the owner stays the file's product.

**Environment-relocated homes are not expanded.** `CODEX_HOME`,
`CLAUDE_CONFIG_DIR`, `COPILOT_HOME`, `PI_CODING_AGENT_DIR`, `OMP_PROFILE`,
`ZOT_HOME`, `MINIMAX_DATA_DIR`, `VIBE_HOME`, `MIMOCODE_HOME`, `JCODE_HOME`,
`GOOSE_PATH_ROOT`, `AIDER_DESK_HOME_DIR`, `NANOCODER_CONFIG_DIR` and
`OPENCLAW_STATE_DIR` all move a declared source or add a profile. The scan reads
the default location only.

**VS Code has two eras in one directory.** `Code/User/mcp.json` (`servers`) is
the deprecated Local harness format; the Copilot harness reads
`~/.copilot/mcp-config.json` (`mcpServers`). Profile `mcp.json` files under
`Code/User/profiles/<id>/` are a third copy and are not read. The `vscode` row
is not a shared reader for the Copilot file; the `copilot` row owns it.
`COPILOT_HOME` relocation remains unexpanded. Project `.vscode/mcp.json` is out
of scope.

**JSON5 is read as JSONC.** OpenClaw documents JSON5 for `openclaw.json`. The
JSONC parser strips comments and trailing commas but not unquoted keys or
single-quoted strings, so a hand-edited file can fail to parse. The failure is
reported as unparseable (unknown), never as zero.

**Raycast's own store.** Raycast keeps its MCP servers in `main.db`'s
`mcp_servers` table, inside the SEE-encrypted SQLite files under
`~/Library/Application Support/com.raycast.macos/` (macOS; the Keychain holds
the key). The scan does not open them: `OPAQUE_MCP_SOURCES` in
`registry/mcp_sources.rs` records the store, the agent's MCP count reads `—`
(unknown, never zero), and a probe names the store without reading it. Nod is
the only other agent whose MCP count can read unknown: while its app is closed
the Postgres database cannot be read, and the reader says so. An agent whose
vendor documents an MCP surface this build has no reader for (Unsloth's table,
`mcp-config.json` in Raycast's MCP extension) still shows its known count; a
single count cannot say "at least N", so those gaps are listed here instead.
Raycast's custom model providers and skills live in plain files and are read
(see `docs/model-providers.md` and `docs/skills.md`).

## Reader shapes

| Shape | Agents | Reader |
|---|---|---|
| JSON server map | Claude Code / Claude Desktop, Codex (TOML), Cursor, Copilot, Kimi, Qwen, Augment, Zed, OMP, Pi, Amp, OpenWorker, OpenHands, Command Code, Junie, CodeBuddy, Warp, Jan, MiniMax, Tabnine, Rovo Dev, Zot | `read_json` |
| JSONC with comments | OpenCode, Kilo, MiMoCode, Zed, Amp, OpenClaw | `jsonc::parse_jsonc` |
| Bare server map | AiderDesk | key `""`, with a `servers`/`mcpServers` unwrap |
| Dotted key | gptme, OpenClaw, ZCode | `jsonc::dotted_get` |
| TOML map | Codex, Grok, Open Interpreter, gptme, Pi (via JSON) | `read_toml` |
| TOML array of tables | Mistral Vibe | `read_toml`, self-naming entries |
| YAML map | Goose, Hermes, Poolside | `read_yaml` |
| YAML sequence | Continue | `read_yaml_list` |
| SQLite table | Cherry Studio | `read_db`, opened read-only |
| PostgreSQL table | Nod | `read_nod`, loopback query while running |
| HOCON server map | Sourcegraph Cody | `read_hocon` |
| T3 transport or flat JSON | T3 Code | `read_t3_json` |
| FreeMilk integrations list | FreeMilk | `read_freemilk_json`, an array whose `kind` is an object of one member; read-only |
| Zero defaults + JSON map | Zero | `read_zero_json`, compiled-in `exa`/`aimlapi` defaults merged with `mcp.servers` overrides; read-only |
| Bionic `servers` array | Bionic | `read_bionic_json`, `servers` array of `connection` entries, `enabled` read as the switch, read-only |

Still absent:

| Shape | Agents | What it needs |
|---|---|---|
| SQLite MCP table | Unsloth | a `studio.db` table reader |
| JSON5 proper | OpenClaw | unquoted keys and single quotes |
| Profile-selected files | OMP, VS Code, Warp CLI | the active profile, which the file does not name |
| Per-project user maps | Claude (`projects.<path>.mcpServers`) | a keyed-project reader |
| Inline settings arrays | Command Code (`mcp.servers`) | an array-of-servers reader |
| Bundled/plugin-provided servers | Codex, Claude, Kilo, ZCode | plugin manifests, one level below the plugin directory |

## Local corroboration

Observed on the audit machine, existence and shape only; no server value was
copied out:

- Declared and present: `~/.claude.json`, `~/.codex/config.toml`,
  `~/.cursor/mcp.json`, `~/.copilot/mcp-config.json`,
  `~/.config/devin/mcp_config.json`, `~/.config/opencode/opencode.json`,
  `~/.config/zed/settings.json`, `~/.gemini/config/mcp_config.json`,
  `~/.grok/config.toml`, `~/.hermes/config.yaml`, `~/.minimax/mcp.json`,
  `~/.vibe/config.toml`, `~/.zcode/cli/config.json`, `~/.agents/mcp.json`,
  `~/.config/goose/config.yaml`,
  `~/.config/kilo/kilo.json`, `~/.config/mimocode/mimocode.jsonc`,
  `~/.kilocode/cli/global/settings/mcp_settings.json`, `~/.jcode/mcp.json`
  (`servers`: computer-use, node_repl), Cline's and Roo Code's VS Code
  `mcp_settings.json` (Roo Code has two servers).
- Present but not a server source: `~/.freebuff/mcp.json` (Freebuff Desktop's
  approval and connection state).
- `~/.copilot/mcp-config.json` was modified when the installed GitHub Copilot
  app started; no value was copied.
- Declared and present under `gemini`: `~/.gemini/settings.json`
  (`mcpServers`: context7, solidcraft; Gemini CLI's legacy file).
- Declared and present under `antigravity-cli`: `~/.gemini/config/mcp_config.json`
  (`mcpServers`: context7), and `~/.gemini/antigravity/mcp_config.json` (a
  symlink to the same shared profile).
- Declared and present under `antigravity`: `~/.gemini/antigravity-ide/mcp_config.json`
  (0 bytes: a parse finding, unknown count).
- Present but not declared: `~/.gemini/mcp-server-enablement.json`,
  `~/.hanzo/mcp/*.json`, a VS Code profile `mcp.json`.
- LM Studio home (relocated via `~/.lmstudio-home-pointer` to `~/.cache/lm-studio`
  on the audit host): root `mcp.json` (empty), `apps/bionic/.internal/ng-mcp.json`
  (`servers`: one enabled Exa server), and
  `apps/bionic/external-api-models.json` (three disabled example entries). No
  token or key value was copied out.

No MCP configuration was modified to produce this audit.

## Evidence

Vendor pages, by group:

- Anthropic: [MCP](https://code.claude.com/docs/en/mcp),
  [MCP quickstart](https://code.claude.com/docs/en/mcp-quickstart),
  [Claude Desktop on Linux](https://code.claude.com/docs/en/desktop-linux),
  [sensitive Desktop Extension fields](https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop)
- Model Context Protocol: [local servers](https://modelcontextprotocol.io/docs/2026-07-28/develop/connect-local-servers)
- OpenAI: [customization](https://learn.chatgpt.com/docs/customization/overview)
- Sourcegraph: [Cody](https://sourcegraph.com/docs/cody), [MCP](https://sourcegraph.com/docs/cody/capabilities/agentic-context-fetching)
- Google: [Antigravity settings](https://antigravity.google/docs/settings/),
  [customization discovery](https://antigravity.google/docs/customization-discovery/),
  [CLI migration](https://antigravity.google/docs/cli/gcli-migration/)
- OpenCode: [MCP servers](https://opencode.ai/docs/mcp-servers/),
  [config](https://opencode.ai/docs/config)
- Cursor: [MCP](https://cursor.com/docs)
- GitHub: [Copilot CLI config directory](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference),
  [GitHub Copilot app](https://docs.github.com/en/copilot/concepts/agents/github-copilot-app),
  [customize the app](https://docs.github.com/en/copilot/how-tos/github-copilot-app/customize-github-copilot-app),
  [MCP customizations](https://docs.github.com/en/copilot/concepts/customizations/mcp),
  [VS Code MCP configuration](https://code.visualstudio.com/docs/agents/reference/mcp-configuration)
- Qwen: [MCP](https://qwenlm.github.io/qwen-code-docs/en/users/features/mcp/)
- Amp: [MCP](https://ampcode.com/docs/customize/mcp)
- Goose: [extensions](https://goose-docs.ai/docs/getting-started/using-extensions/)
- Augment: [integrations and MCP](https://docs.augmentcode.com/cli/integrations)
- Zed: [MCP](https://zed.dev/docs/ai/mcp.html)
- Mistral: [Vibe MCP](https://docs.mistral.ai/vibe/code/cli/mcp-servers)
- Charm: [Crush configuration](https://crush.charm.land/configuration/)
- Poolside: [MCP servers](https://docs.poolside.ai/mcp-servers)
- Kimi: [MCP](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/mcp)
- ZCode: [MCP](https://www.zcode.network/en/docs/mcp-services/)
- Factory: [MCP](https://docs.factory.com/harness/mcp)
- Junie: [MCP configuration](https://junie.jetbrains.com/docs/junie-cli-mcp-configuration.html)
- Cline: [MCP](https://docs.cline.bot/mcp/mcp-overview)
- Roo Code: [MCP](https://roocodeinc.github.io/Roo-Code/features/mcp/using-mcp-in-roo)
- Kilo: [MCP](https://kilo.ai/docs/automate/mcp/using-in-kilo-code)
- Zot: [MCP](https://www.zot.sh/docs/mcp)
- Hermes: [MCP](https://hermesagent.com/docs/user-guide/features/mcp)
- Command Code: [MCP](https://commandcode.ai/docs/mcp)
- Pi: [MCP](https://docs.pi.dev/latest/mcp)
- Oh-My-Pi: [MCP](https://omp.sh/docs/mcp)
- Devin: [MCP configuration](https://docs.devin.ai/cli/extensibility/mcp/configuration)
- Tabnine: [MCP server config](https://docs.tabnine.com/main/getting-started/tabnine-agent/mcp-intro-and-setup/mcp-server-config)
- Rovo Dev: [MCP](https://support.atlassian.com/rovo/docs/connect-to-an-mcp-server-in-rovo-dev-cli/)
- AiderDesk: [MCP servers](https://aiderdesk.dev/docs/agent-mode/mcp-servers)
- Open Interpreter: [MCP](https://www.openinterpreter.com/docs/terminal/mcp)
- gptme: [MCP](https://gptme.org/docs/mcp.html)
- OpenClaw: [MCP](https://docs.openclaw.ai/tools/mcp)
- Warp: [MCP](https://docs.warp.dev/agents/capabilities/mcp/)
- Jan: [MCP servers](https://docs.jan.ai/desktop/integrations/mcp-servers)
- MiniMax: [MCP servers](https://code.minimax.io/docs/code/agents/mcp)
- MiMoCode: [MCP servers](https://mimo.xiaomi.com/mimocode/mcp-servers)
- Nanocoder: [MCP configuration](https://docs.nanocollective.org/nanocoder/docs/v1.32.0/configuration/mcp-configuration)
- Hanzo: [config example](https://docs.hanzo.ai/docs/dev/configuration/example-config/)
- Jcode: [docs](https://jcode.sh/docs)
- SmallCode: [repository](https://github.com/Doorman11991/smallcode)
- Unsloth: [MCP servers PR](https://github.com/unslothai/unsloth/pull/5750)
- iFlow: [MCP](https://platform.iflow.cn/en/cli/examples/mcp)
- Qoder: [MCP servers](https://docs.qoder.com/cli/mcp-servers.md)
- Kiro: [MCP configuration](https://kiro.dev/docs/mcp/configuration/)
- Trae: [MCP](https://docs.trae.ai/ide/mcp-server-install-links)
- Zencoder: [MCP deep dive](https://docs.zencoder.ai/features/mcp-deep-dive)
- OpenHands: [MCP servers](https://docs.openhands.dev/openhands/usage/cli/mcp-servers)
- OpenWorker: [MCP config source](https://github.com/andrewyng/openworker/blob/main/coworker/mcp/config.py)
- Warp: [file locations](https://docs.warp.dev/terminal/settings/file-locations/)
- Muse: [MCP servers](https://meta-models.github.io/muse-code-sdk/next/guides/extend/mcp-servers/)
- Forge: [repository](https://github.com/tailcallhq/forgecode/)
- FreeMilk: [site](https://www.freemilk.ai) (no developer documentation is published; the integration file and its shape were read from a configured integration in the installed app 2.6.0 on 2026-12-26)
- Ollama: [MCP client PR](https://github.com/ollama/ollama/pull/13700)
