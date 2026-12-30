//! Model providers as each agent declares them.
//!
//! Each vendor keeps its providers in its own shape — a Codex
//! `[model_providers]` table, an OpenCode `provider` map, Vibe's
//! `[[providers]]`, an env var in Claude's settings. Everything is normalised
//! into `ProviderDeclaration`s, then grouped by normalised endpoint: the
//! endpoint is the provider's unique identifier, so the same provider
//! configured in two agents is one row naming both.
//!
//! Credentials are never carried. An inline key is classified, redacted in
//! the snippet, and raised as a plaintext-secret finding; an env-var name or
//! an auth store's entry type is configuration, and is all that is kept.
//! Auth stores (`auth.json` files) are read for presence and type only.

use crate::jsonc;
use crate::model::{
    Finding, FindingCategory, FindingKind, FindingTarget, ModelProvider, Probe, ProbeResult,
    Provenance, ProviderAuth, ProviderDeclaration,
};
use crate::registry::{self, ProviderFormat};
use crate::secrets;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;

mod endpoint;
mod pipeline;
mod read;
mod readers;

#[cfg(test)]
mod tests;

use endpoint::*;
use read::*;
use readers::*;

pub use endpoint::{canonical_endpoint, normalize_endpoint};
pub use pipeline::{read_all, read_all_with};

#[derive(Default)]
pub struct ProviderReadout {
    /// Providers grouped by normalised endpoint (or declared name).
    pub providers: Vec<ModelProvider>,
    /// Every declaration, flat: the per-agent counts come from here.
    pub declarations: Vec<ProviderDeclaration>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
    /// Agents with a provider source that could not be read. Their provider
    /// count is unknown, not zero.
    pub unknown: Vec<String>,
}

impl ProviderReadout {
    /// Declarations an agent itself makes, or `None` when its configuration
    /// could not be queried — an undeclared source, or a file that did not
    /// read. An agent whose file simply declares no provider counts zero.
    pub fn own_count(&self, agent: &str) -> Option<usize> {
        if !registry::queryable(agent) || self.unknown.iter().any(|id| id == agent) {
            return None;
        }
        Some(
            self.declarations
                .iter()
                .filter(|d| d.agent == agent)
                .count(),
        )
    }
}

/// A declaration before grouping, with the one fact grouping does not keep:
/// whether an inline credential was found in plaintext.
#[derive(Debug)]
struct Raw {
    decl: ProviderDeclaration,
    inline_secret: Option<String>,
    /// The provider id as the declaring file wrote it. Dedupe matches on it
    /// across an agent's files before display names are applied, so a
    /// selection-only row in one file joins the declaration in another.
    provider_id: Option<String>,
    /// Raise the plaintext-credential finding but emit no row: a gptme
    /// `[[providers]]` entry shadowed by a built-in provider is ignored by
    /// gptme, yet a key written in it is still on disk.
    secret_only: bool,
    /// Where the plaintext credential itself sits when it is not at the
    /// declaration's line (a gptme `[env]` key in the merged sibling file).
    secret_source: Option<Provenance>,
    /// Read by gptme's merge-by-name reader: its declarations are already in
    /// override order, so the first one keeps the endpoint. Set by the gptme
    /// readers themselves, not by the agent id.
    gptme_merge: bool,
}

/// One gptme config file, held so the pipeline can merge the local override
/// (`config.local.toml`) over the base (`config.toml`) before reading.
pub(in crate::providers) struct GptmeConfig {
    pub raw: String,
    pub path: std::path::PathBuf,
    pub display: String,
    pub agent: String,
    pub label: String,
}

impl Raw {
    fn with_id(mut self, id: &str) -> Self {
        self.provider_id = Some(id.to_string());
        self
    }
}

#[derive(Debug)]
enum ReadErr {
    Parse(String),
    Shape(String),
    /// A database whose schema this build does not know: unknown, and no
    /// finding, because the vendor owns the schema.
    Schema(String),
}

