# Model providers: which agents can be queried

Agent Toolbox lists the model providers each agent is configured with,
grouped by **normalised endpoint** — the endpoint is the provider's unique
identifier across agents. A declaration's endpoint is normalised to the
OpenAI/Codex style definition: scheme, host, port and path prefix, with the
operation suffix (`/chat/completions`, `/responses`, `/messages`,
`:generateContent`) and a trailing API version segment (`v1`, `v4`,
`v1beta`, …) removed, plus a default port, a trailing slash, userinfo and
any query. `https://API.OpenAI.com:443/v1/`,
`https://api.openai.com/v1/responses` and `https://api.openai.com` are one
provider, as are `http://127.0.0.1:11434/v1` and `http://127.0.0.1:11434`.
The version strip separates real endpoints rather than merging them:
`https://api.z.ai/api/coding/paas` and `…/api/coding/paas/v4` are one
provider (the coding plan), while `https://api.z.ai/api/paas/v4` — the
regular, credits-based API — normalises to `https://api.z.ai/api/paas` and
stays a different one, because its prefix differs before the version.

Where an agent names a well-known provider without declaring an endpoint
(an OAuth sign-in, an auth-store entry), the documented canonical endpoint
is used, already in normalised form (`openai` → `https://api.openai.com`,
`anthropic` → `https://api.anthropic.com`, `google`/`gemini` →
`https://generativelanguage.googleapis.com`, `github-copilot` →
`https://api.githubcopilot.com`, `openrouter` → `https://openrouter.ai/api`,
`mistral` → `https://api.mistral.ai`, `ollama` → `http://127.0.0.1:11434`,
`groq` → `https://api.groq.com/openai`, `deepseek`, `moonshot-ai`,
`zai`/`zhipu` → `https://api.z.ai/api/paas`, `xai`), plus the other
documented defaults found in the same pass — `hyper` →
`https://hyper.charm.land`, `hanzo`, `opencode` →
`https://opencode.ai/inference/openai`, `inception`, `infron` →
`https://llm.onerouter.pro`, `cline` → `https://api.cline.bot/api`,
`commandcode` → `https://api.commandcode.ai/provider`, `aihubmix`,
`cherryai`, `cherryin` → `https://open.cherryin.net`, `siliconflow`,
`together` → `https://api.together.ai`, `zai-coding-plan` →
`https://api.z.ai/api/coding/paas`, `zhipuai-coding-plan` →
`https://open.bigmodel.cn/api/coding/paas`, `lmstudio` →
`http://localhost:1234`, `metaai` → `https://api.meta.ai`, and
`freebuff`/`manicode`/`codebuff` → `https://www.codebuff.com/api`. No
single default exists for Augment (tenant-specific hosts), Kiro, Bedrock
or Vertex AI (region-parameterised), Tabnine or Rovo Dev (no public
inference base URL documented), or Devin (two unverified candidates), so
those stay endpoint-less rather than guessed; unknown is shown as `—`,
never invented.

Endpoints on loopback port 1234 (or provider id `lmstudio`) group under
**LM Studio**; this mapping is unchanged.

Display names are canonicalised in the core once, so every surface agrees:
known providers read `OpenAI`, `Anthropic`, `Ollama`, `Poolside`,
`llama.cpp`, `Z.ai`, `Google Gemini`, `AIHubMix`, and so on, whatever
spelling the declaring file used; an id-like custom name is title-cased
(`cherry-gateway` → `Cherry Gateway`); a multi-word proper name as
declared is kept. The raw spelling remains in each declaration's snippet.

Credentials are never carried into output. An env-var name or auth-store
entry *type* is configuration and is kept; an inline key is classified,
redacted in every snippet, and raised as a plaintext-secret finding.
Auth stores are read for presence and type only.

## Queryable agents (69)

These declare providers in a global ($HOME) file this build reads. The
reader for each lives in `crates/atb-core/src/providers/`; the file list
is `crates/atb-core/src/registry/provider_sources.rs`.

