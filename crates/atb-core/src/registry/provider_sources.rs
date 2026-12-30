//! Where each agent declares its model providers.
//!
//! A source names one agent's global (home-directory) provider file in its
//! own format. Only formats verified against the vendor's file are declared;
//! an agent with no source on its `Harness` row is not queryable for providers
//! and its count reads unknown — never zero. The companion
//! `docs/model-providers.md` records the survey, agent by agent.

use crate::platform::ScanPath;

/// The shape of one agent's provider declarations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderFormat {
    /// Codex-style TOML: `[model_providers.<id>]` tables with `base_url`,
    /// `wire_api`, `env_key` and `requires_openai_auth`, plus the
    /// `model_provider` selection at the top level.
    CodexToml,
    /// OpenCode-style JSON/JSONC: a `provider` map of id to
    /// `{name, npm, options: {baseURL, apiKey}, models}`.
    OpenCodeJson,
    /// Mistral Vibe TOML: `[[providers]]` tables with `name`, `api_base`,
    /// `api_key_env_var` and `api_style`, linked from `[[models]]`.
    VibeToml,
    /// gptme config TOML (`config.toml`, `config.local.toml` and the
    /// read-only `config.runtime.toml` defaults): custom `[[providers]]`
    /// tables (`base_url`, `api_key_env`), built-in providers from `[env]`
    /// API keys, and the active provider selected by `[models].default` or
    /// `[env].MODEL`.
    GptmeToml,
    /// gptme's `credentials.toml` auth store: a `[providers]` map of
    /// provider id to stored key, read for presence only. Values are never
    /// carried into output.
    GptmeCredentialsToml,
    /// Zed settings JSONC: `language_models.openai_compatible.<name>.api_url`
    /// (and the built-in providers' `api_url` overrides).
    ZedJsonc,
    /// Claude Code settings: `env` may carry `ANTHROPIC_BASE_URL` and a
    /// credential, and `model` names the selection.
    ClaudeSettings,
    /// Claude Code's home file: the presence of `oauthAccount` is the sign-in.
    /// Only that key's presence is read; nothing is taken from the file.
    ClaudeOAuth,
    /// Gemini-family settings JSON: `security.auth.selectedType` names the
    /// sign-in, and `model.name` the selection.
    GeminiSettings,
    /// Goose YAML: `active_provider` (with legacy `GOOSE_PROVIDER`), a
    /// `providers:` map of the configured ones, `<PROVIDER>_HOST` endpoints,
    /// and custom providers in `custom_providers/*.json` beside the file.
    GooseYaml,
    /// Pi's `models.json`: a `providers` map with `baseUrl`, `api`, `apiKey`
    /// and `models`; the sibling `auth.json` says how each key is supplied.
    PiModels,
    /// Kimi's config JSON: `providers.<id>` with `type`, `base_url` and
    /// `api_key`, linked from `models.<name>.provider`.
    KimiJson,
    /// Hermes YAML: `model.{provider, base_url, default}` for the active
    /// provider and a `providers:` map of id to `{api, key_env, models}`.
    HermesYaml,
    /// MiniMax Code YAML: a `provider` map in the OpenCode shape.
    MinimaxYaml,
    /// A `providers` map of id to `{baseUrl, apiKey, models}` (Pi's shape,
    /// also Zot's, Zencoder's and OpenClaw's nested `models.providers`).
    PiYaml,
    /// An array of provider objects under `providers` (Copilot CLI,
    /// Nanocoder, AiderDesk), or of models naming their vendor (CodeBuddy).
    ArrayProviders,
    /// Factory Droid settings: `customModels[]` with `baseUrl` and a
    /// `${VAR}` api key.
    FactoryJson,
    /// Continue YAML: `models[]` entries naming `provider`, `apiBase` and a
    /// model. Discontinued upstream; leftover configuration still counts.
    ContinueYaml,
    /// Cherry Studio's SQLite database: the legacy `providers` table
    /// (`id, name, api_key, api_host, models, enabled`).
    CherryDb,
    /// VS Code `chatLanguageModels.json`: custom-endpoint entries whose
    /// models carry their own `url`.
    VsCodeJson,
    /// Cline's VS Code global state (`state.vscdb`): provider and base-URL
    /// keys in plaintext, credentials in SecretStorage.
    ClineDb,
    /// Cursor's VS Code global state: the custom OpenAI base URL in the
    /// `applicationUser` blob, credentials encrypted beside it.
    CursorDb,
    /// Aider's `~/.aider.conf.yml`: one model, one endpoint, one key.
    AiderYaml,
    /// OpenHands `agent_settings.json`: one `llm{model, api_key, base_url}`.
    OpenHandsJson,
    /// iFlow settings: one `{selectedAuthType, apiKey, baseUrl, modelName}`.
    IflowJson,
    /// Poolside settings YAML: one `pool.api_url`; the token's presence is
    /// the sibling `credentials.json`.
    PoolsideYaml,
    /// Kiro CLI settings: `chat.defaultModel` on Kiro's managed service.
    KiroJson,
    /// Antigravity CLI settings: `modelProvider` plus custom models whose
    /// names embed `gemini-api://<base>/models/<id>`.
    AntigravityJson,
    /// ZCode provider rules: `config.providerConfigRules.providerRules[]`.
    ZcodeJson,
    /// Junie settings: one `{provider, model}` plus `proxies[]` endpoints.
    JunieJson,
    /// DeepSeek Harness settings YAML: `llm-pi-ai.providers` in Pi's shape
    /// and one `llm-deepseek` block.
    DshYaml,
    /// Raycast custom providers YAML: a `providers:` list of
    /// `{id, name, base_url, api_keys, models}` entries.
    RaycastYaml,
    /// Crush's session database: `messages.provider`/`model` are the only
    /// local record of what it ran against (no provider table exists).
    CrushDb,
    /// Unsloth Studio's `studio.db`: the `llm_providers` table, credentials
    /// encrypted in a sibling table.
    UnslothDb,
    /// A sign-in store whose presence and entry types are the whole
    /// evidence: ChatGPT shares Codex's `auth.json`, and its only provider
    /// is OpenAI.
    ImplicitAuth,
    /// Freebuff's Manicode account credentials: presence of an account
    /// token means the Freebuff cloud provider, endpoint-less.
    FreebuffJson,
    /// Ollama's own config file: the local server's presence is the
    /// configuration, at its canonical loopback endpoint.
    OllamaJson,
    /// Command Code's selected subscription provider: `config.json`
    /// `{provider, model}` with the key's presence in `auth.json`.
    CommandCodeJson,
    /// A managed-service settings file naming only the selected model
    /// (Augment, Devin, Tabnine, Hanzo): the service itself is the provider.
    ManagedJson,
    /// The same, as YAML (Rovo Dev).
    ManagedYaml,
    /// Roo Code's plaintext global-state profile in VS Code's
    /// `state.vscdb`: per-profile `apiProvider`/`modelId` metadata; the
    /// keys themselves stay in SecretStorage.
    RooDb,
    /// Trae's server-model cache in `state.vscdb`: custom-model entries
    /// with `provider`/`base_url`; the truth is server-side, the cache is
    /// readable but unstable.
    TraeDb,
    /// Qoder's custom-model list in `state.vscdb`: provider and model per
    /// entry, no base URL or key in the blob.
    QoderDb,
    /// Nod's model connections in its profile Postgres (`model_connections`),
    /// read through the same connection the MCP reader uses.
    NodDb,
    /// Oh-My-Pi's agent database: configured providers are rows in
    /// `auth_credentials`, and the default model role names the active one.
    OmpDb,
    /// OpenWorker's file-backed secret store: a profile per provider with
    /// its base URL; keys are present-or-not, never copied out.
    OpenWorkerJson,
    /// Warp settings TOML: `[agents.custom_endpoints.*]` entries.
    WarpToml,
    /// Freebuff BYOK connection metadata (shared by app and CLI): provider,
    /// model and credential reference, never a credential itself.
    FreebuffByokJson,
    /// Muse's Chrome-bridge config: the desktop agent runs on Meta's cloud
    /// VM, so its provider is always Meta AI; the file's presence is the
    /// setup evidence and its secret is never read into output.
    MuseJson,
    /// Crush's main config in its XDG data directory: `providers.<id>` with
    /// an inline key or OAuth block, selected by `models.large`/`small`.
    CrushJson,
    /// Zero `config.json`: `providers[]` profiles with `activeProvider`,
    /// `baseURL`, `apiKeyEnv` (env var name), `apiKeyStored` (OS
    /// credential-store presence) and literal `authHeaderValue` (redacted).
    ZeroJson,
    /// LM Studio Bionic `external-api-models.json`: a `models` map of model
    /// entries with `baseUrl`, `apiKey` (literal or placeholder), `apiStyle`,
    /// `model` and `enabled`.
    BionicJson,
}

impl ProviderFormat {
    /// Whether this format is a binary application database read only.
    pub fn is_db(&self) -> bool {
        matches!(
            self,
            ProviderFormat::CherryDb
                | ProviderFormat::ClineDb
                | ProviderFormat::CursorDb
                | ProviderFormat::CrushDb
                | ProviderFormat::UnslothDb
                | ProviderFormat::RooDb
                | ProviderFormat::TraeDb
                | ProviderFormat::QoderDb
                | ProviderFormat::NodDb
                | ProviderFormat::OmpDb
        )
    }
}

/// One file that declares model providers for one agent.
#[derive(Debug, Clone, Copy)]
pub struct ProviderSource {
    pub path: ScanPath,
    pub format: ProviderFormat,
    /// The one agent this file belongs to.
    pub agent: &'static str,
    /// A credential store beside the config, read for presence and type
    /// only — never for its values.
    pub auth_path: Option<ScanPath>,
    pub label: &'static str,
}

/// Whether this agent's provider configuration can be queried at all. An
/// agent with no source is unknown, never "no providers".
pub fn queryable(agent: &str) -> bool {
    super::tables()
        .providers()
        .iter()
        .any(|source| source.agent == agent)
}
