//! Where each agent declares its model providers.
//!
//! A source names one agent's global (home-directory) provider file in its
//! own format. Only formats verified against the vendor's file are declared;
//! an agent with no source here is not queryable for providers and its count
//! reads unknown — never zero. The companion `docs/model-providers.md`
//! records the survey behind this table, agent by agent.

use crate::platform::{ScanPath, common, linux, macos, unix, windows};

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

pub static PROVIDER_SOURCES: &[ProviderSource] = &[
    // Claude Code: an Anthropic sign-in in ~/.claude.json, an optional
    // endpoint or credential in settings.json's env.
    ProviderSource {
        path: common("~/.claude.json"),
        format: ProviderFormat::ClaudeOAuth,
        agent: "claude",
        auth_path: None,
        label: "Claude Code",
    },
    ProviderSource {
        path: common("~/.claude/settings.json"),
        format: ProviderFormat::ClaudeSettings,
        agent: "claude",
        auth_path: None,
        label: "Claude Code",
    },
    // Codex and Augure CLI share the Codex TOML shape; Augure's auth command
    // replaces the OpenAI sign-in, so its built-in row comes from its table.
    ProviderSource {
        path: common("~/.codex/config.toml"),
        format: ProviderFormat::CodexToml,
        agent: "codex",
        auth_path: Some(common("~/.codex/auth.json")),
        label: "Codex",
    },
    ProviderSource {
        path: unix("~/.augure/config.toml"),
        format: ProviderFormat::CodexToml,
        agent: "augure-cli",
        auth_path: Some(unix("~/.augure/augure-auth.json")),
        label: "Augure CLI",
    },
    // OpenCode and its forks keep the same provider map. OpenCode's own
    // sign-ins live in its XDG data directory; the forks' stores are not
    // declared, so only their declared providers are read.
    ProviderSource {
        path: common("~/.config/opencode/opencode.json"),
        format: ProviderFormat::OpenCodeJson,
        agent: "opencode",
        auth_path: Some(unix("~/.local/share/opencode/auth.json")),
        label: "OpenCode",
    },
    ProviderSource {
        path: common("~/.config/opencode/opencode.jsonc"),
        format: ProviderFormat::OpenCodeJson,
        agent: "opencode",
        auth_path: Some(unix("~/.local/share/opencode/auth.json")),
        label: "OpenCode",
    },
    ProviderSource {
        path: common("~/.config/kilo/kilo.json"),
        format: ProviderFormat::OpenCodeJson,
        agent: "kilo",
        auth_path: Some(unix("~/.local/share/kilo/auth.json")),
        label: "Kilo",
    },
    ProviderSource {
        path: common("~/.config/kilo/kilo.jsonc"),
        format: ProviderFormat::OpenCodeJson,
        agent: "kilo",
        auth_path: Some(unix("~/.local/share/kilo/auth.json")),
        label: "Kilo",
    },
    ProviderSource {
        path: common("~/.config/mimocode/mimocode.json"),
        format: ProviderFormat::OpenCodeJson,
        agent: "mimocode",
        auth_path: Some(unix("~/.local/share/mimocode/auth.json")),
        label: "MiMoCode",
    },
    ProviderSource {
        path: common("~/.config/mimocode/mimocode.jsonc"),
        format: ProviderFormat::OpenCodeJson,
        agent: "mimocode",
        auth_path: Some(unix("~/.local/share/mimocode/auth.json")),
        label: "MiMoCode",
    },
    // Mistral Vibe.
    ProviderSource {
        path: common("~/.vibe/config.toml"),
        format: ProviderFormat::VibeToml,
        agent: "vibe",
        auth_path: None,
        label: "Mistral Vibe",
    },
    // Zed.
    ProviderSource {
        path: unix("~/.config/zed/settings.json"),
        format: ProviderFormat::ZedJsonc,
        agent: "zed",
        auth_path: None,
        label: "Zed",
    },
    ProviderSource {
        path: windows("AppData/Roaming/Zed/settings.json"),
        format: ProviderFormat::ZedJsonc,
        agent: "zed",
        auth_path: None,
        label: "Zed",
    },
    // Antigravity CLI and Qwen Code share the settings shape.
    ProviderSource {
        path: common("~/.gemini/settings.json"),
        format: ProviderFormat::GeminiSettings,
        agent: "antigravity-cli",
        auth_path: None,
        label: "Antigravity CLI",
    },
    ProviderSource {
        path: common("~/.qwen/settings.json"),
        format: ProviderFormat::GeminiSettings,
        agent: "qwen",
        auth_path: None,
        label: "Qwen Code",
    },
    // Goose.
    ProviderSource {
        path: unix("~/.config/goose/config.yaml"),
        format: ProviderFormat::GooseYaml,
        agent: "goose",
        auth_path: None,
        label: "Goose",
    },
    ProviderSource {
        path: windows("AppData/Roaming/Block/goose/config/config.yaml"),
        format: ProviderFormat::GooseYaml,
        agent: "goose",
        auth_path: None,
        label: "Goose",
    },
    // Pi.
    ProviderSource {
        path: common("~/.pi/agent/models.json"),
        format: ProviderFormat::PiModels,
        agent: "pi",
        auth_path: Some(common("~/.pi/agent/auth.json")),
        label: "Pi",
    },
    // Kimi.
    ProviderSource {
        path: common("~/.kimi/config.json"),
        format: ProviderFormat::KimiJson,
        agent: "kimi",
        auth_path: None,
        label: "Kimi",
    },
    // Hermes Agent.
    ProviderSource {
        path: unix("~/.hermes/config.yaml"),
        format: ProviderFormat::HermesYaml,
        agent: "hermes",
        auth_path: None,
        label: "Hermes Agent",
    },
    // MiniMax Code.
    ProviderSource {
        path: common("~/.minimax/config.yaml"),
        format: ProviderFormat::MinimaxYaml,
        agent: "minimax",
        auth_path: None,
        label: "MiniMax Code",
    },
    // Grok Build, Jan, Open Interpreter, Jcode and Smallcode keep
    // Codex-style TOML providers under one of several table spellings; the
    // reader covers the shapes each declares.
    ProviderSource {
        path: common("~/.grok/config.toml"),
        format: ProviderFormat::CodexToml,
        agent: "grok",
        auth_path: None,
        label: "Grok Build",
    },
    ProviderSource {
        path: common("~/.jan/config.toml"),
        format: ProviderFormat::CodexToml,
        agent: "jan",
        auth_path: None,
        label: "Jan",
    },
    ProviderSource {
        path: common("~/.openinterpreter/config.toml"),
        format: ProviderFormat::CodexToml,
        agent: "openinterpreter",
        auth_path: None,
        label: "Open Interpreter",
    },
    ProviderSource {
        path: common("~/.jcode/config.toml"),
        format: ProviderFormat::CodexToml,
        agent: "jcode",
        auth_path: None,
        label: "Jcode",
    },
    ProviderSource {
        path: unix("~/.config/smallcode/config.toml"),
        format: ProviderFormat::CodexToml,
        agent: "smallcode",
        auth_path: None,
        label: "Smallcode",
    },
    // Forge writes `[[providers]]` tables, Vibe's shape.
    ProviderSource {
        path: common("~/.forge/.forge.toml"),
        format: ProviderFormat::VibeToml,
        agent: "forge",
        auth_path: None,
        label: "Forge",
    },
    // gptme merges config.local.toml over config.toml over the read-only
    // config.runtime.toml defaults, and keys from `[[providers]]` / `[env]`
    // or its `credentials.toml` store select both custom and built-in
    // providers. Sources are read in override order so a merged declaration
    // keeps the more specific file as its source.
    ProviderSource {
        path: unix("~/.config/gptme/config.local.toml"),
        format: ProviderFormat::GptmeToml,
        agent: "gptme",
        auth_path: None,
        label: "gptme (local)",
    },
    ProviderSource {
        path: unix("~/.config/gptme/config.toml"),
        format: ProviderFormat::GptmeToml,
        agent: "gptme",
        auth_path: None,
        label: "gptme",
    },
    ProviderSource {
        path: unix("~/.config/gptme/config.runtime.toml"),
        format: ProviderFormat::GptmeToml,
        agent: "gptme",
        auth_path: None,
        label: "gptme (runtime)",
    },
    ProviderSource {
        path: unix("~/.config/gptme/credentials.toml"),
        format: ProviderFormat::GptmeCredentialsToml,
        agent: "gptme",
        auth_path: None,
        label: "gptme (credentials)",
    },
    // Command Code writes OpenCode's provider map in its own file.
    ProviderSource {
        path: common("~/.commandcode/providers.json"),
        format: ProviderFormat::OpenCodeJson,
        agent: "commandcode",
        auth_path: Some(common("~/.commandcode/auth.json")),
        label: "Command Code",
    },
    // Zot (macOS data dir; its Linux location is not declared in the
    // registry roots either), Zencoder and OpenClaw write Pi's shape.
    ProviderSource {
        path: macos("~/Library/Application Support/zot/models.json"),
        format: ProviderFormat::PiModels,
        agent: "zot",
        auth_path: Some(macos("~/Library/Application Support/zot/auth.json")),
        label: "Zot",
    },
    ProviderSource {
        path: linux(".local/state/zot/models.json"),
        format: ProviderFormat::PiModels,
        agent: "zot",
        auth_path: Some(linux(".local/state/zot/auth.json")),
        label: "Zot",
    },
    ProviderSource {
        path: common("~/.zencoder/settings.json"),
        format: ProviderFormat::PiModels,
        agent: "zencoder",
        auth_path: None,
        label: "Zencoder",
    },
    ProviderSource {
        path: common("~/.openclaw/openclaw.json"),
        format: ProviderFormat::PiModels,
        agent: "openclaw",
        auth_path: None,
        label: "OpenClaw",
    },
    // Oh-My-Pi writes Pi's shape as YAML, and keeps its configured providers
    // as credentials in the agent database beside it.
    ProviderSource {
        path: common("~/.omp/agent/models.yml"),
        format: ProviderFormat::PiYaml,
        agent: "omp",
        auth_path: None,
        label: "Oh-My-Pi",
    },
    ProviderSource {
        path: common("~/.omp/agent/agent.db"),
        format: ProviderFormat::OmpDb,
        agent: "omp",
        auth_path: None,
        label: "Oh-My-Pi",
    },
    // Crush's legacy JSON config (the current crushrc is a shell script,
    // which is executable configuration and never parsed as data).
    ProviderSource {
        path: common("~/.config/crush/crush.json"),
        format: ProviderFormat::KimiJson,
        agent: "crush",
        auth_path: None,
        label: "Charm Crush",
    },
    // Copilot CLI, Nanocoder, AiderDesk and CodeBuddy spell providers as
    // arrays (CodeBuddy names the vendor per model).
    ProviderSource {
        path: common("~/.copilot/providers.json"),
        format: ProviderFormat::ArrayProviders,
        agent: "copilot",
        auth_path: None,
        label: "GitHub Copilot",
    },
    ProviderSource {
        path: unix("~/.config/nanocoder/agents.config.json"),
        format: ProviderFormat::ArrayProviders,
        agent: "nanocoder",
        auth_path: None,
        label: "Nanocoder",
    },
    ProviderSource {
        path: macos("~/Library/Preferences/nanocoder/agents.config.json"),
        format: ProviderFormat::ArrayProviders,
        agent: "nanocoder",
        auth_path: None,
        label: "Nanocoder",
    },
    ProviderSource {
        path: common("~/.aider-desk/settings.json"),
        format: ProviderFormat::ArrayProviders,
        agent: "aider-desk",
        auth_path: None,
        label: "AiderDesk",
    },
    ProviderSource {
        path: common("~/.codebuddy/models.json"),
        format: ProviderFormat::ArrayProviders,
        agent: "codebuddy",
        auth_path: None,
        label: "CodeBuddy",
    },
    // Factory Droid.
    ProviderSource {
        path: common("~/.factory/settings.json"),
        format: ProviderFormat::FactoryJson,
        agent: "factory",
        auth_path: None,
        label: "Factory Droid",
    },
    // Continue (discontinued; its leftover config still names providers).
    ProviderSource {
        path: common("~/.continue/config.yaml"),
        format: ProviderFormat::ContinueYaml,
        agent: "continue",
        auth_path: None,
        label: "Continue",
    },
    // Cherry Studio keeps providers in its application database.
    ProviderSource {
        path: macos("~/Library/Application Support/CherryStudio/Data/cherrystudio.sqlite"),
        format: ProviderFormat::CherryDb,
        agent: "cherry",
        auth_path: None,
        label: "Cherry Studio",
    },
    ProviderSource {
        path: linux("~/.config/CherryStudio/Data/cherrystudio.sqlite"),
        format: ProviderFormat::CherryDb,
        agent: "cherry",
        auth_path: None,
        label: "Cherry Studio",
    },
    // The community Flatpak keeps its XDG directories under ~/.var/app.
    ProviderSource {
        path: linux(
            "~/.var/app/com.cherry_ai.CherryStudio/config/CherryStudio/Data/cherrystudio.sqlite",
        ),
        format: ProviderFormat::CherryDb,
        agent: "cherry",
        auth_path: None,
        label: "Cherry Studio",
    },
    ProviderSource {
        path: windows("AppData/Roaming/CherryStudio/Data/cherrystudio.sqlite"),
        format: ProviderFormat::CherryDb,
        agent: "cherry",
        auth_path: None,
        label: "Cherry Studio",
    },
    // VS Code custom endpoint models.
    ProviderSource {
        path: macos("~/Library/Application Support/Code/User/chatLanguageModels.json"),
        format: ProviderFormat::VsCodeJson,
        agent: "vscode",
        auth_path: None,
        label: "Visual Studio Code",
    },
    ProviderSource {
        path: linux("~/.config/Code/User/chatLanguageModels.json"),
        format: ProviderFormat::VsCodeJson,
        agent: "vscode",
        auth_path: None,
        label: "Visual Studio Code",
    },
    ProviderSource {
        path: windows("AppData/Roaming/Code/User/chatLanguageModels.json"),
        format: ProviderFormat::VsCodeJson,
        agent: "vscode",
        auth_path: None,
        label: "Visual Studio Code",
    },
    // Cline and Cursor keep their settings in VS Code's global state
    // database; only the plaintext provider keys are read.
    ProviderSource {
        path: macos("~/Library/Application Support/Code/User/globalStorage/state.vscdb"),
        format: ProviderFormat::ClineDb,
        agent: "cline",
        auth_path: None,
        label: "Cline",
    },
    ProviderSource {
        path: linux("~/.config/Code/User/globalStorage/state.vscdb"),
        format: ProviderFormat::ClineDb,
        agent: "cline",
        auth_path: None,
        label: "Cline",
    },
    ProviderSource {
        path: windows("AppData/Roaming/Code/User/globalStorage/state.vscdb"),
        format: ProviderFormat::ClineDb,
        agent: "cline",
        auth_path: None,
        label: "Cline",
    },
    ProviderSource {
        path: macos("~/Library/Application Support/Cursor/User/globalStorage/state.vscdb"),
        format: ProviderFormat::CursorDb,
        agent: "cursor",
        auth_path: None,
        label: "Cursor",
    },
    ProviderSource {
        path: linux("~/.config/Cursor/User/globalStorage/state.vscdb"),
        format: ProviderFormat::CursorDb,
        agent: "cursor",
        auth_path: None,
        label: "Cursor",
    },
    ProviderSource {
        path: windows("AppData/Roaming/Cursor/User/globalStorage/state.vscdb"),
        format: ProviderFormat::CursorDb,
        agent: "cursor",
        auth_path: None,
        label: "Cursor",
    },
    // Single-provider agents: one model, one endpoint, one key.
    ProviderSource {
        path: common("~/.aider.conf.yml"),
        format: ProviderFormat::AiderYaml,
        agent: "aider",
        auth_path: None,
        label: "Aider",
    },
    ProviderSource {
        path: common("~/.openhands/agent_settings.json"),
        format: ProviderFormat::OpenHandsJson,
        agent: "openhands",
        auth_path: None,
        label: "OpenHands",
    },
    ProviderSource {
        path: common("~/.iflow/settings.json"),
        format: ProviderFormat::IflowJson,
        agent: "iflow",
        auth_path: None,
        label: "iFlow",
    },
    ProviderSource {
        path: unix("~/.config/poolside/settings.yaml"),
        format: ProviderFormat::PoolsideYaml,
        agent: "poolside",
        auth_path: None,
        label: "Poolside",
    },
    ProviderSource {
        path: common("~/.kiro/settings/cli.json"),
        format: ProviderFormat::KiroJson,
        agent: "kiro",
        auth_path: None,
        label: "Kiro",
    },
    ProviderSource {
        path: common("~/.gemini/antigravity-cli/settings.json"),
        format: ProviderFormat::AntigravityJson,
        agent: "antigravity-cli",
        auth_path: None,
        label: "Antigravity CLI",
    },
    ProviderSource {
        path: common("~/.zcode/v2/provider_config.json"),
        format: ProviderFormat::ZcodeJson,
        agent: "zcode",
        auth_path: None,
        label: "ZCode",
    },
    ProviderSource {
        path: common("~/.junie/config.json"),
        format: ProviderFormat::JunieJson,
        agent: "junie",
        auth_path: None,
        label: "Junie",
    },
    ProviderSource {
        path: common("~/.dsh/settings.yaml"),
        format: ProviderFormat::DshYaml,
        agent: "deepseek-harness",
        auth_path: None,
        label: "DeepSeek Harness",
    },
    // Augure Desktop is a Hermes-shaped app: same model/providers keys.
    ProviderSource {
        path: common("~/.augure-desktop/config.yaml"),
        format: ProviderFormat::HermesYaml,
        agent: "augure-desktop",
        auth_path: None,
        label: "Augure Desktop",
    },
    // Crush keeps no provider table; its session database records the
    // provider and model each message ran against.
    ProviderSource {
        path: common("~/.crush/crush.db"),
        format: ProviderFormat::CrushDb,
        agent: "crush",
        auth_path: None,
        label: "Charm Crush",
    },
    // ChatGPT's provider is always OpenAI, through the sign-in it shares
    // with Codex.
    ProviderSource {
        path: common("~/.codex/auth.json"),
        format: ProviderFormat::ImplicitAuth,
        agent: "chatgpt",
        auth_path: None,
        label: "ChatGPT",
    },
    // Freebuff (app and CLI alike) runs on Manicode's cloud; the account
    // credential's presence is the configuration.
    ProviderSource {
        path: common("~/.config/manicode/credentials.json"),
        format: ProviderFormat::FreebuffJson,
        agent: "freebuff",
        auth_path: None,
        label: "Freebuff Desktop",
    },
    ProviderSource {
        path: common("~/.config/manicode/credentials.json"),
        format: ProviderFormat::FreebuffJson,
        agent: "freebuff-cli",
        auth_path: None,
        label: "Freebuff CLI",
    },
    // Ollama's local server: its config file's presence, at the canonical
    // loopback endpoint.
    ProviderSource {
        path: common("~/.ollama/config.json"),
        format: ProviderFormat::OllamaJson,
        agent: "ollama",
        auth_path: None,
        label: "Ollama",
    },
    // Command Code's subscription selection; its BYOK map is the OpenCode
    // source above, its subscription key lives in auth.json.
    ProviderSource {
        path: common("~/.commandcode/config.json"),
        format: ProviderFormat::CommandCodeJson,
        agent: "commandcode",
        auth_path: Some(common("~/.commandcode/auth.json")),
        label: "Command Code",
    },
    // Unsloth Studio's provider table.
    ProviderSource {
        path: common("~/.unsloth/studio/studio.db"),
        format: ProviderFormat::UnslothDb,
        agent: "unsloth",
        auth_path: None,
        label: "Unsloth",
    },
    // Managed services: a settings file naming the selected model on the
    // vendor's own hosted provider.
    ProviderSource {
        path: common("~/.augment/settings.json"),
        format: ProviderFormat::ManagedJson,
        agent: "augment",
        auth_path: None,
        label: "Augment",
    },
    ProviderSource {
        path: common("~/.config/devin/config.json"),
        format: ProviderFormat::ManagedJson,
        agent: "devin",
        auth_path: None,
        label: "Devin for Terminal",
    },
    ProviderSource {
        path: common("~/.tabnine/agent/settings.json"),
        format: ProviderFormat::ManagedJson,
        agent: "tabnine",
        auth_path: None,
        label: "Tabnine CLI",
    },
    ProviderSource {
        path: common("~/.hanzo/settings.json"),
        format: ProviderFormat::ManagedJson,
        agent: "hanzo",
        auth_path: None,
        label: "Hanzo",
    },
    ProviderSource {
        path: common("~/.rovodev/config.yml"),
        format: ProviderFormat::ManagedYaml,
        agent: "rovodev",
        auth_path: None,
        label: "Rovo Dev",
    },
    // Roo Code keeps per-profile provider metadata in plaintext global
    // state; only the credentials are in SecretStorage.
    ProviderSource {
        path: macos("~/Library/Application Support/Code/User/globalStorage/state.vscdb"),
        format: ProviderFormat::RooDb,
        agent: "roocode",
        auth_path: None,
        label: "Roo Code",
    },
    ProviderSource {
        path: linux("~/.config/Code/User/globalStorage/state.vscdb"),
        format: ProviderFormat::RooDb,
        agent: "roocode",
        auth_path: None,
        label: "Roo Code",
    },
    ProviderSource {
        path: windows("AppData/Roaming/Code/User/globalStorage/state.vscdb"),
        format: ProviderFormat::RooDb,
        agent: "roocode",
        auth_path: None,
        label: "Roo Code",
    },
    // Trae's custom-model cache and Qoder's custom-model list ride in
    // their VS Code-family state databases.
    ProviderSource {
        path: macos("~/Library/Application Support/Trae/User/globalStorage/state.vscdb"),
        format: ProviderFormat::TraeDb,
        agent: "trae",
        auth_path: None,
        label: "Trae",
    },
    ProviderSource {
        path: linux("~/.config/Trae/User/globalStorage/state.vscdb"),
        format: ProviderFormat::TraeDb,
        agent: "trae",
        auth_path: None,
        label: "Trae",
    },
    ProviderSource {
        path: windows("AppData/Roaming/Trae/User/globalStorage/state.vscdb"),
        format: ProviderFormat::TraeDb,
        agent: "trae",
        auth_path: None,
        label: "Trae",
    },
    ProviderSource {
        path: macos("~/Library/Application Support/Qoder/User/globalStorage/state.vscdb"),
        format: ProviderFormat::QoderDb,
        agent: "qoder",
        auth_path: None,
        label: "Qoder",
    },
    ProviderSource {
        path: linux("~/.config/Qoder/User/globalStorage/state.vscdb"),
        format: ProviderFormat::QoderDb,
        agent: "qoder",
        auth_path: None,
        label: "Qoder",
    },
    ProviderSource {
        path: windows("AppData/Roaming/Qoder/User/globalStorage/state.vscdb"),
        format: ProviderFormat::QoderDb,
        agent: "qoder",
        auth_path: None,
        label: "Qoder",
    },
    // Nod's model connections share its profile Postgres with its MCP
    // connections; the reader queries only while Nod runs.
    ProviderSource {
        path: macos("~/Library/Application Support/nod/profiles/local/database/data"),
        format: ProviderFormat::NodDb,
        agent: "nod",
        auth_path: None,
        label: "Nod",
    },
    ProviderSource {
        path: linux("~/.var/app/io.n8n.Nod/config/nod/profiles/local/database/data"),
        format: ProviderFormat::NodDb,
        agent: "nod",
        auth_path: None,
        label: "Nod",
    },
    ProviderSource {
        path: windows("AppData/Roaming/nod/profiles/local/database/data"),
        format: ProviderFormat::NodDb,
        agent: "nod",
        auth_path: None,
        label: "Nod",
    },
    // OpenWorker's secret store profiles and Warp's custom endpoints.
    ProviderSource {
        path: unix("~/.config/coworker/secrets.json"),
        format: ProviderFormat::OpenWorkerJson,
        agent: "openworker",
        auth_path: None,
        label: "OpenWorker",
    },
    ProviderSource {
        path: windows("AppData/Roaming/coworker/secrets.json"),
        format: ProviderFormat::OpenWorkerJson,
        agent: "openworker",
        auth_path: None,
        label: "OpenWorker",
    },
    ProviderSource {
        path: macos("~/.warp/settings.toml"),
        format: ProviderFormat::WarpToml,
        agent: "warp",
        auth_path: None,
        label: "Warp",
    },
    ProviderSource {
        path: linux("~/.config/warp-terminal/settings.toml"),
        format: ProviderFormat::WarpToml,
        agent: "warp",
        auth_path: None,
        label: "Warp",
    },
    // Freebuff BYOK connections (shared store, app and CLI) and the
    // managed-catalog selection in Manicode settings. Codebuff shares
    // the account store; its BYOK surface is unverified, so only the
    // account credential source below covers it.
    ProviderSource {
        path: common("~/.config/freebuff/byok/connections.json"),
        format: ProviderFormat::FreebuffByokJson,
        agent: "freebuff",
        auth_path: None,
        label: "Freebuff Desktop",
    },
    ProviderSource {
        path: common("~/.config/freebuff/byok/connections.json"),
        format: ProviderFormat::FreebuffByokJson,
        agent: "freebuff-cli",
        auth_path: None,
        label: "Freebuff CLI",
    },
    ProviderSource {
        path: common("~/.config/manicode/settings.json"),
        format: ProviderFormat::ManagedJson,
        agent: "freebuff",
        auth_path: None,
        label: "Freebuff Desktop",
    },
    ProviderSource {
        path: common("~/.config/manicode/settings.json"),
        format: ProviderFormat::ManagedJson,
        agent: "freebuff-cli",
        auth_path: None,
        label: "Freebuff CLI",
    },
    ProviderSource {
        path: common("~/.config/manicode/settings.json"),
        format: ProviderFormat::ManagedJson,
        agent: "codebuff",
        auth_path: None,
        label: "Codebuff",
    },
    ProviderSource {
        path: common("~/.config/manicode/credentials.json"),
        format: ProviderFormat::FreebuffJson,
        agent: "codebuff",
        auth_path: None,
        label: "Codebuff",
    },
    // Muse's provider is always Meta AI; the Chrome-bridge config the app
    // writes at setup is the local evidence (its secret is never read out).
    ProviderSource {
        path: macos("~/Library/Application Support/Muse/ChromeBridge/config.json"),
        format: ProviderFormat::MuseJson,
        agent: "muse",
        auth_path: None,
        label: "Muse",
    },
    // Crush's main config lives in its data directory, beside the session
    // database above; its Hyper sign-in is declared there too.
    ProviderSource {
        path: unix("~/.local/share/crush/crush.json"),
        format: ProviderFormat::CrushJson,
        agent: "crush",
        auth_path: None,
        label: "Charm Crush",
    },
    // Raycast's custom model providers; Raycast watches the file.
    ProviderSource {
        path: common("~/.config/raycast/ai/providers.yaml"),
        format: ProviderFormat::RaycastYaml,
        agent: "raycast",
        auth_path: None,
        label: "Raycast",
    },
];

/// Whether this agent's provider configuration can be queried at all. An
/// agent with no source is unknown, never "no providers".
pub fn queryable(agent: &str) -> bool {
    PROVIDER_SOURCES.iter().any(|source| source.agent == agent)
}