| Agent | File(s) | Shape |
|---|---|---|
| aider | `~/.aider.conf.yml` | one `model` + `openai-api-base` + key |
| aider-desk | `~/.aider-desk/settings.json` | `providers[]` profiles |
| bionic | `~/.lmstudio/apps/bionic/external-api-models.json` | `models` map with `baseUrl`, `apiKey` (placeholder/reference or literal redacted), `apiStyle`, `model`, `enabled` |
| antigravity-cli | `~/.gemini/antigravity-cli/settings.json` | `modelProvider`, custom models embedding `gemini-api://<base>/models/<id>` |
| gemini | `~/.gemini/settings.json` | Gemini-family settings: `security.auth.selectedType`, `model.name`, `modelProviders` |
| augure-cli | `~/.augure/config.toml` | Codex `[model_providers.*]`, command auth |
| cherry | `…/CherryStudio/Data/cherrystudio.sqlite` | `user_provider`/`user_model` tables (snake_case; legacy `providers` on old builds); a row counts when it holds a key or is enabled with a declared endpoint, and `is_enabled` with a key or auth method is the app's on/off mark (not a default) |
| claude | `~/.claude.json`, `~/.claude/settings.json` | `oauthAccount` presence; `model` choice; `ANTHROPIC_BASE_URL`/credential env |
| cline | VS Code `…/globalStorage/state.vscdb` | `apiProvider` + `*BaseUrl` keys (key in SecretStorage) |
| codebuddy | `~/.codebuddy/models.json` | `models[]` with `vendor` + `url` |
| codex | `~/.codex/config.toml` (+ `auth.json`) | `[model_providers.*]`, `model_provider`; built-in OpenAI from the sign-in |
| commandcode | `~/.commandcode/providers.json` | OpenCode provider map |
| continue | `~/.continue/config.yaml` | `models[]` with `provider` + `apiBase` (discontinued product; leftover config still counts) |
| copilot | `~/.copilot/providers.json` | `providers[]` with `baseUrl`; shared by Copilot CLI and the GitHub Copilot app, subscription models are cloud-side, and the app's BYOK connections live in app settings with credentials in the OS credential store (opaque, not read; no local provider file is documented) |
| crush | `~/.local/share/crush/crush.json`, `~/.crush/crush.db`, `~/.config/crush/crush.json` | main config `providers.<id>` (inline key or OAuth block, incl. Charm Hyper) selected by `models.large`/`small`; session database `messages.provider`/`model`; legacy config-dir `providers.<id>` when present (current `crushrc` is executable shell, never parsed) |
| cursor | Cursor `…/globalStorage/state.vscdb` | `openAIBaseUrl` in the `applicationUser` blob (key encrypted) |
| deepseek-harness | `~/.dsh/settings.yaml` | `llm-pi-ai.providers`, `llm-deepseek` |
| factory | `~/.factory/settings.json` | `customModels[]` with `baseUrl` |
| forge | `~/.forge/.forge.toml` | `[[providers]]` with `id` + `url` |
| goose | `~/.config/goose/config.yaml` (+ `custom_providers/*.json`) | `active_provider` (legacy `GOOSE_PROVIDER`), `providers:`, `<X>_HOST` |
| gptme | `~/.config/gptme/config.toml`, `config.local.toml`, `config.runtime.toml`, `credentials.toml` | `[[providers]]` with `base_url`/`api_key_env`; built-in `[env]` API keys; `[models].default`/`[env].MODEL` selection; `credentials.toml` key presence; the config files are merged, local wins and runtime is the lowest layer |
| grok | `~/.grok/config.toml` | `[model_providers.*]` and `[model.*]` |
| hermes | `~/.hermes/config.yaml` | `model.{provider, base_url}` (the active provider, even when the `providers:` map does not list it), `providers.<id>.api` |
| iflow | `~/.iflow/settings.json` | single `{selectedAuthType, baseUrl, modelName}` |
| jan | `~/.jan/config.toml` | `[providers.<name>]` (desktop secrets are keyring-side) |
| jcode | `~/.jcode/config.toml` | `[providers.<name>]`, `[provider] default_provider` |
| junie | `~/.junie/config.json` | `{provider, model}`, `proxies[]` |
| kilo | `~/.config/kilo/kilo.json(.c)` (+ XDG `auth.json`) | OpenCode provider map; sign-ins from the auth store's types, selected by `model` |
| kimi | `~/.kimi/config.json` | `providers.<id>.base_url`, `models.<name>.provider` |
| kiro | `~/.kiro/settings/cli.json` | `chat.defaultModel` on the managed service (no endpoint) |
| mimocode | `~/.config/mimocode/mimocode.jsonc` (+ XDG `auth.json`) | OpenCode provider map; sign-ins from the auth store's types |
| minimax | `~/.minimax/config.yaml` | OpenCode-shaped `provider` map as YAML; `defaultModel` names the active provider |
| nanocoder | `~/.config/nanocoder/agents.config.json` | `providers[]` with `baseUrl` |
| omp | `~/.omp/agent/agent.db`, `~/.omp/agent/models.yml` (+ `config.yml` model roles) | `auth_credentials` providers (credential kind only, never the value); `modelRoles.default` names the active one; `models.yml` adds Pi-shape endpoints |
| openclaw | `~/.openclaw/openclaw.json` | `models.providers.<id>` (Pi shape) |
| opencode | `~/.config/opencode/opencode.json(.c)` (+ XDG `auth.json`) | `provider` map; built-ins from the auth store's types |
| openhands | `~/.openhands/agent_settings.json` | single `llm{model, api_key, base_url}` |
| openinterpreter | `~/.openinterpreter/config.toml` | `[providers.<name>]` |
| pi | `~/.pi/agent/models.json` (+ `auth.json`) | `providers.<id>.baseUrl`; sign-ins by type |
| poolside | `~/.config/poolside/settings.yaml` | single `pool.api_url`; token presence in `credentials.json` |
| qwen | `~/.qwen/settings.json` | `modelProviders.<family>[]`, `security.auth.selectedType` |
| smallcode | `~/.config/smallcode/config.toml` | `[model]{provider, name, baseUrl}` |
| vibe | `~/.vibe/config.toml` | `[[providers]]` with `api_base`, `api_key_env_var`; `active_model` matches a model name or alias |
| vscode | `…/Code/User/chatLanguageModels.json` | custom-endpoint entries with a per-model `url`; only the default profile is read (`Code/User/profiles/<id>/chatLanguageModels.json` is not read); built-in providers and `${input:...}` credentials stay in VS Code SecretStorage and are not read |
| zcode | `~/.zcode/v2/provider_config.json` | `providerConfigRules.providerRules[]` |
| zed | `~/.config/zed/settings.json` | `language_models.openai_compatible.<name>.api_url` (+ built-in `api_url` overrides) |
| zencoder | `~/.zencoder/settings.json` | `providers.<id>` (Pi shape) |
| zero | `~/.config/zero/config.json` | `providers[]` profiles with `activeProvider`; `apiKeyEnv` (env var name), `apiKeyStored` (OS credential-store presence) or literal `authHeaderValue` (redacted) |
| zot | `~/Library/Application Support/zot/models.json` | `providers.<id>` (Pi shape) |