/// Text-format reader: parse the raw file and return the declarations it makes.
type TextReader = fn(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr>;

/// Text-format readers, keyed by format. Adding a provider format = one
/// `read_*` function + one row here; `read_source` never grows a new arm.
/// Must cover all 42 non-DB variants.
const TEXT_READERS: &[(ProviderFormat, TextReader)] = &[
    (ProviderFormat::CodexToml, read_codex_toml_adapter),
    (ProviderFormat::VibeToml, read_vibe_toml_adapter),
    (ProviderFormat::GptmeToml, read_gptme_toml_adapter),
    (
        ProviderFormat::GptmeCredentialsToml,
        read_gptme_credentials_toml_adapter,
    ),
    (ProviderFormat::OpenCodeJson, read_open_code_json_adapter),
    (ProviderFormat::MinimaxYaml, read_minimax_yaml_adapter),
    (ProviderFormat::ZedJsonc, read_zed_jsonc_adapter),
    (ProviderFormat::ClaudeSettings, read_claude_settings_adapter),
    (ProviderFormat::ClaudeOAuth, read_claude_o_auth_adapter),
    (ProviderFormat::GeminiSettings, read_gemini_settings_adapter),
    (ProviderFormat::GooseYaml, read_goose_yaml_adapter),
    (ProviderFormat::PiModels, read_pi_models_adapter),
    (ProviderFormat::KimiJson, read_kimi_json_adapter),
    (ProviderFormat::HermesYaml, read_hermes_yaml_adapter),
    (ProviderFormat::PiYaml, read_pi_yaml_adapter),
    (ProviderFormat::ArrayProviders, read_array_providers_adapter),
    (ProviderFormat::FactoryJson, read_factory_json_adapter),
    (ProviderFormat::ContinueYaml, read_continue_yaml_adapter),
    (ProviderFormat::VsCodeJson, read_vs_code_json_adapter),
    (ProviderFormat::AiderYaml, read_aider_yaml_adapter),
    (ProviderFormat::OpenHandsJson, read_open_hands_json_adapter),
    (ProviderFormat::IflowJson, read_iflow_json_adapter),
    (ProviderFormat::PoolsideYaml, read_poolside_yaml_adapter),
    (ProviderFormat::KiroJson, read_kiro_json_adapter),
    (
        ProviderFormat::AntigravityJson,
        read_antigravity_json_adapter,
    ),
    (ProviderFormat::ZcodeJson, read_zcode_json_adapter),
    (ProviderFormat::JunieJson, read_junie_json_adapter),
    (ProviderFormat::DshYaml, read_dsh_yaml_adapter),
    (ProviderFormat::RaycastYaml, read_raycast_yaml_adapter),
    (ProviderFormat::ImplicitAuth, read_implicit_auth_adapter),
    (ProviderFormat::FreebuffJson, read_freebuff_json_adapter),
    (ProviderFormat::OllamaJson, read_ollama_json_adapter),
    (
        ProviderFormat::CommandCodeJson,
        read_command_code_json_adapter,
    ),
    (ProviderFormat::ManagedJson, read_managed_json_adapter),
    (ProviderFormat::ManagedYaml, read_managed_yaml_adapter),
    (
        ProviderFormat::OpenWorkerJson,
        read_open_worker_json_adapter,
    ),
    (ProviderFormat::WarpToml, read_warp_toml_adapter),
    (
        ProviderFormat::FreebuffByokJson,
        read_freebuff_byok_json_adapter,
    ),
    (ProviderFormat::MuseJson, read_muse_json_adapter),
    (ProviderFormat::CrushJson, read_crush_json_adapter),
    (ProviderFormat::ZeroJson, read_zero_adapter),
    (ProviderFormat::BionicJson, read_bionic_adapter),
];

fn read_source(
    format: ProviderFormat,
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    TEXT_READERS
        .iter()
        .find(|(f, _)| *f == format)
        .map(|(_, reader)| reader(agent, raw, path, display, auth_path))
        .unwrap_or_else(|| Err(ReadErr::Schema(format!("no reader for {format:?}"))))
}

fn read_codex_toml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    read_codex(agent, raw, path, display, auth_path)
}

fn read_vibe_toml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    read_vibe(agent, raw, path, display)
}

fn read_gptme_toml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    read_gptme(agent, raw, path, display)
}

fn read_gptme_credentials_toml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    read_gptme_credentials(agent, raw, path, display)
}

fn read_open_code_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        let auth = auth_store_types(auth_path);
        read_opencode_map(agent, &doc, raw, path, display, &auth, auth_path)
    }
}

fn read_minimax_yaml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc: Value = serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
        read_opencode_map(agent, &doc, raw, path, display, &BTreeMap::new(), None)
    }
}

fn read_zed_jsonc_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_zed(agent, &doc, raw, path, display)
    }
}

fn read_claude_settings_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_claude_settings(agent, &doc, raw, path, display))
    }
}