| Agent | File(s) | Shape |
|---|---|---|
| augure-desktop | `~/.augure-desktop/config.yaml` | Hermes shape: `model.{provider, default, base_url}` plus a `providers:` map |
| augment | `~/.augment/settings.json` | managed service: `defaultModel` (BYOK is an enterprise web console) |
| chatgpt | `~/.codex/auth.json` (shared with Codex) | always OpenAI: the sign-in store's presence and type are the evidence |
| codebuff | `~/.config/manicode/credentials.json`, `settings.json` | account token presence (Freebuff cloud); BYOK surface unverified, so no connections reader |
| devin | `~/.config/devin/config.json` | managed service: `agent.model` (third-party keys unsupported) |
| freebuff | `~/.config/freebuff/byok/connections.json`, `~/.config/manicode/settings.json`, `credentials.json` | BYOK connections (`provider`, `model`, `baseUrl`, `credentialRef`) plus managed `freebuffModel`; always the Freebuff cloud provider otherwise |
| freebuff-cli | same shared Manicode/BYOK stores | same as freebuff desktop |
| hanzo | `~/.hanzo/settings.json` | managed service: `model`/`smallFastModel` |
| nod | profile Postgres `model_connections` (+ `model_settings` selection and backups) | read only while Nod runs, through the same connection as its MCP reader; the selected connection and its backups are active, and compatible/bifrost/Azure URLs are vault-encrypted, so those name by label host |
| ollama | `~/.ollama/config.json` | implicit local server at the canonical loopback endpoint (`OLLAMA_HOST` env can move it) |
| openworker | `~/.config/coworker/secrets.json` (+ `prefs.json`) | per-provider profiles with `base_url` in the secret store (key presence only, never copied out) |
| qoder | `…/Qoder/User/globalStorage/state.vscdb` | `aicoding.customModels`: provider/model per entry, no base URL in the blob |
| raycast | `~/.config/raycast/ai/providers.yaml` | `providers[]` with `name`, `base_url`, `api_keys` (redacted) and `models` |
| roocode | VS Code `…/globalStorage/state.vscdb` | plaintext `RooVeterinaryInc.roo-cline` profile metadata (`apiProvider`, `listApiConfigMeta`); keys stay in SecretStorage |
| rovodev | `~/.rovodev/config.yml` | managed service: `agent.modelId` |
| tabnine | `~/.tabnine/agent/settings.json` | managed service: `model.name` |
| trae | `…/Trae/User/globalStorage/state.vscdb` | `AI.agent.model.model_list_map` custom-model cache (`provider`, `base_url`); server truth, unstable cache |
| unsloth | `~/.unsloth/studio/studio.db` | `llm_providers` table; credentials encrypted in `credential_secrets` (presence only) |
| warp | `~/.warp/settings.toml` | `[agents.custom_endpoints.*]` entries; fixed-provider BYOK keys live in OS secure storage and are not recorded in the file |