fn read_claude_o_auth_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_claude_oauth(agent, &doc, raw, path, display))
    }
}

fn read_gemini_settings_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_gemini(agent, &doc, raw, path, display))
    }
}

fn read_goose_yaml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc: Value = serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
        read_goose(agent, &doc, raw, path, display)
    }
}

fn read_pi_models_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_pi(agent, &doc, raw, path, display, auth_path)
    }
}

fn read_kimi_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_kimi(agent, &doc, raw, path, display)
    }
}

fn read_hermes_yaml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc: Value = serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
        read_hermes(agent, &doc, raw, path, display)
    }
}

fn read_pi_yaml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc: Value = serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
        read_pi(agent, &doc, raw, path, display, None)
    }
}

fn read_array_providers_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_array_providers(agent, &doc, raw, path, display)
    }
}

fn read_factory_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_factory(agent, &doc, raw, path, display)
    }
}

fn read_continue_yaml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc: Value = serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
        read_continue(agent, &doc, raw, path, display)
    }
}

fn read_vs_code_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_vscode(agent, &doc, raw, path, display)
    }
}

fn read_aider_yaml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc: Value = serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
        Ok(read_aider(agent, &doc, raw, path, display))
    }
}

fn read_open_hands_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_openhands(agent, &doc, raw, path, display))
    }
}

fn read_iflow_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_iflow(agent, &doc, raw, path, display))
    }
}

fn read_poolside_yaml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc: Value = serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
        Ok(read_poolside(agent, &doc, raw, path, display))
    }
}

fn read_kiro_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_kiro(agent, &doc, raw, path, display))
    }
}

fn read_antigravity_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_antigravity(agent, &doc, raw, path, display))
    }
}

fn read_zcode_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_zcode(agent, &doc, raw, path, display)
    }
}

fn read_junie_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_junie(agent, &doc, raw, path, display))
    }
}

fn read_dsh_yaml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc: Value = serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
        read_dsh(agent, &doc, raw, path, display)
    }
}

fn read_raycast_yaml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc: Value = serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
        read_raycast(agent, &doc, raw, path, display)
    }
}

fn read_implicit_auth_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_implicit_auth(agent, &doc, raw, path, display))
    }
}

fn read_freebuff_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_freebuff(agent, &doc, raw, path, display))
    }
}

fn read_ollama_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_ollama(agent, &doc, raw, path, display))
    }
}

fn read_command_code_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_commandcode(agent, &doc, raw, path, display, auth_path))
    }
}

fn read_managed_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_managed(agent, &doc, raw, path, display))
    }
}

fn read_managed_yaml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc: Value = serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
        Ok(read_managed(agent, &doc, raw, path, display))
    }
}

fn read_open_worker_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_openworker(agent, &doc, raw, path, display))
    }
}

fn read_warp_toml_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    read_warp(agent, raw, path, display)
}

fn read_freebuff_byok_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_freebuff_byok(agent, &doc, raw, path, display)
    }
}

fn read_muse_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        Ok(read_muse(agent, &doc, path, display))
    }
}

fn read_crush_json_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_crush_json(agent, &doc, raw, path, display)
    }
}

// ---------------------------------------------------------------------------
// Codex-style TOML (Codex, Augure CLI)
// ---------------------------------------------------------------------------

fn read_zero_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_zero(agent, &doc, raw, path, display)
    }
}

fn read_bionic_adapter(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    _auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    {
        let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
        read_bionic(agent, &doc, raw, path, display)
    }
}

fn read_db_source(
    format: ProviderFormat,
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    match format {
        ProviderFormat::CherryDb => read_cherry_db(agent, path, display),
        ProviderFormat::ClineDb => read_cline_db(agent, path, display),
        ProviderFormat::CursorDb => read_cursor_db(agent, path, display),
        ProviderFormat::CrushDb => read_crush_db(agent, path, display),
        ProviderFormat::UnslothDb => read_unsloth_db(agent, path, display),
        ProviderFormat::RooDb => read_roo_db(agent, path, display),
        ProviderFormat::TraeDb => read_trae_db(agent, path, display),
        ProviderFormat::QoderDb => read_qoder_db(agent, path, display),
        ProviderFormat::NodDb => read_nod_db(agent, path, display),
        ProviderFormat::OmpDb => read_omp_db(agent, path, display),
        _ => Ok(Vec::new()),
    }
}