| Agent | File(s) | Shape |
|---|---|---|
| muse | `~/Library/Application Support/Muse/ChromeBridge/config.json` (macOS) | always Meta AI: the desktop agent runs on Meta's cloud VM, so no endpoint is declared; the bridge config's presence is the setup evidence (its secret is never read out) |

The GitHub Copilot app adds no provider source. App-only BYOK connections are
configured in app settings with credentials in the OS credential store; they
are not read or counted, so the `copilot` row's count covers only the shared
CLI file. See [customize the app](https://docs.github.com/en/copilot/how-tos/github-copilot-app/customize-github-copilot-app)
and [add LLM models](https://docs.github.com/en/copilot/how-tos/github-copilot-app/add-llm-models).

**VS Code providers are editor-side.** VS Code BYOK uses
`chatLanguageModels.json`; the file is per profile and this build reads the
default profile only. `~/.copilot/providers.json` belongs to the `copilot` row
and is not a VS Code provider source. On-device model files under
`~/.copilot/azureml-models` are not provider configuration. Credentials in VS
Code SecretStorage are not read. See [VS Code model
providers](https://code.visualstudio.com/docs/agent-customization/model-providers).

**gptme's managed-service sign-in is a token directory.** The device-flow
login writes `~/.config/gptme/auth/gptme-cloud-<hash>.json`. That directory of
hashed files is not a provider source, so a signed-in user shows unknown auth
for the `gptme` provider unless `GPTME_CLOUD_API_KEY` is set in `[env]`.

## Not queryable, and why (10)

An agent here reports its provider count as unknown (`—`), never zero.

| Agent | Reason |
|---|---|
| amp | Provider connections live in the Amp account (server-side); the local settings file has none. |
| cody | Sourcegraph endpoint and access token live in OS secure storage or `SRC_ENDPOINT` / `SRC_ACCESS_TOKEN` env vars; no local plaintext provider list. |
| t3code | Hosted agent CLIs keep their own model sign-ins (read under their rows); T3 Code's `providerInstances` in `~/.t3/userdata/settings.json` hold instance config and redacted env overrides, and its secret store `~/.t3/userdata/secrets/` is opaque. |
| paseo | Paseo launches other agent CLIs and leaves their model credentials in those agents' own stores (read under those rows); its own `agents.providers` overrides in `~/.paseo/config.json` are not declared, and built-in provider auth is delegated. |
| codenomad | CodeNomad runs OpenCode and keeps no provider configuration of its own; OpenCode's sign-ins stay under OpenCode's row. |
| openchamber | OpenChamber runs OpenCode and keeps no provider configuration of its own; OpenCode's sign-ins stay under OpenCode's row. |
| intent | Intent runs other agent harnesses whose sign-ins stay under those rows; its daemon `config.toml` in the platform data dir holds only provider enable flags, order and CLI paths, with no local credential or endpoint list here. |
| antigravity | Antigravity IDE models are Google-plan cloud; the local state holds only base64-protobuf model-preference blobs (empty here), and the desktop app's BYOK keychain does not apply to the IDE. |
| windsurf | Devin Desktop (formerly Windsurf): BYOK keys are entered only on the vendor's web account page; the selected-model choice persists in an unpublished protobuf (`user_settings.pb`), so there is no readable local provider record. |
| freemilk | The FreeMilk account (and the optional OpenAI sign-in) keep their tokens in the macOS Keychain and the model choice is a UserDefaults pick; there is no local provider list. |
| lmstudio | LM Studio is the local inference server (OpenAI-compatible at `http://localhost:1234`, canonical provider `lmstudio` → `LM Studio`); it keeps no local provider declaration list, so its own count is unknown. |

## Databases

Cherry Studio, Cline and Cursor are read from application databases opened
read-only. An unknown table or column leaves the count unknown and raises
no finding — the vendor owns that schema. A database that cannot be opened
at all still raises one, because the user can act on it.
