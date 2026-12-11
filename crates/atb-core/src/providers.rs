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
    Finding, FindingKind, ModelProvider, Probe, ProbeResult, Provenance, ProviderAuth,
    ProviderDeclaration,
};
use crate::registry::{self, ProviderFormat};
use crate::secrets;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;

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
struct Raw {
    decl: ProviderDeclaration,
    inline_secret: Option<String>,
}

#[derive(Debug)]
enum ReadErr {
    Parse(String),
    Shape(String),
    /// A database whose schema this build does not know: unknown, and no
    /// finding, because the vendor owns the schema.
    Schema(String),
}

/// Read every declared provider source from one registry table.
pub fn read_all(tables: &registry::Merged) -> ProviderReadout {
    let mut raw: Vec<Raw> = Vec::new();
    let mut findings: Vec<Finding> = Vec::new();
    let mut probes: Vec<Probe> = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    let note_unknown = |unknown: &mut Vec<String>, agent: &str| {
        if !unknown.iter().any(|id| id == agent) {
            unknown.push(agent.to_string());
        }
    };

    for source in registry::PROVIDER_SOURCES
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let _ = tables;
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        let display = crate::paths::display(&path);
        let label = format!("{} model providers", source.label);

        // Application databases are binary: read them read-only, never as
        // text, and an unknown schema is unknown without a finding.
        if matches!(
            source.format,
            ProviderFormat::CherryDb
                | ProviderFormat::ClineDb
                | ProviderFormat::CursorDb
                | ProviderFormat::CrushDb
                | ProviderFormat::UnslothDb
                | ProviderFormat::RooDb
                | ProviderFormat::TraeDb
                | ProviderFormat::QoderDb
                | ProviderFormat::NodDb
        ) {
            if !crate::paths::exists(&path) {
                probes.push(Probe {
                    path: display,
                    label,
                    result: ProbeResult::Absent,
                    detail: None,
                });
                continue;
            }
            match read_db_source(source.format, source.agent, &path, &display) {
                Ok(mut decls) => {
                    probes.push(Probe {
                        path: display,
                        label,
                        result: ProbeResult::Found,
                        detail: None,
                    });
                    for decl in &mut decls {
                        decl.decl.from_database = true;
                    }
                    raw.extend(decls);
                }
                Err(ReadErr::Schema(detail)) => {
                    probes.push(Probe {
                        path: display,
                        label,
                        result: ProbeResult::Unreadable,
                        detail: Some(detail),
                    });
                    note_unknown(&mut unknown, source.agent);
                }
                Err(ReadErr::Parse(detail)) => {
                    probes.push(Probe {
                        path: display.clone(),
                        label: label.clone(),
                        result: ProbeResult::Unreadable,
                        detail: Some(detail.clone()),
                    });
                    findings.push(
                        Finding::new(
                            FindingKind::ConfigUnreadable,
                            format!("{} database cannot be read", source.label),
                            format!(
                                "{display}: {detail}. Its model providers are unknown, not zero."
                            ),
                            Provenance::new(display, None),
                            None,
                        )
                        .about([source.agent]),
                    );
                    note_unknown(&mut unknown, source.agent);
                }
                Err(ReadErr::Shape(detail)) => {
                    probes.push(Probe {
                        path: display.clone(),
                        label,
                        result: ProbeResult::Unreadable,
                        detail: Some(detail.clone()),
                    });
                    findings.push(
                        Finding::new(
                            FindingKind::ConfigUnrecognised,
                            format!(
                                "{} model providers are in an unrecognised shape",
                                source.label
                            ),
                            format!("{display}: {detail}"),
                            Provenance::new(display, None),
                            None,
                        )
                        .about([source.agent]),
                    );
                    note_unknown(&mut unknown, source.agent);
                }
            }
            continue;
        }

        let text = match fs::read_to_string(&path) {
            Ok(text) => {
                probes.push(Probe {
                    path: display.clone(),
                    label: label.clone(),
                    result: ProbeResult::Found,
                    detail: None,
                });
                text
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                probes.push(Probe {
                    path: display,
                    label,
                    result: ProbeResult::Absent,
                    detail: None,
                });
                continue;
            }
            Err(err) => {
                probes.push(Probe {
                    path: display.clone(),
                    label: label.clone(),
                    result: ProbeResult::Unreadable,
                    detail: Some(err.to_string()),
                });
                findings.push(
                    Finding::new(
                        FindingKind::ConfigUnreadable,
                        format!("{} config cannot be read", source.label),
                        format!("{display}: {err}. Its model providers are unknown, not zero."),
                        Provenance::new(display, None),
                        None,
                    )
                    .about([source.agent]),
                );
                note_unknown(&mut unknown, source.agent);
                continue;
            }
        };

        let auth_path = source
            .auth_path
            .and_then(|spec| crate::platform::resolve(&spec));
        match read_source(
            source.format,
            source.agent,
            &text,
            &path,
            &display,
            auth_path.as_deref(),
        ) {
            Ok(decls) => raw.extend(decls),
            Err(ReadErr::Schema(detail)) => {
                findings.push(
                    Finding::new(
                        FindingKind::ConfigUnreadable,
                        format!("{} config cannot be read", source.label),
                        format!("{display}: {detail}. Its model providers are unknown, not zero."),
                        Provenance::new(display, None),
                        None,
                    )
                    .about([source.agent]),
                );
                note_unknown(&mut unknown, source.agent);
            }
            Err(ReadErr::Parse(detail)) => {
                findings.push(
                    Finding::new(
                        FindingKind::ConfigUnparseable,
                        format!("{} config does not parse", source.label),
                        format!("{display}: {detail}. Its model providers are unknown, not zero."),
                        Provenance::new(display, None),
                        None,
                    )
                    .about([source.agent]),
                );
                note_unknown(&mut unknown, source.agent);
            }
            Err(ReadErr::Shape(detail)) => {
                findings.push(
                    Finding::new(
                        FindingKind::ConfigUnrecognised,
                        format!(
                            "{} model providers are in an unrecognised shape",
                            source.label
                        ),
                        format!("{display}: {detail}. Its model providers are unknown, not empty."),
                        Provenance::new(display, None),
                        None,
                    )
                    .about([source.agent]),
                );
                note_unknown(&mut unknown, source.agent);
            }
        }
    }

    let mut declarations = dedupe(raw, &mut findings);
    declarations.sort_by(|a, b| {
        group_key(a)
            .cmp(&group_key(b))
            .then(a.agent.cmp(&b.agent))
            .then(a.name.cmp(&b.name))
    });
    let providers = group(declarations.clone());

    ProviderReadout {
        providers,
        declarations,
        findings,
        probes,
        unknown,
    }
}

/// Merge declarations of the same provider by the same agent (Claude's
/// sign-in and its settings env describe one Anthropic provider), and raise
/// the plaintext-credential finding for each inline key found.
fn dedupe(raw: Vec<Raw>, findings: &mut Vec<Finding>) -> Vec<ProviderDeclaration> {
    let mut out: Vec<ProviderDeclaration> = Vec::new();
    for item in raw {
        if let Some(field) = &item.inline_secret {
            findings.push(
                Finding::new(
                    FindingKind::SecretInPlaintext,
                    format!("{} holds a plaintext credential", item.decl.name),
                    format!(
                        "{field} in {}. The value is redacted everywhere Agent Toolbox reports it.",
                        item.decl.source.file
                    ),
                    item.decl.source.clone(),
                    None,
                )
                .about([item.decl.agent.clone()]),
            );
        }
        let decl = item.decl;
        let key = (
            decl.agent.clone(),
            group_key(&decl),
            decl.name.to_lowercase(),
        );
        if let Some(existing) = out
            .iter_mut()
            .find(|d| (d.agent.clone(), group_key(d), d.name.to_lowercase()) == key)
        {
            for model in &decl.models {
                if !existing.models.contains(model) {
                    existing.models.push(model.clone());
                }
            }
            existing.active = existing.active || decl.active;
            if existing.auth == ProviderAuth::Unknown && decl.auth != ProviderAuth::Unknown {
                existing.auth = decl.auth;
                existing.auth_ref = decl.auth_ref.clone();
            }
            if decl.endpoint.is_some() {
                existing.endpoint = decl.endpoint.clone();
            }
            for field in &decl.redacted {
                if !existing.redacted.contains(field) {
                    existing.redacted.push(field.clone());
                }
            }
        } else {
            out.push(decl);
        }
    }
    out
}

/// The identity a declaration groups under: its endpoint, or its name when
/// no endpoint is known.
fn group_key(decl: &ProviderDeclaration) -> String {
    match &decl.endpoint {
        Some(endpoint) => endpoint.clone(),
        // Squashed, so the key the interfaces derive from the display name
        // (`Xiaomi MiMo` → `builtin:xiaomimimo`) is this same string.
        None => format!("builtin:{}", squash(&decl.name)),
    }
}

fn group(declarations: Vec<ProviderDeclaration>) -> Vec<ModelProvider> {
    let mut by_key: BTreeMap<String, ModelProvider> = BTreeMap::new();
    for decl in declarations {
        let key = group_key(&decl);
        let entry = by_key.entry(key.clone()).or_insert_with(|| ModelProvider {
            key: key.clone(),
            endpoint: decl.endpoint.clone(),
            name: decl.name.clone(),
            agents: Vec::new(),
            declarations: Vec::new(),
        });
        if !entry.agents.contains(&decl.agent) {
            entry.agents.push(decl.agent.clone());
        }
        entry.declarations.push(decl);
    }
    let mut providers: Vec<ModelProvider> = by_key.into_values().collect();
    for provider in &mut providers {
        provider.agents.sort();
        // One group, one name: when the declarations name a known provider
        // in differing spellings (`google` here, `gemini` there), the
        // endpoint host's canonical name is the group's. A declaration
        // whose name is a proper multi-word label keeps it, because no
        // declaration then squashes to a known id.
        let names_known_provider = provider
            .declarations
            .iter()
            .any(|decl| canonical_display_name(&squash(&decl.name)).is_some());
        if names_known_provider {
            if let Some(endpoint) = &provider.endpoint {
                if let Some(canonical) = host_display_name(endpoint) {
                    provider.name = canonical.to_string();
                }
            }
        }
    }
    providers.sort_by(|a, b| {
        a.endpoint
            .cmp(&b.endpoint)
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    providers
}

/// Normalise a declared base URL to the OpenAI/Codex style definition: the
/// scheme, host, port and path prefix, with the operation suffix
/// (`/chat/completions`, `/responses`, `/messages`, …), a trailing API
/// version segment (`v1`, `v4`, `v1beta`, …), a default port, a trailing
/// slash, userinfo and any query or fragment removed. Two spellings of one
/// endpoint — `https://API.OpenAI.com:443/v1/`,
/// `https://api.openai.com/v1/chat/completions` and `https://api.openai.com`
/// — normalise to one string, which is what makes the endpoint usable as
/// an identifier. The version strip is what separates real endpoints:
/// `https://api.z.ai/api/coding/paas` and `…/api/coding/paas/v4` are one
/// provider (the coding plan), while `https://api.z.ai/api/paas/v4` —
/// the regular, credits-based API — is another, because its path prefix
/// differs before the version. A value that is not a URL (an env template,
/// a bare host) has no normalised form.
/// An API version path segment: `v1`, `v12`, `v1beta`, `v2alpha1`.
/// A segment like `vibe` is not one — the digits must come first.
fn is_version_segment(segment: &str) -> bool {
    let Some(rest) = segment.strip_prefix('v') else {
        return false;
    };
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return false;
    }
    let tail = &rest[digits..];
    tail.is_empty()
        || ["alpha", "beta"].iter().any(|stage| {
            tail.strip_prefix(stage)
                .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        })
}

pub fn normalize_endpoint(raw: &str) -> Option<String> {
    let raw = raw
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .strip_prefix("@url:")
        .unwrap_or(raw.trim());
    let (scheme, rest) = raw.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    // Userinfo may carry a credential; it is never part of an endpoint.
    let hostport = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = match hostport.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (hostport, None),
    };
    if host.is_empty() || host.contains('{') {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let default_port = matches!(
        (scheme.as_str(), port),
        ("https", Some("443")) | ("http", Some("80"))
    );
    let authority = match (port, default_port) {
        (Some(port), false) => format!("{host}:{port}"),
        _ => host,
    };
    let mut path = &rest[authority_end..];
    // Drop query and fragment: a signed URL's grant must not become part of
    // an identifier, nor be carried into output.
    if let Some(cut) = path.find(['?', '#']) {
        path = &path[..cut];
    }
    // An env template in the path cannot be resolved without the process
    // environment, and guessing would invent an endpoint.
    if path.contains('{') {
        return None;
    }
    let mut segments: Vec<&str> = path
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    // A generateContent call names its model in the operation segment
    // (`/models/{model}:generateContent`): both go, leaving the base.
    if segments
        .last()
        .is_some_and(|last| last == &"generateContent" || last.ends_with(":generateContent"))
    {
        segments.pop();
        if segments.last() == Some(&"models") {
            segments.pop();
        }
    }
    for suffix in [
        vec!["chat", "completions"],
        vec!["responses"],
        vec!["messages"],
        vec!["completions"],
        vec!["generateContent"],
    ] {
        if segments.len() >= suffix.len() && segments[segments.len() - suffix.len()..] == suffix[..]
        {
            segments.truncate(segments.len() - suffix.len());
            break;
        }
    }
    // A trailing version segment names the API revision, not the provider:
    // `/v1`, `/v4` and no version at all are the same endpoint once the
    // operation is gone. Only the last segment goes, so a version in the
    // middle of a longer prefix is untouched.
    if segments.last().is_some_and(|s| is_version_segment(s)) {
        segments.pop();
    }
    let path = if segments.is_empty() {
        String::new()
    } else {
        format!("/{}", segments.join("/"))
    };
    Some(format!("{scheme}://{authority}{path}"))
}

/// The documented base URL of a well-known provider id, for declarations
/// that name the provider without declaring an endpoint (an OAuth sign-in,
/// an auth-store entry). Only ids whose endpoint is public and stable are
/// listed; anything else stays unknown rather than guessed. Values are
/// already in normalised form — version segment stripped — so an implicit
/// sign-in and a declared `…/v1` base URL group together.
pub fn canonical_endpoint(name: &str) -> Option<&'static str> {
    // Matched on the squashed id, so `command-code`, `freebuff-cli` and
    // `zai-coding-plan` find the same entries as their compact spellings.
    Some(match squash(name).as_str() {
        "openai" => "https://api.openai.com",
        "anthropic" => "https://api.anthropic.com",
        "google" | "gemini" | "googlegemini" => "https://generativelanguage.googleapis.com",
        "githubcopilot" | "copilot" => "https://api.githubcopilot.com",
        "openrouter" => "https://openrouter.ai/api",
        "mistral" => "https://api.mistral.ai",
        "ollama" => "http://127.0.0.1:11434",
        "groq" => "https://api.groq.com/openai",
        "deepseek" => "https://api.deepseek.com",
        "moonshot" | "moonshotai" => "https://api.moonshot.ai",
        "zai" | "zhipu" => "https://api.z.ai/api/paas",
        "xai" => "https://api.x.ai",
        "xiaomitokenplansgp" => "https://token-plan-sgp.xiaomimimo.com",
        "hyper" => "https://hyper.charm.land",
        "hanzo" => "https://api.hanzo.ai",
        "opencode" => "https://opencode.ai/inference/openai",
        "inception" => "https://api.inceptionlabs.ai",
        "infron" => "https://llm.onerouter.pro",
        "cline" => "https://api.cline.bot/api",
        "commandcode" => "https://api.commandcode.ai/provider",
        "aihubmix" => "https://aihubmix.com",
        "cherryai" => "https://api.cherry-ai.com",
        "cherryin" => "https://open.cherryin.net",
        "siliconflow" => "https://api.siliconflow.com",
        "together" | "togetherai" => "https://api.together.ai",
        "zaicodingplan" => "https://api.z.ai/api/coding/paas",
        "zhipuaicodingplan" => "https://open.bigmodel.cn/api/coding/paas",
        "lmstudio" => "http://localhost:1234",
        "metaai" => "https://api.meta.ai",
        "freebuff" | "manicode" | "codebuff" => "https://www.codebuff.com/api",
        _ => return None,
    })
}

/// The endpoint a declaration carries: its declared URL normalised, or the
/// canonical endpoint of a well-known provider name.
fn endpoint_for(name: &str, declared: Option<&str>) -> Option<String> {
    declared
        .and_then(normalize_endpoint)
        .or_else(|| canonical_endpoint(name).map(str::to_string))
}

/// Classify a credential value the way the config offers it. A template
/// (`{env:VAR}`, `${VAR}`) names its variable and is no secret; a shell
/// command (`!…`) mints the key; anything else sitting in the file is a
/// plaintext credential the user should be told about.
fn classify_credential(value: &str) -> (ProviderAuth, Option<String>, bool) {
    let value = value.trim();
    if value.is_empty() {
        return (ProviderAuth::Unknown, None, false);
    }
    if let Some(inner) = value
        .strip_prefix("{env:")
        .and_then(|v| v.strip_suffix('}'))
    {
        return (ProviderAuth::EnvKey, Some(inner.trim().to_string()), false);
    }
    if let Some(inner) = value.strip_prefix("${").and_then(|v| v.strip_suffix('}')) {
        return (ProviderAuth::EnvKey, Some(inner.trim().to_string()), false);
    }
    if let Some(var) = value.strip_prefix('$') {
        if !var.is_empty()
            && var
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            return (ProviderAuth::EnvKey, Some(var.to_string()), false);
        }
    }
    if value.starts_with('!') {
        return (ProviderAuth::Command, None, false);
    }
    // A literal is a plaintext credential unless it reads as a placeholder:
    // Pi's local Ollama entry carries the dummy key `ollama` because the
    // schema demands a non-empty string, and calling that a leaked secret
    // would train the user to ignore the finding that matters. A long or
    // credential-shaped value is a real key whoever wrote it.
    let inline = secrets::looks_secret(value) || value.chars().count() >= 16;
    (ProviderAuth::ApiKey, None, inline)
}

fn is_loopback(endpoint: &str) -> bool {
    endpoint.contains("://127.0.0.1")
        || endpoint.contains("://localhost")
        || endpoint.contains("://[::1]")
}

/// Lines around the first line carrying any needle, redacted, with that
/// line's number. `None` when no needle is found.
fn snippet_at(raw: &str, needles: &[&str]) -> (String, Option<u32>) {
    let lines: Vec<&str> = raw.lines().collect();
    let found = needles.iter().filter_map(|needle| {
        if needle.is_empty() {
            return None;
        }
        lines.iter().position(|line| line.contains(needle))
    });
    let Some(index) = found.min() else {
        return (String::new(), None);
    };
    let start = index.saturating_sub(1);
    let end = (index + 4).min(lines.len());
    let mut snippet = secrets::redact_text(&lines[start..end].join("\n"));
    const LIMIT: usize = 2_000;
    if snippet.len() > LIMIT {
        let cut = (0..=LIMIT)
            .rev()
            .find(|i| snippet.is_char_boundary(*i))
            .unwrap_or(0);
        snippet.truncate(cut);
        snippet.push_str("\n…");
    }
    (snippet, Some(index as u32 + 1))
}

fn provenance(display: &str, path: &std::path::Path, line: Option<u32>) -> Provenance {
    Provenance::new(display.to_string(), line).with_path(path.display().to_string())
}

/// A provider name with separators removed and case folded, so `llama.cpp`,
/// `llama-cpp` and `llamacpp` compare equal.
fn squash(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The consistent display name for a well-known provider id: OpenAI,
/// Anthropic, Ollama, Poolside, llama.cpp — one spelling everywhere,
/// whatever the declaring file happened to write.
fn canonical_display_name(squashed: &str) -> Option<&'static str> {
    Some(match squashed {
        "openai" | "chatgpt" => "OpenAI",
        "anthropic" | "claude" => "Anthropic",
        "google" => "Google",
        "gemini" | "googlegemini" => "Google Gemini",
        "vertexai" => "Google Vertex AI",
        "copilot" | "githubcopilot" => "GitHub Copilot",
        "mistral" => "Mistral",
        "ollama" => "Ollama",
        "llamacpp" | "llama" => "llama.cpp",
        "lmstudio" => "LM Studio",
        "zai" | "zhipu" | "zhipuai" => "Z.ai",
        "kimi" => "Kimi",
        "moonshot" | "moonshotai" => "Moonshot AI",
        "deepseek" => "DeepSeek",
        "groq" => "Groq",
        "xai" => "xAI",
        "grok" => "Grok",
        "minimax" => "MiniMax",
        "qwen" => "Qwen",
        "poolside" => "Poolside",
        "hyper" | "charmhyper" => "Charm Hyper",
        "openrouter" => "OpenRouter",
        "opencode" => "OpenCode",
        "xiaomi" | "mimo" | "xiaomimimo" => "Xiaomi MiMo",
        "meta" => "Meta",
        "metaai" => "Meta AI",
        "aihubmix" => "AIHubMix",
        "siliconflow" => "SiliconFlow",
        "cherryin" => "CherryIN",
        "cherryai" => "CherryAI",
        "commandcode" => "Command Code",
        "perplexity" => "Perplexity",
        "cohere" => "Cohere",
        "together" => "Together AI",
        "fireworks" => "Fireworks AI",
        _ => return None,
    })
}

/// The display name an endpoint's host belongs to, for the well-known
/// provider hosts. A local host naming its server (`ollama.home.lan`)
/// counts; an unrelated gateway host does not.
fn host_display_name(endpoint: &str) -> Option<&'static str> {
    let rest = endpoint.split_once("://").map(|(_, rest)| rest)?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;
    let host = hostport
        .rsplit_once(':')
        .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
        .map(|(host, _)| host)
        .unwrap_or(hostport)
        .to_ascii_lowercase();
    if host.contains("ollama") {
        return Some("Ollama");
    }
    if (host == "localhost" || host == "127.0.0.1") && endpoint.contains(":1234") {
        return Some("LM Studio");
    }
    Some(match host.as_str() {
        "api.openai.com" => "OpenAI",
        "api.anthropic.com" => "Anthropic",
        "generativelanguage.googleapis.com" => "Google Gemini",
        "api.githubcopilot.com" => "GitHub Copilot",
        "api.mistral.ai" => "Mistral",
        "api.deepseek.com" => "DeepSeek",
        "api.groq.com" => "Groq",
        "api.x.ai" => "xAI",
        "api.z.ai" => "Z.ai",
        "api.moonshot.ai" => "Moonshot AI",
        "api.inceptionlabs.ai" => "Inception",
        "llm.onerouter.pro" => "Infron",
        "api.cline.bot" => "Cline",
        "api.commandcode.ai" => "Command Code",
        "open.cherryin.net" => "CherryIN",
        "api.siliconflow.com" | "api.siliconflow.cn" => "SiliconFlow",
        "api.together.ai" => "Together AI",
        "api.meta.ai" => "Meta AI",
        "www.codebuff.com" => "Freebuff",
        "opencode.ai" => "OpenCode",
        "api.augureai.ca" => "Augure",
        _ if host == "openrouter.ai" || host.ends_with(".openrouter.ai") => "OpenRouter",
        _ if host.contains("minimax") => "MiniMax",
        _ if host.ends_with("xiaomimimo.com") => "Xiaomi MiMo",
        _ if host == "aihubmix.com" => "AIHubMix",
        _ => return None,
    })
}

/// Known ids embedded in a longer single-token declared id
/// (`zai-coding-plan`, `ollama.home.lan`), longest first so the most
/// specific name wins. Short ids are left out: too many unrelated names
/// contain them by accident.
const EMBEDDED_IDS: &[&str] = &[
    "githubcopilot",
    "googlegemini",
    "xiaomimimo",
    "openrouter",
    "anthropic",
    "deepseek",
    "llamacpp",
    "lmstudio",
    "moonshotai",
    "perplexity",
    "aihubmix",
    "poolside",
    "minimax",
    "mistral",
    "ollama",
    "openai",
    "vertexai",
    "copilot",
    "gemini",
    "google",
    "moonshot",
    "xiaomi",
    "zhipuai",
    "fireworks",
    "together",
    "cohere",
    "zhipu",
    "zai",
];

/// Title-case an id-like declared name (`cherry-gateway` → `Cherry Gateway`)
/// so custom providers read with the same capitalisation as named ones.
/// Names that are not id-like — a proper name with spaces, a camelCase
/// label — are kept exactly as declared.
fn title_case_id(name: &str) -> String {
    if !name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return name.to_string();
    }
    let titled: Vec<String> = name
        .split(['-', '_', '.'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    if titled.is_empty() {
        name.to_string()
    } else {
        titled.join(" ")
    }
}

/// The display name for a declaration: the canonical spelling for a known
/// provider, its endpoint host's name for an id-like declared name, an
/// embedded known id, else the declared name title-cased when it is
/// id-like. A multi-word proper name (`Z.ai GLM Coding Plan`) is kept as
/// declared — it is already a display name, and the snippet beside it
/// shows the raw file text either way.
fn display_name(name: &str, endpoint: Option<&str>) -> String {
    let clean = name.trim();
    let squashed = squash(clean);
    if let Some(canonical) = canonical_display_name(&squashed) {
        return canonical.to_string();
    }
    if !clean.contains(char::is_whitespace) {
        if let Some(ep) = endpoint {
            if let Some(canonical) = host_display_name(ep) {
                return canonical.to_string();
            }
        }
        for needle in EMBEDDED_IDS {
            if squashed.contains(needle) {
                if let Some(canonical) = canonical_display_name(needle) {
                    return canonical.to_string();
                }
            }
        }
        // A bare hostname names an endpoint-type connection (`api.example.com`
        // from Nod's compatible providers): kept as written rather than
        // title-cased into words.
        if clean.contains('.') && clean.chars().all(|c| c.is_ascii_alphabetic() || c == '.') {
            return clean.to_string();
        }
        return title_case_id(clean);
    }
    clean.to_string()
}

#[allow(clippy::too_many_arguments)]
fn plain_decl(
    agent: &str,
    name: String,
    endpoint: Option<String>,
    auth: ProviderAuth,
    auth_ref: Option<String>,
    models: Vec<String>,
    active: bool,
    source: Provenance,
    redacted: Vec<String>,
    snippet: String,
) -> Raw {
    let name = display_name(&name, endpoint.as_deref());
    Raw {
        inline_secret: None,
        decl: ProviderDeclaration {
            agent: agent.to_string(),
            name,
            endpoint,
            auth,
            auth_ref,
            models,
            active,
            configured: true,
            from_database: false,
            source,
            redacted,
            snippet,
        },
    }
}

fn str_field<'a>(obj: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| obj.get(*key).and_then(Value::as_str))
}

fn model_names(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Object(map)) => map.keys().cloned().collect(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| {
                item.as_str().map(str::to_string).or_else(|| {
                    str_field(item.as_object()?, &["id", "name", "modelId", "model"])
                        .map(str::to_string)
                })
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The `type` each entry of an auth store declares, by provider id. Values —
/// keys, tokens, refresh grants — are never read into output.
fn auth_store_types(path: Option<&std::path::Path>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(path) = path else { return out };
    let Ok(text) = fs::read_to_string(path) else {
        return out;
    };
    let Ok(Value::Object(map)) = jsonc::parse_jsonc(&text) else {
        return out;
    };
    for (id, entry) in &map {
        let kind = entry
            .as_object()
            .and_then(|obj| obj.get("type").and_then(Value::as_str))
            .unwrap_or("");
        out.insert(id.clone(), kind.to_string());
    }
    out
}

fn read_source(
    format: ProviderFormat,
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    match format {
        ProviderFormat::CodexToml => read_codex(agent, raw, path, display, auth_path),
        ProviderFormat::VibeToml => read_vibe(agent, raw, path, display),
        ProviderFormat::OpenCodeJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            let auth = auth_store_types(auth_path);
            read_opencode_map(agent, &doc, raw, path, display, &auth, auth_path)
        }
        ProviderFormat::MinimaxYaml => {
            let doc: Value =
                serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
            read_opencode_map(agent, &doc, raw, path, display, &BTreeMap::new(), None)
        }
        ProviderFormat::ZedJsonc => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            read_zed(agent, &doc, raw, path, display)
        }
        ProviderFormat::ClaudeSettings => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_claude_settings(agent, &doc, raw, path, display))
        }
        ProviderFormat::ClaudeOAuth => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_claude_oauth(agent, &doc, raw, path, display))
        }
        ProviderFormat::GeminiSettings => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_gemini(agent, &doc, raw, path, display))
        }
        ProviderFormat::GooseYaml => {
            let doc: Value =
                serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
            read_goose(agent, &doc, raw, path, display)
        }
        ProviderFormat::PiModels => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            read_pi(agent, &doc, raw, path, display, auth_path)
        }
        ProviderFormat::KimiJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            read_kimi(agent, &doc, raw, path, display)
        }
        ProviderFormat::HermesYaml => {
            let doc: Value =
                serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
            read_hermes(agent, &doc, raw, path, display)
        }
        ProviderFormat::PiYaml => {
            let doc: Value =
                serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
            read_pi(agent, &doc, raw, path, display, None)
        }
        ProviderFormat::ArrayProviders => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            read_array_providers(agent, &doc, raw, path, display)
        }
        ProviderFormat::FactoryJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            read_factory(agent, &doc, raw, path, display)
        }
        ProviderFormat::ContinueYaml => {
            let doc: Value =
                serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
            read_continue(agent, &doc, raw, path, display)
        }
        ProviderFormat::VsCodeJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            read_vscode(agent, &doc, raw, path, display)
        }
        ProviderFormat::AiderYaml => {
            let doc: Value =
                serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
            Ok(read_aider(agent, &doc, raw, path, display))
        }
        ProviderFormat::OpenHandsJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_openhands(agent, &doc, raw, path, display))
        }
        ProviderFormat::IflowJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_iflow(agent, &doc, raw, path, display))
        }
        ProviderFormat::PoolsideYaml => {
            let doc: Value =
                serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
            Ok(read_poolside(agent, &doc, raw, path, display))
        }
        ProviderFormat::KiroJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_kiro(agent, &doc, raw, path, display))
        }
        ProviderFormat::AntigravityJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_antigravity(agent, &doc, raw, path, display))
        }
        ProviderFormat::ZcodeJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            read_zcode(agent, &doc, raw, path, display)
        }
        ProviderFormat::JunieJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_junie(agent, &doc, raw, path, display))
        }
        ProviderFormat::DshYaml => {
            let doc: Value =
                serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
            read_dsh(agent, &doc, raw, path, display)
        }
        ProviderFormat::ImplicitAuth => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_implicit_auth(agent, &doc, raw, path, display))
        }
        ProviderFormat::FreebuffJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_freebuff(agent, &doc, raw, path, display))
        }
        ProviderFormat::OllamaJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_ollama(agent, &doc, raw, path, display))
        }
        ProviderFormat::CommandCodeJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_commandcode(agent, &doc, raw, path, display, auth_path))
        }
        ProviderFormat::ManagedJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_managed(agent, &doc, raw, path, display))
        }
        ProviderFormat::ManagedYaml => {
            let doc: Value =
                serde_yaml_ng::from_str(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
            Ok(read_managed(agent, &doc, raw, path, display))
        }
        ProviderFormat::OpenWorkerJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_openworker(agent, &doc, raw, path, display))
        }
        ProviderFormat::WarpToml => read_warp(agent, raw, path, display),
        ProviderFormat::FreebuffByokJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            read_freebuff_byok(agent, &doc, raw, path, display)
        }
        ProviderFormat::MuseJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            Ok(read_muse(agent, &doc, path, display))
        }
        ProviderFormat::CrushJson => {
            let doc = jsonc::parse_jsonc(raw).map_err(ReadErr::Parse)?;
            read_crush_json(agent, &doc, raw, path, display)
        }
        // Database formats are handled in `read_all` before any text is read.
        ProviderFormat::CherryDb
        | ProviderFormat::ClineDb
        | ProviderFormat::CursorDb
        | ProviderFormat::CrushDb
        | ProviderFormat::UnslothDb
        | ProviderFormat::RooDb
        | ProviderFormat::TraeDb
        | ProviderFormat::QoderDb
        | ProviderFormat::NodDb => Ok(Vec::new()),
    }
}

// ---------------------------------------------------------------------------
// Codex-style TOML (Codex, Augure CLI)
// ---------------------------------------------------------------------------

fn toml_str(table: &dyn toml_edit::TableLike, key: &str) -> Option<String> {
    table
        .get(key)
        .and_then(|item| item.as_str())
        .map(str::to_string)
}

fn read_codex(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    let doc: toml_edit::ImDocument<&str> =
        toml_edit::ImDocument::parse(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
    // What the sign-in store holds, by presence only.
    let mut store_oauth = false;
    let mut store_key = false;
    if let Some(auth) = auth_path {
        if let Ok(text) = fs::read_to_string(auth) {
            if let Ok(Value::Object(map)) = jsonc::parse_jsonc(&text) {
                store_oauth = map
                    .get("tokens")
                    .and_then(Value::as_object)
                    .is_some_and(|tokens| !tokens.is_empty());
                store_key = map
                    .get("OPENAI_API_KEY")
                    .and_then(Value::as_str)
                    .is_some_and(|key| !key.is_empty());
            }
        }
    }
    let selected = doc
        .get("model_provider")
        .and_then(|item| item.as_str())
        .map(str::to_string);
    let top_model = doc
        .get("model")
        .and_then(|item| item.as_str())
        .map(str::to_string);

    let mut out: Vec<Raw> = Vec::new();
    let mut saw_openai = false;
    if let Some(providers) = doc
        .get("model_providers")
        .and_then(|item| item.as_table_like())
    {
        for (id, item) in providers.iter() {
            let Some(table) = item.as_table_like() else {
                return Err(ReadErr::Shape(format!(
                    "model_providers.{id} is not a table"
                )));
            };
            saw_openai = saw_openai || id == "openai";
            let name = toml_str(table, "name").unwrap_or_else(|| id.to_string());
            let declared = toml_str(table, "base_url").or_else(|| toml_str(table, "baseUrl"));
            let endpoint = endpoint_for(&name, declared.as_deref())
                .or_else(|| endpoint_for(id, declared.as_deref()));
            let env_key = toml_str(table, "env_key");
            let has_command_auth = table
                .get("auth")
                .and_then(|auth| auth.as_table_like())
                .and_then(|auth| toml_str(auth, "command"))
                .is_some()
                || table.get("auth").and_then(|auth| auth.as_str()).is_some();
            let requires = table
                .get("requires_openai_auth")
                .and_then(|item| item.as_bool())
                .unwrap_or(false);
            let (auth, auth_ref) = if let Some(env_key) = &env_key {
                (ProviderAuth::EnvKey, Some(env_key.clone()))
            } else if has_command_auth {
                (ProviderAuth::Command, None)
            } else if requires {
                if store_oauth {
                    (ProviderAuth::Oauth, None)
                } else if store_key {
                    (ProviderAuth::ApiKey, None)
                } else {
                    (ProviderAuth::Unknown, None)
                }
            } else {
                (ProviderAuth::Unknown, None)
            };
            let active = selected.as_deref() == Some(id);
            let models = if active {
                top_model.iter().cloned().collect()
            } else {
                Vec::new()
            };
            let needle = declared.as_deref().unwrap_or("");
            let (snippet, line) = snippet_at(raw, &[needle, &format!("[model_providers.{id}]")]);
            out.push(plain_decl(
                agent,
                name,
                endpoint,
                auth,
                auth_ref,
                models,
                active,
                provenance(display, path, line),
                Vec::new(),
                snippet,
            ));
        }
    }

    // `[providers.<id>]` maps (Jan, Jcode, Open Interpreter) and
    // `[model.<id>]` tables (Grok Build) spell the same declaration under
    // other table names; `[provider] default_provider` (Jcode) and
    // `[model] {provider, name, baseUrl}` (Smallcode) select within them.
    let mut toml_selected = selected.clone();
    if let Some(provider) = doc.get("provider").and_then(|item| item.as_table_like()) {
        if toml_selected.is_none() {
            toml_selected = toml_str(provider, "default_provider");
        }
    }
    if let Some(providers) = doc.get("providers").and_then(|item| item.as_table_like()) {
        for (id, item) in providers.iter() {
            let Some(table) = item.as_table_like() else {
                continue;
            };
            let name = toml_str(table, "name").unwrap_or_else(|| id.to_string());
            let declared = toml_str(table, "base_url")
                .or_else(|| toml_str(table, "baseUrl"))
                .or_else(|| toml_str(table, "url"))
                .or_else(|| toml_str(table, "api_base"));
            let endpoint = endpoint_for(&name, declared.as_deref())
                .or_else(|| endpoint_for(id, declared.as_deref()));
            let env_key = toml_str(table, "env_key")
                .or_else(|| toml_str(table, "api_key_env"))
                .or_else(|| toml_str(table, "api_key_env_var"));
            let mut redacted: Vec<String> = Vec::new();
            let mut inline_secret: Option<String> = None;
            let (auth, auth_ref) = if let Some(env_key) = env_key {
                (ProviderAuth::EnvKey, Some(env_key))
            } else if let Some(key) =
                toml_str(table, "api_key").or_else(|| toml_str(table, "apiKey"))
            {
                let (auth, auth_ref, inline) = classify_credential(&key);
                if inline {
                    redacted.push("api_key".to_string());
                    inline_secret = Some("api_key".to_string());
                }
                (auth, auth_ref)
            } else {
                (ProviderAuth::Unknown, None)
            };
            let mut models: Vec<String> = Vec::new();
            if let Some(list) = table.get("models").and_then(|item| item.as_array()) {
                for entry in list.iter() {
                    if let Some(model) = entry.as_str() {
                        models.push(model.to_string());
                    } else if let Some(entry_table) = entry.as_inline_table() {
                        let entry_table: &dyn toml_edit::TableLike = entry_table;
                        if let Some(model) = toml_str(entry_table, "id")
                            .or_else(|| toml_str(entry_table, "name"))
                            .or_else(|| toml_str(entry_table, "model"))
                        {
                            models.push(model);
                        }
                    }
                }
            }
            if let Some(model) = toml_str(table, "default_model") {
                if !models.contains(&model) {
                    models.push(model);
                }
            }
            let active = toml_selected.as_deref() == Some(id);
            let (snippet, line) = snippet_at(
                raw,
                &[
                    declared.as_deref().unwrap_or(""),
                    &format!("[providers.{id}]"),
                ],
            );
            let mut decl = plain_decl(
                agent,
                name,
                endpoint,
                auth,
                auth_ref,
                models,
                active,
                provenance(display, path, line),
                redacted,
                snippet,
            );
            decl.inline_secret = inline_secret;
            out.push(decl);
        }
    }
    if let Some(model_item) = doc.get("model").and_then(|item| item.as_table_like()) {
        if model_item.get("provider").is_some()
            || model_item.get("baseUrl").is_some()
            || model_item.get("base_url").is_some()
        {
            // Smallcode's single `[model] {provider, name, baseUrl}`.
            let name = toml_str(model_item, "provider").unwrap_or_else(|| "model".to_string());
            let declared =
                toml_str(model_item, "baseUrl").or_else(|| toml_str(model_item, "base_url"));
            let endpoint = endpoint_for(&name, declared.as_deref());
            let models = toml_str(model_item, "name").into_iter().collect();
            let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), "baseUrl"]);
            out.push(plain_decl(
                agent,
                name,
                endpoint,
                ProviderAuth::Unknown,
                None,
                models,
                true,
                provenance(display, path, line),
                Vec::new(),
                snippet,
            ));
        } else {
            // Grok Build's `[model.<id>]` tables.
            for (id, item) in model_item.iter() {
                let Some(table) = item.as_table_like() else {
                    continue;
                };
                let declared = toml_str(table, "base_url").or_else(|| toml_str(table, "baseUrl"));
                if declared.is_none() && table.get("model").is_none() {
                    continue;
                }
                let endpoint = endpoint_for(id, declared.as_deref());
                let env_key = toml_str(table, "env_key").or_else(|| toml_str(table, "api_key_env"));
                let mut redacted: Vec<String> = Vec::new();
                let mut inline_secret: Option<String> = None;
                let (auth, auth_ref) = if let Some(env_key) = env_key {
                    (ProviderAuth::EnvKey, Some(env_key))
                } else if let Some(key) = toml_str(table, "api_key") {
                    let (auth, auth_ref, inline) = classify_credential(&key);
                    if inline {
                        redacted.push("api_key".to_string());
                        inline_secret = Some("api_key".to_string());
                    }
                    (auth, auth_ref)
                } else {
                    (ProviderAuth::Unknown, None)
                };
                let models = toml_str(table, "model").into_iter().collect();
                let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), id]);
                let mut decl = plain_decl(
                    agent,
                    id.to_string(),
                    endpoint,
                    auth,
                    auth_ref,
                    models,
                    false,
                    provenance(display, path, line),
                    redacted,
                    snippet,
                );
                decl.inline_secret = inline_secret;
                out.push(decl);
            }
        }
    }

    // The built-in OpenAI provider needs no table: with a sign-in or a key in
    // the auth store, and no other provider selected, it is configured.
    if agent == "codex" && !saw_openai && (store_oauth || store_key) {
        let active = selected.is_none() || selected.as_deref() == Some("openai");
        let (snippet, line) = snippet_at(raw, &["model_provider", "model ="]);
        out.push(plain_decl(
            agent,
            "openai".to_string(),
            canonical_endpoint("openai").map(str::to_string),
            if store_oauth {
                ProviderAuth::Oauth
            } else {
                ProviderAuth::ApiKey
            },
            None,
            if active {
                top_model.iter().cloned().collect()
            } else {
                Vec::new()
            },
            active,
            provenance(display, path, line),
            Vec::new(),
            snippet,
        ));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// OpenCode-style provider map (OpenCode, Kilo, MiMoCode, MiniMax Code)
// ---------------------------------------------------------------------------

fn read_opencode_map(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_types: &BTreeMap<String, String>,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    let Some(root) = doc.as_object() else {
        return Err(ReadErr::Shape("the document is not a mapping".into()));
    };
    let mut out: Vec<Raw> = Vec::new();
    let selected = root.get("model").and_then(Value::as_str);
    let (active_id, active_model) = match selected {
        Some(value) => match value.split_once('/') {
            Some((id, model)) => (Some(id.to_string()), Some(model.to_string())),
            None => (None, None),
        },
        None => (None, None),
    };

    if let Some(providers_value) = root.get("provider").or_else(|| root.get("providers")) {
        let Some(providers) = providers_value.as_object() else {
            return Err(ReadErr::Shape(
                "`provider` is not a mapping of providers".into(),
            ));
        };
        for (id, entry) in providers {
            let Some(obj) = entry.as_object() else {
                return Err(ReadErr::Shape(format!("provider.{id} is not a mapping")));
            };
            let name = str_field(obj, &["name"]).unwrap_or(id).to_string();
            let options = obj.get("options").and_then(Value::as_object);
            let declared = options
                .and_then(|options| str_field(options, &["baseURL", "baseUrl", "api_base", "url"]))
                .map(str::to_string)
                .or_else(|| {
                    str_field(obj, &["baseURL", "baseUrl", "api_base"]).map(str::to_string)
                });
            let endpoint = endpoint_for(&name, declared.as_deref())
                .or_else(|| endpoint_for(id, declared.as_deref()));
            let mut redacted: Vec<String> = Vec::new();
            let mut inline_secret: Option<String> = None;
            let key_value = options
                .and_then(|options| options.get("apiKey").or_else(|| options.get("api_key")))
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| str_field(obj, &["apiKey", "api_key"]).map(str::to_string));
            let (auth, auth_ref) = match &key_value {
                Some(value) => {
                    let (auth, auth_ref, inline) = classify_credential(value);
                    if inline {
                        redacted.push("apiKey".to_string());
                        inline_secret = Some("apiKey".to_string());
                    }
                    (auth, auth_ref)
                }
                None => match auth_types.get(id).map(String::as_str) {
                    Some("oauth") => (ProviderAuth::Oauth, None),
                    Some("api") => (ProviderAuth::ApiKey, None),
                    _ => (ProviderAuth::Unknown, None),
                },
            };
            let provider_models = model_names(obj.get("models"));
            let active = active_id.as_deref() == Some(id.as_str());
            let mut models = provider_models;
            if active {
                if let Some(model) = &active_model {
                    if !models.contains(model) {
                        models.push(model.clone());
                    }
                }
            }
            let (snippet, line) = snippet_at(
                raw,
                &[declared.as_deref().unwrap_or(""), &format!("\"{id}\"")],
            );
            let mut decl = plain_decl(
                agent,
                name,
                endpoint,
                auth,
                auth_ref,
                models,
                active,
                provenance(display, path, line),
                redacted,
                snippet,
            );
            decl.inline_secret = inline_secret;
            out.push(decl);
        }
    }

    // Built-in providers signed in through the auth store but with no entry
    // in the config file: the sign-in is the configuration. The declaration
    // lives in the auth store, not the config, so its provenance and snippet
    // come from there — never from a `model` line of the config, which would
    // point at an unrelated block.
    for (id, kind) in auth_types {
        // Compare squashed ids: a provider declared in the config map keeps
        // its entry there even when the auth store also holds its key.
        if out
            .iter()
            .any(|raw_decl| squash(&raw_decl.decl.name) == squash(id))
        {
            continue;
        }
        let active = active_id.as_deref() == Some(id.as_str());
        let (auth_display, auth_file) = match auth_path {
            Some(auth_path) => (crate::paths::display(auth_path), auth_path),
            None => (display.to_string(), path),
        };
        let (snippet, line) = match auth_path {
            Some(auth_path) => auth_entry_snippet(auth_path, id),
            None => (String::new(), None),
        };
        // No config entry means the provider is not selectable until it is
        // declared; the credential alone is not configuration. It is also
        // never the active default — an unconfigured provider cannot be the
        // selected model.
        let mut decl = plain_decl(
            agent,
            id.clone(),
            canonical_endpoint(id).map(str::to_string),
            if kind == "oauth" {
                ProviderAuth::Oauth
            } else {
                ProviderAuth::ApiKey
            },
            None,
            active
                .then(|| active_model.clone())
                .flatten()
                .into_iter()
                .collect(),
            active,
            provenance(&auth_display, auth_file, line),
            Vec::new(),
            snippet,
        );
        decl.decl.configured = false;
        decl.decl.active = false;
        out.push(decl);
    }
    Ok(out)
}

/// The auth-store entry for one provider, as a snippet: every string value
/// replaced by the redaction marker. Presence and type are configuration;
/// values are never carried.
fn auth_entry_snippet(auth_path: &std::path::Path, id: &str) -> (String, Option<u32>) {
    let Ok(text) = fs::read_to_string(auth_path) else {
        return (String::new(), None);
    };
    let line = text
        .lines()
        .position(|line| line.contains(id))
        .map(|index| index as u32 + 1);
    let Ok(Value::Object(map)) = jsonc::parse_jsonc(&text) else {
        return (String::new(), line);
    };
    let Some(entry) = map.get(id) else {
        return (String::new(), line);
    };
    let snippet = serde_json::to_string_pretty(&redact_value(entry)).unwrap_or_default();
    (snippet, line)
}

/// Every string value becomes the redaction marker, except the `type` label,
/// which is classification, not a credential. Structure and scalars survive,
/// so the snippet still reads as the entry it came from.
fn redact_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), redact_entry_value(k, v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(redact_value).collect()),
        Value::String(_) => Value::String(secrets::REDACTED.to_string()),
        other => other.clone(),
    }
}

fn redact_entry_value(key: &str, value: &Value) -> Value {
    if key == "type" {
        value.clone()
    } else {
        redact_value(value)
    }
}

// ---------------------------------------------------------------------------
// Mistral Vibe TOML
// ---------------------------------------------------------------------------

fn read_vibe(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let doc: toml_edit::ImDocument<&str> =
        toml_edit::ImDocument::parse(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
    let mut models_by_provider: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut active_provider: Option<String> = None;
    let active_model = doc
        .get("active_model")
        .and_then(|item| item.as_str())
        .map(str::to_string);
    if let Some(models) = doc.get("models").and_then(|item| item.as_array_of_tables()) {
        for table in models.iter() {
            let Some(provider) = toml_str(table, "provider") else {
                continue;
            };
            let Some(name) = toml_str(table, "name") else {
                continue;
            };
            if active_model.as_deref() == Some(name.as_str()) {
                active_provider = Some(provider.clone());
            }
            models_by_provider.entry(provider).or_default().push(name);
        }
    }

    let mut out: Vec<Raw> = Vec::new();
    let Some(providers) = doc
        .get("providers")
        .and_then(|item| item.as_array_of_tables())
    else {
        return Ok(out);
    };
    // Forge selects by `[session] provider_id`; Vibe by `active_model`.
    let session_provider = doc
        .get("session")
        .and_then(|item| item.as_table_like())
        .and_then(|session| toml_str(session, "provider_id"));
    for table in providers.iter() {
        let Some(name) = toml_str(table, "name").or_else(|| toml_str(table, "id")) else {
            continue;
        };
        let declared = toml_str(table, "api_base")
            .or_else(|| toml_str(table, "base_url"))
            .or_else(|| toml_str(table, "url"));
        let endpoint = endpoint_for(&name, declared.as_deref());
        let env_var = toml_str(table, "api_key_env_var")
            .or_else(|| toml_str(table, "api_key_env"))
            .or_else(|| toml_str(table, "api_key_var"))
            .filter(|value| !value.is_empty());
        let mut redacted: Vec<String> = Vec::new();
        let mut inline_secret: Option<String> = None;
        let (auth, auth_ref) = match &env_var {
            Some(var) => (ProviderAuth::EnvKey, Some(var.clone())),
            None => match toml_str(table, "api_key") {
                Some(key) => {
                    let (auth, auth_ref, inline) = classify_credential(&key);
                    if inline {
                        redacted.push("api_key".to_string());
                        inline_secret = Some("api_key".to_string());
                    }
                    (auth, auth_ref)
                }
                None => match &endpoint {
                    Some(endpoint) if is_loopback(endpoint) => (ProviderAuth::None, None),
                    _ => (ProviderAuth::Unknown, None),
                },
            },
        };
        let active = active_provider.as_deref() == Some(name.as_str())
            || session_provider.as_deref() == Some(name.as_str());
        let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), &name]);
        let mut provider_models = models_by_provider.get(&name).cloned().unwrap_or_default();
        if let Some(list) = table.get("models").and_then(|item| item.as_array()) {
            for entry in list.iter() {
                if let Some(model) = entry.as_str() {
                    if !provider_models.contains(&model.to_string()) {
                        provider_models.push(model.to_string());
                    }
                }
            }
        }
        if let Some(model) = toml_str(table, "default_model") {
            if !provider_models.contains(&model) {
                provider_models.push(model);
            }
        }
        let mut decl = plain_decl(
            agent,
            name,
            endpoint,
            auth,
            auth_ref,
            provider_models,
            active,
            provenance(display, path, line),
            redacted,
            snippet,
        );
        decl.inline_secret = inline_secret;
        out.push(decl);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Zed settings JSONC
// ---------------------------------------------------------------------------

fn read_zed(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let mut out: Vec<Raw> = Vec::new();
    let Some(models) = doc.get("language_models").and_then(Value::as_object) else {
        return Ok(out);
    };
    let active_provider = doc
        .get("agent")
        .and_then(|agent| agent.get("default_model"))
        .and_then(|model| model.get("provider"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let push_decl = |out: &mut Vec<Raw>, name: &str, obj: &Map<String, Value>| {
        let declared = str_field(obj, &["api_url", "apiUrl", "base_url"]);
        let Some(declared) = declared else { return };
        let endpoint = endpoint_for(name, Some(declared));
        let (snippet, line) = snippet_at(raw, &[declared, name]);
        out.push(plain_decl(
            agent,
            name.to_string(),
            endpoint.clone(),
            match &endpoint {
                Some(endpoint) if is_loopback(endpoint) => ProviderAuth::None,
                _ => ProviderAuth::Unknown,
            },
            None,
            model_names(obj.get("available_models")),
            active_provider.as_deref() == Some(name),
            provenance(display, path, line),
            Vec::new(),
            snippet,
        ));
    };

    for (kind, value) in models {
        let Some(obj) = value.as_object() else {
            return Err(ReadErr::Shape(format!(
                "language_models.{kind} is not a mapping"
            )));
        };
        match kind.as_str() {
            "openai_compatible" => {
                for (name, entry) in obj {
                    let Some(entry) = entry.as_object() else {
                        return Err(ReadErr::Shape(format!(
                            "language_models.openai_compatible.{name} is not a mapping"
                        )));
                    };
                    push_decl(&mut out, name, entry);
                }
            }
            // A built-in provider counts only when it declares its own
            // endpoint; otherwise Zed's default applies and nothing locally
            // distinguishes "configured" from "available".
            _ => push_decl(&mut out, kind, obj),
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Claude Code
// ---------------------------------------------------------------------------

fn read_claude_settings(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let Some(env) = doc.get("env").and_then(Value::as_object) else {
        return Vec::new();
    };
    let base = env.get("ANTHROPIC_BASE_URL").and_then(Value::as_str);
    let credential = ["ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_API_KEY"]
        .iter()
        .find_map(|key| env.get(*key).and_then(Value::as_str))
        .filter(|value| !value.is_empty());
    let bedrock = env
        .get("CLAUDE_CODE_USE_BEDROCK")
        .and_then(Value::as_str)
        .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
    if base.is_none() && credential.is_none() && !bedrock {
        return Vec::new();
    }
    let model = doc.get("model").and_then(Value::as_str).map(str::to_string);
    let (name, endpoint) = if bedrock && base.is_none() {
        ("amazon-bedrock".to_string(), None)
    } else {
        ("anthropic".to_string(), endpoint_for("anthropic", base))
    };
    let mut redacted: Vec<String> = Vec::new();
    let mut inline_secret: Option<String> = None;
    let (auth, auth_ref) = match credential {
        Some(value) => {
            let (auth, auth_ref, inline) = classify_credential(value);
            if inline {
                redacted.push("env".to_string());
                inline_secret = Some("env".to_string());
            }
            (auth, auth_ref)
        }
        None => (ProviderAuth::Unknown, None),
    };
    let (snippet, line) = snippet_at(raw, &[base.unwrap_or(""), "ANTHROPIC"]);
    let mut decl = plain_decl(
        agent,
        name,
        endpoint,
        auth,
        auth_ref,
        model.into_iter().collect(),
        true,
        provenance(display, path, line),
        redacted,
        snippet,
    );
    decl.inline_secret = inline_secret;
    vec![decl]
}

fn read_claude_oauth(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    // Claude Code's provider is always Anthropic. The sign-in may live in
    // the OS keychain rather than this file, so a configured home file
    // with no account block still declares the provider — with its auth
    // unstated instead of invented.
    if doc.get("oauthAccount").is_none() {
        let Some(map) = doc.as_object().filter(|map| !map.is_empty()) else {
            return Vec::new();
        };
        let _ = map;
        let snippet = raw.lines().take(2).collect::<Vec<_>>().join("\n");
        return vec![plain_decl(
            agent,
            "anthropic".to_string(),
            canonical_endpoint("anthropic").map(str::to_string),
            ProviderAuth::Unknown,
            None,
            Vec::new(),
            false,
            provenance(display, path, Some(1)),
            Vec::new(),
            secrets::redact_text(&snippet),
        )];
    }
    // The snippet is the key line alone: the account object that follows
    // holds the user's email address, which a provider row never needs.
    let line_text = raw
        .lines()
        .find(|line| line.contains("oauthAccount"))
        .unwrap_or("");
    let snippet = line_text.trim_end_matches(['{', ',']).trim().to_string();
    let line = raw
        .lines()
        .position(|line| line.contains("oauthAccount"))
        .map(|index| index as u32 + 1);
    vec![plain_decl(
        agent,
        "anthropic".to_string(),
        canonical_endpoint("anthropic").map(str::to_string),
        ProviderAuth::Oauth,
        None,
        Vec::new(),
        false,
        provenance(display, path, line),
        Vec::new(),
        secrets::redact_text(&snippet),
    )]
}

// ---------------------------------------------------------------------------
// Gemini-family settings
// ---------------------------------------------------------------------------

fn read_gemini(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let selected = doc
        .get("security")
        .and_then(|security| security.get("auth"))
        .and_then(|auth| auth.get("selectedType"))
        .and_then(Value::as_str);
    let model = doc
        .get("model")
        .and_then(|model| model.get("name"))
        .and_then(Value::as_str)
        .map(str::to_string);
    // Qwen Code declares custom endpoints per family:
    // `modelProviders.<openai|anthropic|gemini>[{id, name, baseUrl, envKey}]`.
    if let Some(families) = doc.get("modelProviders").and_then(Value::as_object) {
        let mut out: Vec<Raw> = Vec::new();
        for (family, entries) in families {
            let Some(entries) = entries.as_array() else {
                continue;
            };
            for entry in entries {
                let Some(obj) = entry.as_object() else {
                    continue;
                };
                let id = str_field(obj, &["id", "name"]).unwrap_or(family.as_str());
                let name = str_field(obj, &["name", "id"]).unwrap_or(family.as_str());
                let declared = str_field(obj, &["baseUrl", "base_url", "apiUrl"]);
                let endpoint =
                    endpoint_for(name, declared).or_else(|| endpoint_for(family, declared));
                let env_key = str_field(obj, &["envKey", "env_key"]);
                let (snippet, line) = snippet_at(raw, &[declared.unwrap_or(""), id]);
                out.push(plain_decl(
                    agent,
                    name.to_string(),
                    endpoint,
                    match env_key {
                        Some(_) => ProviderAuth::EnvKey,
                        None => ProviderAuth::Unknown,
                    },
                    env_key.map(str::to_string),
                    model.iter().filter(|m| m.as_str() == id).cloned().collect(),
                    model.as_deref() == Some(id),
                    provenance(display, path, line),
                    Vec::new(),
                    snippet,
                ));
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    let (snippet, line) = snippet_at(raw, &["selectedType"]);
    let make = |name: &str, endpoint: Option<String>, auth: ProviderAuth| {
        plain_decl(
            agent,
            name.to_string(),
            endpoint,
            auth,
            None,
            model.iter().cloned().collect(),
            true,
            provenance(display, path, line),
            Vec::new(),
            snippet.clone(),
        )
    };
    match selected {
        Some(kind) if kind.contains("oauth") => {
            vec![make(
                "google",
                canonical_endpoint("google").map(str::to_string),
                ProviderAuth::Oauth,
            )]
        }
        Some(kind) if kind.contains("vertex") => {
            vec![make("vertex-ai", None, ProviderAuth::Unknown)]
        }
        Some(kind) if kind.contains("openai") => vec![make(
            "openai",
            canonical_endpoint("openai").map(str::to_string),
            ProviderAuth::ApiKey,
        )],
        Some(kind) if kind.contains("api-key") || kind.contains("api_key") => {
            vec![make(
                "google",
                canonical_endpoint("google").map(str::to_string),
                ProviderAuth::ApiKey,
            )]
        }
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Goose YAML + custom provider files
// ---------------------------------------------------------------------------

fn read_goose(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let Some(root) = doc.as_object() else {
        return Err(ReadErr::Shape("the document is not a mapping".into()));
    };
    let mut out: Vec<Raw> = Vec::new();

    // Custom providers are their own files beside the config.
    if let Some(dir) = path.parent().map(|dir| dir.join("custom_providers")) {
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut files: Vec<std::path::PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
                .collect();
            files.sort();
            for file in files {
                let Ok(text) = fs::read_to_string(&file) else {
                    continue;
                };
                let Ok(Value::Object(obj)) = jsonc::parse_jsonc(&text) else {
                    continue;
                };
                let Some(name) = str_field(&obj, &["name"]) else {
                    continue;
                };
                let label = str_field(&obj, &["display_name", "name"]).unwrap_or(name);
                let declared = str_field(&obj, &["base_url", "baseUrl", "api_url"]);
                let endpoint =
                    endpoint_for(label, declared).or_else(|| endpoint_for(name, declared));
                let env_var = str_field(&obj, &["api_key_env", "api_key_env_var"])
                    .filter(|value| !value.is_empty());
                let (snippet, line) = snippet_at(&text, &[declared.unwrap_or(""), name]);
                out.push(plain_decl(
                    agent,
                    label.to_string(),
                    endpoint,
                    match env_var {
                        Some(_) => ProviderAuth::EnvKey,
                        None => match declared.and_then(normalize_endpoint) {
                            Some(endpoint) if is_loopback(&endpoint) => ProviderAuth::None,
                            _ => ProviderAuth::Unknown,
                        },
                    },
                    env_var.map(str::to_string),
                    model_names(obj.get("models")),
                    false,
                    provenance(&crate::paths::display(&file), &file, line),
                    Vec::new(),
                    snippet,
                ));
            }
        }
    }

    // `<PROVIDER>_HOST` / `<PROVIDER>_BASE_URL` env-style endpoints.
    let mut hosts: BTreeMap<String, String> = BTreeMap::new();
    for (key, value) in root {
        let Some(value) = value.as_str() else {
            continue;
        };
        for suffix in ["_HOST", "_BASE_URL"] {
            if let Some(prefix) = key.strip_suffix(suffix) {
                if !prefix.is_empty()
                    && prefix
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    hosts.insert(prefix.to_ascii_lowercase(), value.to_string());
                }
            }
        }
    }

    let active_id = root
        .get("GOOSE_PROVIDER")
        .and_then(Value::as_str)
        .map(str::to_string);
    let active_model = root
        .get("GOOSE_MODEL")
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut declared: BTreeMap<String, Option<String>> = BTreeMap::new(); // id -> model
    if let Some(providers) = root.get("providers").and_then(Value::as_object) {
        for (id, entry) in providers {
            let model = entry
                .as_object()
                .and_then(|obj| str_field(obj, &["model"]).map(str::to_string));
            declared.insert(id.clone(), model);
        }
    }
    for id in hosts.keys() {
        declared.entry(id.clone()).or_insert(None);
    }
    if let Some(id) = &active_id {
        declared.entry(id.clone()).or_insert(None);
    }

    for (id, model) in declared {
        let active = active_id.as_deref() == Some(id.as_str());
        // Goose spells the Z.ai env prefix ZHIPU while custom providers
        // carry zai in their id; the alias joins the two spellings.
        let host = hosts.get(&id).or_else(|| {
            if squash(&id).contains("zai") {
                hosts.get("zhipu")
            } else {
                None
            }
        });
        let endpoint = host
            .and_then(|host| normalize_endpoint(host))
            .or_else(|| canonical_endpoint(&id).map(str::to_string));
        let mut models: Vec<String> = model.into_iter().collect();
        if active {
            if let Some(model) = &active_model {
                if !models.contains(model) {
                    models.push(model.clone());
                }
            }
        }
        let (snippet, line) = snippet_at(raw, &[host.map(String::as_str).unwrap_or(""), &id]);
        out.push(plain_decl(
            agent,
            id,
            endpoint.clone(),
            match &endpoint {
                Some(endpoint) if is_loopback(endpoint) => ProviderAuth::None,
                _ => ProviderAuth::Unknown,
            },
            None,
            models,
            active,
            provenance(display, path, line),
            Vec::new(),
            snippet,
        ));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Pi models.json + auth.json
// ---------------------------------------------------------------------------

fn read_pi(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Result<Vec<Raw>, ReadErr> {
    let auth_types = auth_store_types(auth_path);
    let mut selected: Option<String> = None;
    let mut selected_model: Option<String> = None;
    if let Some(dir) = path.parent() {
        let settings = dir.join("settings.json");
        if let Ok(text) = fs::read_to_string(&settings) {
            if let Ok(settings) = jsonc::parse_jsonc(&text) {
                selected = settings
                    .get("defaultProvider")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                selected_model = settings
                    .get("defaultModel")
                    .and_then(Value::as_str)
                    .map(str::to_string);
            }
        }
    }

    let mut out: Vec<Raw> = Vec::new();
    // OpenClaw nests the same map under `models.providers`.
    let providers_map = doc.get("providers").and_then(Value::as_object).or_else(|| {
        doc.get("models")
            .and_then(|models| models.get("providers"))
            .and_then(Value::as_object)
    });
    if let Some(providers) = providers_map {
        for (id, entry) in providers {
            let Some(obj) = entry.as_object() else {
                continue;
            };
            let declared = str_field(obj, &["baseUrl", "base_url", "api_url"]);
            let endpoint = endpoint_for(id, declared);
            let mut redacted: Vec<String> = Vec::new();
            let mut inline_secret: Option<String> = None;
            let (auth, auth_ref) = match obj.get("apiKey") {
                Some(Value::String(value)) => {
                    let (auth, auth_ref, inline) = classify_credential(value);
                    if inline {
                        redacted.push("apiKey".to_string());
                        inline_secret = Some("apiKey".to_string());
                    }
                    (auth, auth_ref)
                }
                // OpenClaw's secret reference: `{source: "env", id: "VAR"}`.
                Some(Value::Object(reference)) => match str_field(reference, &["id", "ref"]) {
                    Some(var) => (ProviderAuth::EnvKey, Some(var.to_string())),
                    None => (ProviderAuth::Unknown, None),
                },
                _ => match auth_types.get(id).map(String::as_str) {
                    Some("oauth") => (ProviderAuth::Oauth, None),
                    Some(_) => (ProviderAuth::ApiKey, None),
                    _ => (ProviderAuth::Unknown, None),
                },
            };
            let active = selected.as_deref() == Some(id.as_str());
            let mut models = model_names(obj.get("models"));
            if active {
                if let Some(model) = &selected_model {
                    if !models.contains(model) {
                        models.push(model.clone());
                    }
                }
            }
            let (snippet, line) = snippet_at(raw, &[declared.unwrap_or(""), id]);
            let mut decl = plain_decl(
                agent,
                id.clone(),
                endpoint,
                auth,
                auth_ref,
                models,
                active,
                provenance(display, path, line),
                redacted,
                snippet,
            );
            decl.inline_secret = inline_secret;
            out.push(decl);
        }
    }

    // Sign-ins with no models.json entry are configured built-ins.
    for (id, kind) in &auth_types {
        if out.iter().any(|r| r.decl.name == *id) {
            continue;
        }
        let active = selected.as_deref() == Some(id.as_str());
        let (snippet, line) = snippet_at(raw, &["providers"]);
        let mut decl = plain_decl(
            agent,
            id.clone(),
            canonical_endpoint(id).map(str::to_string),
            if kind == "oauth" {
                ProviderAuth::Oauth
            } else {
                ProviderAuth::ApiKey
            },
            None,
            active
                .then(|| selected_model.clone())
                .flatten()
                .into_iter()
                .collect(),
            active,
            provenance(display, path, line),
            Vec::new(),
            snippet,
        );
        decl.decl.configured = false;
        decl.decl.active = false;
        out.push(decl);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Kimi config JSON
// ---------------------------------------------------------------------------

fn read_kimi(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let mut models_by_provider: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut active_provider: Option<String> = None;
    let default_model = doc.get("default_model").and_then(Value::as_str);
    if let Some(models) = doc.get("models").and_then(Value::as_object) {
        for (name, entry) in models {
            let Some(provider) = entry
                .as_object()
                .and_then(|obj| str_field(obj, &["provider"]).map(str::to_string))
            else {
                continue;
            };
            if default_model == Some(name.as_str()) {
                active_provider = Some(provider.clone());
            }
            models_by_provider
                .entry(provider)
                .or_default()
                .push(name.clone());
        }
    }

    let mut out: Vec<Raw> = Vec::new();
    let Some(providers) = doc.get("providers").and_then(Value::as_object) else {
        return Ok(out);
    };
    for (id, entry) in providers {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let declared = str_field(obj, &["base_url", "baseUrl", "api_url"]);
        let endpoint = endpoint_for(id, declared);
        let mut redacted: Vec<String> = Vec::new();
        let mut inline_secret: Option<String> = None;
        let (auth, auth_ref) = match obj.get("api_key").and_then(Value::as_str) {
            Some(value) => {
                let (auth, auth_ref, inline) = classify_credential(value);
                if inline {
                    redacted.push("api_key".to_string());
                    inline_secret = Some("api_key".to_string());
                }
                (auth, auth_ref)
            }
            None => (ProviderAuth::Unknown, None),
        };
        let (snippet, line) = snippet_at(raw, &[declared.unwrap_or(""), id]);
        let mut decl = plain_decl(
            agent,
            id.clone(),
            endpoint,
            auth,
            auth_ref,
            models_by_provider.get(id).cloned().unwrap_or_default(),
            active_provider.as_deref() == Some(id.as_str()),
            provenance(display, path, line),
            redacted,
            snippet,
        );
        decl.inline_secret = inline_secret;
        out.push(decl);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Hermes Agent YAML
// ---------------------------------------------------------------------------

fn read_hermes(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let Some(root) = doc.as_object() else {
        return Err(ReadErr::Shape("the document is not a mapping".into()));
    };
    let mut out: Vec<Raw> = Vec::new();

    let model_obj = root
        .get("model")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let active_id = str_field(&model_obj, &["provider"]).map(str::to_string);
    let active_base = str_field(&model_obj, &["base_url", "baseUrl"])
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let active_model = str_field(&model_obj, &["default", "name"]).map(str::to_string);

    if let Some(providers) = root.get("providers").and_then(Value::as_object) {
        for (id, entry) in providers {
            let Some(obj) = entry.as_object() else {
                continue;
            };
            let declared = str_field(obj, &["api", "base_url", "baseUrl", "api_url"])
                .map(|value| value.strip_prefix("@url:").unwrap_or(value).to_string())
                .filter(|value| value.contains("://"));
            let endpoint = endpoint_for(id, declared.as_deref())
                .or_else(|| canonical_endpoint(id).map(str::to_string));
            let env_var = str_field(obj, &["key_env", "api_key_env"]).filter(|v| !v.is_empty());
            let active = active_id.as_deref() == Some(id.as_str());
            let mut models = model_names(obj.get("models"));
            let default_model = str_field(obj, &["default_model"]);
            if let Some(model) = default_model {
                if !models.contains(&model.to_string()) {
                    models.push(model.to_string());
                }
            }
            if active {
                if let Some(model) = &active_model {
                    if !models.contains(model) {
                        models.push(model.clone());
                    }
                }
            }
            let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), id]);
            out.push(plain_decl(
                agent,
                str_field(obj, &["name"])
                    .map(str::to_string)
                    .unwrap_or_else(|| id.clone()),
                endpoint,
                match env_var {
                    Some(_) => ProviderAuth::EnvKey,
                    None => ProviderAuth::Unknown,
                },
                env_var.map(str::to_string),
                models,
                active,
                provenance(display, path, line),
                Vec::new(),
                snippet,
            ));
        }
    }

    // The active `model:` block itself, when it names its own endpoint and
    // no providers entry already carries it.
    if let (Some(id), Some(base)) = (&active_id, &active_base) {
        if !out
            .iter()
            .any(|r| endpoint_for(&r.decl.name, Some(base)) == normalize_endpoint(base))
        {
            let endpoint = normalize_endpoint(base);
            let (snippet, line) = snippet_at(raw, &[base, "base_url"]);
            out.push(plain_decl(
                agent,
                id.clone(),
                endpoint,
                ProviderAuth::Unknown,
                None,
                active_model.iter().cloned().collect(),
                true,
                provenance(display, path, line),
                Vec::new(),
                snippet,
            ));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Wave-2 shapes: arrays, single-provider files, and application databases
// ---------------------------------------------------------------------------

fn credential_of(
    obj: &Map<String, Value>,
    keys: &[&str],
) -> (ProviderAuth, Option<String>, Option<String>, Vec<String>) {
    // Returns (auth, auth_ref, inline_secret_field, redacted_fields).
    if keys
        .iter()
        .any(|key| obj.get(*key).is_some_and(Value::is_object))
    {
        return (ProviderAuth::Unknown, None, None, Vec::new());
    }
    let value = keys
        .iter()
        .find_map(|key| obj.get(*key).and_then(Value::as_str));
    match value {
        Some(value) => {
            let (auth, auth_ref, inline) = classify_credential(value);
            if inline {
                let field = keys
                    .iter()
                    .find(|key| {
                        obj.get(**key)
                            .and_then(Value::as_str)
                            .is_some_and(|v| !v.is_empty())
                    })
                    .unwrap_or(&keys[0])
                    .to_string();
                (auth, auth_ref, Some(field.clone()), vec![field])
            } else {
                (auth, auth_ref, None, Vec::new())
            }
        }
        None => (ProviderAuth::Unknown, None, None, Vec::new()),
    }
}

fn read_array_providers(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let mut out: Vec<Raw> = Vec::new();
    let mut referenced: Vec<String> = Vec::new();
    if let Some(models) = doc.get("models").and_then(Value::as_array) {
        for entry in models {
            if let Some(provider) = entry
                .as_object()
                .and_then(|obj| str_field(obj, &["provider", "vendor"]).map(str::to_string))
            {
                referenced.push(provider);
            }
        }
    }
    // `providers[]` entries (Copilot CLI, Nanocoder, AiderDesk profiles).
    if let Some(providers) = doc.get("providers").and_then(Value::as_array) {
        for entry in providers {
            let Some(obj) = entry.as_object() else {
                continue;
            };
            let Some(name) = str_field(
                obj,
                &["name", "display_name", "displayName", "id", "profileId"],
            ) else {
                continue;
            };
            let declared = str_field(obj, &["baseUrl", "base_url", "url", "api_host", "apiHost"]);
            let endpoint = endpoint_for(name, declared);
            let mut models = model_names(obj.get("models"));
            if let Some(model) = str_field(obj, &["model", "default_model"]) {
                if !models.contains(&model.to_string()) {
                    models.push(model.to_string());
                }
            }
            let (auth, auth_ref, inline_secret, redacted) = if obj.contains_key("apiKeyCommand") {
                (ProviderAuth::Command, None, None, Vec::new())
            } else {
                credential_of(obj, &["apiKey", "api_key", "bearerToken", "api_token"])
            };
            let (snippet, line) = snippet_at(raw, &[declared.unwrap_or(""), name]);
            let mut decl = plain_decl(
                agent,
                name.to_string(),
                endpoint,
                auth,
                auth_ref,
                models,
                referenced.iter().any(|r| r == name),
                provenance(display, path, line),
                redacted,
                snippet,
            );
            decl.inline_secret = inline_secret;
            out.push(decl);
        }
    }
    // `models[]` entries naming their vendor (CodeBuddy): one declaration
    // per (vendor, endpoint).
    if let Some(models) = doc.get("models").and_then(Value::as_array) {
        let mut groups: BTreeMap<(String, String), Raw> = BTreeMap::new();
        for entry in models {
            let Some(obj) = entry.as_object() else {
                continue;
            };
            let Some(vendor) = str_field(obj, &["vendor", "provider"]) else {
                continue;
            };
            let declared = str_field(obj, &["url", "baseUrl", "base_url"]).unwrap_or("");
            let key = (vendor.to_string(), declared.to_string());
            let model = str_field(obj, &["id", "name", "model"]).map(str::to_string);
            let entry_raw = groups.entry(key).or_insert_with(|| {
                let (auth, auth_ref, inline_secret, redacted) =
                    credential_of(obj, &["apiKey", "api_key"]);
                let (snippet, line) = snippet_at(raw, &[declared, vendor]);
                let mut decl = plain_decl(
                    agent,
                    vendor.to_string(),
                    endpoint_for(vendor, Some(declared)),
                    auth,
                    auth_ref,
                    Vec::new(),
                    false,
                    provenance(display, path, line),
                    redacted,
                    snippet,
                );
                decl.inline_secret = inline_secret;
                decl
            });
            if let Some(model) = model {
                if !entry_raw.decl.models.contains(&model) {
                    entry_raw.decl.models.push(model);
                }
            }
        }
        out.extend(groups.into_values());
    }
    Ok(out)
}

fn read_factory(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let Some(models) = doc.get("customModels").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let selected_model = doc.get("model").and_then(Value::as_str).map(str::to_string);
    let mut groups: BTreeMap<(String, String), Raw> = BTreeMap::new();
    for entry in models {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let declared = str_field(obj, &["baseUrl", "base_url", "url"]).unwrap_or("");
        let provider = str_field(obj, &["provider"])
            .map(str::to_string)
            .or_else(|| str_field(obj, &["displayName", "model"]).map(str::to_string))
            .unwrap_or_else(|| "custom".to_string());
        let key = (provider.clone(), declared.to_string());
        let model = str_field(obj, &["model", "displayName", "id"]).map(str::to_string);
        let entry_raw = groups.entry(key).or_insert_with(|| {
            let (mut auth, mut auth_ref, inline_secret, redacted) =
                credential_of(obj, &["apiKey", "api_key"]);
            if obj.contains_key("apiKeyHelper") {
                auth = ProviderAuth::Command;
                auth_ref = None;
            }
            let (snippet, line) = snippet_at(raw, &[declared, &provider]);
            let mut decl = plain_decl(
                agent,
                provider.clone(),
                endpoint_for(&provider, Some(declared)),
                auth,
                auth_ref,
                Vec::new(),
                false,
                provenance(display, path, line),
                redacted,
                snippet,
            );
            decl.inline_secret = inline_secret;
            decl
        });
        if let Some(model) = model {
            entry_raw.decl.active = selected_model.as_deref() == Some(model.as_str());
            if !entry_raw.decl.models.contains(&model) {
                entry_raw.decl.models.push(model);
            }
        }
    }
    Ok(groups.into_values().collect())
}

fn read_continue(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let Some(models) = doc.get("models").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut groups: BTreeMap<(String, String), Raw> = BTreeMap::new();
    for entry in models {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let provider = str_field(obj, &["provider"])
            .map(str::to_string)
            .or_else(|| {
                obj.get("uses")
                    .and_then(Value::as_str)
                    .and_then(|u| u.split('/').next())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "continue".to_string());
        let declared = str_field(obj, &["apiBase", "api_base", "baseUrl"]).unwrap_or("");
        let key = (provider.clone(), declared.to_string());
        let model = str_field(obj, &["model", "name", "id"]).map(str::to_string);
        let entry_raw = groups.entry(key).or_insert_with(|| {
            let (auth, auth_ref, inline_secret, redacted) =
                credential_of(obj, &["apiKey", "api_key"]);
            let (snippet, line) = snippet_at(raw, &[declared, &provider]);
            let mut decl = plain_decl(
                agent,
                provider.clone(),
                endpoint_for(
                    &provider,
                    if declared.is_empty() {
                        None
                    } else {
                        Some(declared)
                    },
                ),
                auth,
                auth_ref,
                Vec::new(),
                false,
                provenance(display, path, line),
                redacted,
                snippet,
            );
            decl.inline_secret = inline_secret;
            decl
        });
        if let Some(model) = model {
            if !entry_raw.decl.models.contains(&model) {
                entry_raw.decl.models.push(model);
            }
        }
    }
    Ok(groups.into_values().collect())
}

fn read_vscode(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let mut out: Vec<Raw> = Vec::new();
    let Some(entries) = doc.as_array() else {
        return Err(ReadErr::Shape(
            "the document is not a list of entries".into(),
        ));
    };
    for entry in entries {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let name = str_field(obj, &["name", "id"])
            .unwrap_or("customendpoint")
            .to_string();
        let models = model_names(obj.get("models"));
        let declared = obj
            .get("models")
            .and_then(Value::as_array)
            .and_then(|models| {
                models.iter().find_map(|model| {
                    model
                        .as_object()
                        .and_then(|model| str_field(model, &["url", "baseUrl"]))
                        .map(str::to_string)
                })
            })
            .or_else(|| str_field(obj, &["url", "baseUrl"]).map(str::to_string));
        // Entries without any model URL declare nothing this reader can name.
        if declared.is_none() {
            continue;
        }
        let (auth, auth_ref, inline_secret, redacted) = credential_of(obj, &["apiKey", "api_key"]);
        let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), &name]);
        let endpoint = endpoint_for(&name, declared.as_deref());
        let mut decl = plain_decl(
            agent,
            name,
            endpoint,
            auth,
            auth_ref,
            models,
            false,
            provenance(display, path, line),
            redacted,
            snippet,
        );
        decl.inline_secret = inline_secret;
        out.push(decl);
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn single_decl(
    agent: &str,
    name: String,
    declared: Option<&str>,
    credential: Option<&str>,
    models: Vec<String>,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    needle: &str,
) -> Raw {
    let mut redacted: Vec<String> = Vec::new();
    let mut inline_secret: Option<String> = None;
    let (auth, auth_ref) = match credential {
        Some(value) => {
            let (auth, auth_ref, inline) = classify_credential(value);
            if inline {
                redacted.push("api_key".to_string());
                inline_secret = Some("api_key".to_string());
            }
            (auth, auth_ref)
        }
        None => (ProviderAuth::Unknown, None),
    };
    let (snippet, line) = snippet_at(raw, &[declared.unwrap_or(""), needle]);
    let mut decl = plain_decl(
        agent,
        name.clone(),
        endpoint_for(&name, declared),
        auth,
        auth_ref,
        models,
        true,
        provenance(display, path, line),
        redacted,
        snippet,
    );
    decl.inline_secret = inline_secret;
    decl
}

fn read_aider(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let Some(obj) = doc.as_object() else {
        return Vec::new();
    };
    let model = str_field(obj, &["model"]).map(str::to_string);
    let base = str_field(obj, &["openai-api-base", "openai_api_base"]);
    if model.is_none() && base.is_none() {
        return Vec::new();
    }
    let name = model
        .as_deref()
        .and_then(|m| m.split('/').next())
        .filter(|_| model.as_deref().is_some_and(|m| m.contains('/')))
        .map(str::to_string)
        .unwrap_or_else(|| "openai".to_string());
    let credential = str_field(obj, &["openai-api-key", "anthropic-api-key"])
        .map(|v| v.to_string())
        .or_else(|| {
            obj.get("api-key")
                .and_then(Value::as_array)
                .and_then(|items| {
                    items.iter().find_map(|item| {
                        let text = item.as_str()?;
                        let (provider, key) = text.split_once('=')?;
                        provider
                            .eq_ignore_ascii_case(&name)
                            .then(|| key.to_string())
                    })
                })
        });
    vec![single_decl(
        agent,
        name,
        base,
        credential.as_deref(),
        model.into_iter().collect(),
        raw,
        path,
        display,
        "model",
    )]
}

fn read_openhands(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let Some(llm) = doc.get("llm").and_then(Value::as_object) else {
        return Vec::new();
    };
    let model = str_field(llm, &["model"]).map(str::to_string);
    let name = model
        .as_deref()
        .and_then(|m| {
            if m.contains('/') {
                m.split('/').next()
            } else {
                None
            }
        })
        .map(str::to_string)
        .unwrap_or_else(|| "openhands".to_string());
    let base = str_field(llm, &["base_url", "baseUrl"]);
    let key = str_field(llm, &["api_key", "apiKey"]);
    vec![single_decl(
        agent,
        name,
        base,
        key,
        model.into_iter().collect(),
        raw,
        path,
        display,
        "\"llm\"",
    )]
}

fn read_iflow(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let Some(obj) = doc.as_object() else {
        return Vec::new();
    };
    let kind = str_field(obj, &["selectedAuthType", "authType"]).unwrap_or("");
    let base = str_field(obj, &["baseUrl", "base_url"]);
    let model = str_field(obj, &["modelName", "model"]).map(str::to_string);
    let key = str_field(obj, &["apiKey", "api_key"]);
    if kind.is_empty() && base.is_none() && key.is_none() {
        return Vec::new();
    }
    let name = if kind.eq_ignore_ascii_case("openai-compatible") {
        "openai".to_string()
    } else {
        "iflow".to_string()
    };
    let mut decl = single_decl(
        agent,
        name,
        base,
        key,
        model.into_iter().collect(),
        raw,
        path,
        display,
        "selectedAuthType",
    );
    if key.is_none() && decl.decl.auth == ProviderAuth::Unknown {
        decl.decl.auth = ProviderAuth::Oauth;
    }
    vec![decl]
}

fn read_poolside(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let base = doc
        .get("pool")
        .and_then(|pool| pool.get("api_url"))
        .and_then(Value::as_str)
        .or_else(|| doc.get("api_url").and_then(Value::as_str));
    let Some(base) = base else { return Vec::new() };
    let has_credentials = path
        .parent()
        .map(|dir| dir.join("credentials.json").exists())
        .unwrap_or(false);
    let (auth, auth_ref) = if has_credentials {
        (ProviderAuth::ApiKey, None)
    } else {
        (ProviderAuth::Unknown, None)
    };
    let (snippet, line) = snippet_at(raw, &[base, "api_url"]);
    vec![plain_decl(
        agent,
        "poolside".to_string(),
        endpoint_for("poolside", Some(base)),
        auth,
        auth_ref,
        Vec::new(),
        true,
        provenance(display, path, line),
        Vec::new(),
        snippet,
    )]
}

fn read_kiro(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let model = doc
        .get("chat")
        .and_then(|chat| chat.get("defaultModel"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let Some(model) = model else {
        return Vec::new();
    };
    let (snippet, line) = snippet_at(raw, &["defaultModel"]);
    vec![plain_decl(
        agent,
        "kiro".to_string(),
        canonical_endpoint("kiro").map(str::to_string),
        ProviderAuth::Oauth,
        None,
        vec![model],
        true,
        provenance(display, path, line),
        Vec::new(),
        snippet,
    )]
}

fn read_antigravity(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let provider_name = doc
        .get("modelProvider")
        .and_then(Value::as_str)
        .unwrap_or("gemini")
        .to_string();
    let mut models: Vec<String> = Vec::new();
    let mut endpoint: Option<String> = None;
    if let Some(custom) = doc
        .get("customModelsConfig")
        .and_then(|config| config.get("customModels"))
        .and_then(Value::as_array)
    {
        for entry in custom {
            let Some(name) = entry
                .as_object()
                .and_then(|obj| str_field(obj, &["modelName", "name"]))
            else {
                continue;
            };
            // `gemini-api://<base>/models/<id>` embeds the endpoint.
            if let Some(rest) = name.strip_prefix("gemini-api://") {
                if let Some((base, id)) = rest.split_once("/models/") {
                    endpoint = normalize_endpoint(&format!("https://{base}"));
                    if !models.contains(&id.to_string()) {
                        models.push(id.to_string());
                    }
                }
            }
        }
    }
    if endpoint.is_none() {
        if let Some(model) = doc.get("model").and_then(Value::as_str) {
            models.push(model.to_string());
        }
        if doc.get("modelProvider").is_none() && models.is_empty() {
            return Vec::new();
        }
        endpoint = canonical_endpoint(&provider_name).map(str::to_string);
    }
    let (snippet, line) = snippet_at(raw, &["modelProvider", "customModels"]);
    vec![plain_decl(
        agent,
        provider_name.clone(),
        endpoint,
        ProviderAuth::ApiKey,
        None,
        models,
        true,
        provenance(display, path, line),
        Vec::new(),
        snippet,
    )]
}

fn read_zcode(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let mut out: Vec<Raw> = Vec::new();
    let rules = doc
        .get("config")
        .and_then(|config| config.get("providerConfigRules"))
        .and_then(|rules| rules.get("providerRules"))
        .and_then(Value::as_array);
    let Some(rules) = rules else { return Ok(out) };
    let selected = doc
        .get("defaultModelSelection")
        .and_then(|selection| selection.get("providerId"))
        .and_then(Value::as_str)
        .map(str::to_string);
    for entry in rules {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let id = str_field(obj, &["providerId", "id"])
            .unwrap_or("zcode-provider")
            .to_string();
        let name = str_field(obj, &["providerName", "name"])
            .unwrap_or(&id)
            .to_string();
        let config = obj
            .get("config")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let declared = config
            .get("api")
            .and_then(|api| api.as_object())
            .and_then(|api| str_field(api, &["baseUrl", "base_url", "apiUrl"]))
            .map(str::to_string);
        let api_key = config
            .get("access")
            .and_then(|access| access.as_object())
            .and_then(|access| str_field(access, &["apiKey", "api_key"]))
            .map(str::to_string);
        let mut redacted: Vec<String> = Vec::new();
        let mut inline_secret: Option<String> = None;
        let (auth, auth_ref) = match &api_key {
            Some(key) => {
                let (auth, auth_ref, inline) = classify_credential(key);
                if inline {
                    redacted.push("apiKey".to_string());
                    inline_secret = Some("apiKey".to_string());
                }
                (auth, auth_ref)
            }
            None => (ProviderAuth::Unknown, None),
        };
        let mut models = model_names(
            config
                .get("personalModelIds")
                .or_else(|| config.get("models")),
        );
        if selected.as_deref() == Some(id.as_str()) {
            if let Some(model) = doc
                .get("defaultModelSelection")
                .and_then(|selection| selection.get("modelId"))
                .and_then(Value::as_str)
            {
                if !models.contains(&model.to_string()) {
                    models.push(model.to_string());
                }
            }
        }
        let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), &id]);
        let mut decl = plain_decl(
            agent,
            name,
            endpoint_for(&id, declared.as_deref()),
            auth,
            auth_ref,
            models,
            selected.as_deref() == Some(id.as_str()),
            provenance(display, path, line),
            redacted,
            snippet,
        );
        decl.inline_secret = inline_secret;
        out.push(decl);
    }
    Ok(out)
}

fn read_junie(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let mut out: Vec<Raw> = Vec::new();
    let Some(obj) = doc.as_object() else {
        return out;
    };
    if let Some(provider) = str_field(obj, &["provider"]) {
        let model = str_field(obj, &["model"]).map(str::to_string);
        let has_key = obj
            .get("byok")
            .and_then(Value::as_object)
            .is_some_and(|byok| byok.contains_key(provider));
        let (snippet, line) = snippet_at(raw, &[provider]);
        out.push(plain_decl(
            agent,
            provider.to_string(),
            canonical_endpoint(provider).map(str::to_string),
            if has_key {
                ProviderAuth::ApiKey
            } else {
                ProviderAuth::Unknown
            },
            None,
            model.into_iter().collect(),
            true,
            provenance(display, path, line),
            Vec::new(),
            snippet,
        ));
    }
    if let Some(proxies) = obj.get("proxies").and_then(Value::as_array) {
        for proxy in proxies {
            let Some(proxy) = proxy.as_object() else {
                continue;
            };
            let Some(name) = str_field(proxy, &["name", "id"]) else {
                continue;
            };
            let declared = str_field(proxy, &["api-url", "apiUrl", "url"]);
            let (snippet, line) = snippet_at(raw, &[declared.unwrap_or(""), name]);
            out.push(plain_decl(
                agent,
                name.to_string(),
                endpoint_for(name, declared),
                ProviderAuth::Unknown,
                None,
                Vec::new(),
                false,
                provenance(display, path, line),
                Vec::new(),
                snippet,
            ));
        }
    }
    out
}

fn read_dsh(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let mut out: Vec<Raw> = Vec::new();
    let selected = doc
        .get("agent-default-model")
        .and_then(|s| s.as_object())
        .and_then(|s| str_field(s, &["provider"]).map(str::to_string));
    let selected_model = doc
        .get("agent-default-model")
        .and_then(|s| s.as_object())
        .and_then(|s| str_field(s, &["model"]).map(str::to_string));
    if let Some(providers) = doc
        .get("llm-pi-ai")
        .and_then(|pi| pi.get("providers"))
        .and_then(Value::as_object)
    {
        for (id, entry) in providers {
            let Some(obj) = entry.as_object() else {
                continue;
            };
            let declared = str_field(obj, &["baseURL", "baseUrl", "base_url"]);
            let env_key = str_field(obj, &["apiKeyEnv", "envKey", "api_key_env"]);
            let (auth, auth_ref, inline_secret, redacted) = match env_key {
                Some(var) => (
                    ProviderAuth::EnvKey,
                    Some(var.to_string()),
                    None,
                    Vec::new(),
                ),
                None => credential_of(obj, &["apiKey", "api_key"]),
            };
            let active = selected.as_deref() == Some(id.as_str());
            let mut models = model_names(obj.get("models"));
            if active {
                if let Some(model) = &selected_model {
                    if !models.contains(model) {
                        models.push(model.clone());
                    }
                }
            }
            let (snippet, line) = snippet_at(raw, &[declared.unwrap_or(""), id]);
            let mut decl = plain_decl(
                agent,
                id.clone(),
                endpoint_for(id, declared),
                auth,
                auth_ref,
                models,
                active,
                provenance(display, path, line),
                redacted,
                snippet,
            );
            decl.inline_secret = inline_secret;
            out.push(decl);
        }
    }
    if let Some(deepseek) = doc.get("llm-deepseek").and_then(Value::as_object) {
        let declared = str_field(deepseek, &["baseURL", "baseUrl", "base_url"]);
        let env_key = str_field(deepseek, &["apiKeyEnv", "envKey"]);
        let active = selected.as_deref() == Some("deepseek");
        let mut models = model_names(deepseek.get("models"));
        if active {
            if let Some(model) = &selected_model {
                if !models.contains(model) {
                    models.push(model.clone());
                }
            }
        }
        let (snippet, line) = snippet_at(raw, &[declared.unwrap_or(""), "llm-deepseek"]);
        out.push(plain_decl(
            agent,
            "deepseek".to_string(),
            endpoint_for("deepseek", declared),
            match env_key {
                Some(_) => ProviderAuth::EnvKey,
                None => ProviderAuth::Unknown,
            },
            env_key.map(str::to_string),
            models,
            active,
            provenance(display, path, line),
            Vec::new(),
            snippet,
        ));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Application databases (Cherry Studio, Cline, Cursor)
// ---------------------------------------------------------------------------

fn open_readonly(path: &std::path::Path) -> Result<rusqlite::Connection, ReadErr> {
    use rusqlite::OpenFlags;
    rusqlite::Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| ReadErr::Parse(e.to_string()))
}

fn schema_unknown(detail: &str) -> bool {
    detail.contains("no such table") || detail.contains("no such column")
}

fn db_snippet(obj: &Value) -> String {
    let text = serde_json::to_string_pretty(obj).unwrap_or_default();
    let redacted = secrets::redact_text(&text);
    let mut lines: Vec<&str> = redacted.lines().take(8).collect();
    if redacted.lines().count() > 8 {
        lines.push("…");
    }
    lines.join("\n")
}

fn read_cherry_db(agent: &str, path: &std::path::Path, display: &str) -> Result<Vec<Raw>, ReadErr> {
    let conn = open_readonly(path)?;
    let mut out: Vec<Raw> = Vec::new();

    // Legacy `providers` table. A schema this build does not know is the
    // vendor's move, not the user's: unknown, no finding (the MCP reader's
    // rule for the same database).
    let legacy = conn.prepare("select id, name, api_key, api_host, models, enabled from providers");
    match legacy {
        Ok(mut stmt) => {
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                ))
            });
            let Ok(rows) = rows else {
                return Err(ReadErr::Schema("providers rows unreadable".into()));
            };
            for row in rows.flatten() {
                let (id, name, api_key, api_host, models_json, _enabled) = row;
                let label = name.filter(|value| !value.is_empty()).unwrap_or(id);
                let mut redacted: Vec<String> = Vec::new();
                let mut inline_secret: Option<String> = None;
                let (auth, auth_ref) = match api_key.as_deref().filter(|v| !v.is_empty()) {
                    Some(key) => {
                        let (auth, auth_ref, inline) = classify_credential(key);
                        if inline {
                            redacted.push("api_key".to_string());
                            inline_secret = Some("api_key".to_string());
                        }
                        (auth, auth_ref)
                    }
                    None => (ProviderAuth::Unknown, None),
                };
                let models = models_json
                    .as_deref()
                    .and_then(|text| serde_json::from_str::<Value>(text).ok())
                    .map(|value| model_names(Some(&value)))
                    .unwrap_or_default();
                let snippet_obj = serde_json::json!({
                    "name": label,
                    "api_host": api_host.as_deref().unwrap_or(""),
                    "api_key": if inline_secret.is_some() { secrets::REDACTED } else { "<not stored here>" },
                });
                let endpoint = endpoint_for(&label, api_host.as_deref());
                let mut decl = plain_decl(
                    agent,
                    label,
                    endpoint,
                    auth,
                    auth_ref,
                    models,
                    false,
                    provenance(display, path, None),
                    redacted,
                    db_snippet(&snippet_obj),
                );
                decl.inline_secret = inline_secret;
                out.push(decl);
            }
            return Ok(out);
        }
        Err(e) if schema_unknown(&e.to_string()) => {}
        Err(e) => return Err(ReadErr::Parse(e.to_string())),
    }

    // Current `user_provider` table (snake_case columns): endpoints live in
    // the `endpoint_configs` JSON map, keyed by endpoint type, and the
    // provider's own `default_chat_endpoint` picks among them. The table
    // also holds the preset catalog, so a row counts as configured only
    // when it holds a key or is enabled with a declared endpoint.
    let current = conn.prepare(
        "select provider_id, name, endpoint_configs, api_keys, is_enabled, \
         default_chat_endpoint from user_provider",
    );
    let mut stmt = match current {
        Ok(stmt) => stmt,
        Err(e) if schema_unknown(&e.to_string()) => {
            return Err(ReadErr::Schema(e.to_string()));
        }
        Err(e) => return Err(ReadErr::Parse(e.to_string())),
    };
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, Option<i64>>(4)?,
            row.get::<_, Option<String>>(5)?,
        ))
    });
    let Ok(rows) = rows else {
        return Err(ReadErr::Schema("user_provider rows unreadable".into()));
    };
    let mut model_ids: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Ok(mut mstmt) = conn.prepare("select provider_id, model_id from user_model") {
        if let Ok(mrows) = mstmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) {
            for row in mrows.flatten() {
                model_ids.entry(row.0).or_default().push(row.1);
            }
        }
    }
    for row in rows.flatten() {
        let (id, name, endpoints_json, keys_json, enabled, default_endpoint) = row;
        let label = name.filter(|value| !value.is_empty()).unwrap_or(id.clone());
        let endpoints_value = endpoints_json
            .as_deref()
            .and_then(|text| serde_json::from_str::<Value>(text).ok());
        let declared = default_endpoint
            .as_deref()
            .and_then(|kind| {
                endpoints_value
                    .as_ref()
                    .and_then(|value| value.get(kind))
                    .and_then(|cfg| {
                        cfg.as_object()
                            .and_then(|obj| str_field(obj, &["baseUrl", "base_url"]))
                    })
            })
            .map(str::to_string)
            .or_else(|| endpoints_value.as_ref().and_then(find_base_url));
        // Only presence is read from `api_keys`; a key value never leaves
        // this function.
        let has_key = keys_json
            .as_deref()
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .is_some_and(|value| match &value {
                Value::Array(items) => items.iter().any(|item| {
                    item.as_object()
                        .and_then(|obj| obj.get("key"))
                        .and_then(Value::as_str)
                        .is_some_and(|key| !key.is_empty())
                }),
                Value::String(text) => !text.is_empty() && text != "[]",
                _ => false,
            });
        let configured = has_key || (enabled == Some(1) && declared.is_some());
        if !configured {
            continue;
        }
        let mut redacted: Vec<String> = Vec::new();
        let mut inline_secret: Option<String> = None;
        let (auth, auth_ref) = if has_key {
            // Provider keys stored as values in this table are credentials in
            // the app database; named here, never printed.
            redacted.push("api_keys".to_string());
            inline_secret = Some("api_keys".to_string());
            (ProviderAuth::ApiKey, None)
        } else {
            (ProviderAuth::Unknown, None)
        };
        let snippet_obj = serde_json::json!({
            "name": label,
            "baseUrl": declared.as_deref().unwrap_or(""),
            "apiKey": if has_key { secrets::REDACTED } else { "<not stored here>" },
        });
        let mut decl = plain_decl(
            agent,
            label,
            endpoint_for(&id, declared.as_deref()),
            auth,
            auth_ref,
            model_ids.get(&id).cloned().unwrap_or_default(),
            false,
            provenance(display, path, None),
            redacted,
            db_snippet(&snippet_obj),
        );
        decl.inline_secret = inline_secret;
        out.push(decl);
    }
    Ok(out)
}

/// The first `baseUrl`-shaped string in a JSON value, depth-first.
fn find_base_url(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            for key in ["baseUrl", "base_url", "apiUrl", "api_url", "url"] {
                if let Some(url) = map.get(key).and_then(Value::as_str) {
                    if url.contains("://") {
                        return Some(url.to_string());
                    }
                }
            }
            map.values().find_map(find_base_url)
        }
        Value::Array(items) => items.iter().find_map(find_base_url),
        _ => None,
    }
}

/// Every object in a JSON value matching `pred`, depth-first.
fn find_objects<'a>(
    value: &'a Value,
    pred: &dyn Fn(&Map<String, Value>) -> bool,
    out: &mut Vec<&'a Map<String, Value>>,
) {
    match value {
        Value::Object(map) => {
            if pred(map) {
                out.push(map);
            }
            for child in map.values() {
                find_objects(child, pred, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                find_objects(item, pred, out);
            }
        }
        _ => {}
    }
}

fn vscdb_values(path: &std::path::Path, like: &str) -> Result<Vec<Value>, ReadErr> {
    let conn = open_readonly(path)?;
    let mut stmt = match conn.prepare("select value from ItemTable where key like ?1") {
        Ok(stmt) => stmt,
        Err(e) if schema_unknown(&e.to_string()) => return Err(ReadErr::Schema(e.to_string())),
        Err(e) => return Err(ReadErr::Parse(e.to_string())),
    };
    let rows = stmt.query_map([like], |row| row.get::<_, String>(0));
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) if schema_unknown(&e.to_string()) => return Err(ReadErr::Schema(e.to_string())),
        Err(e) => return Err(ReadErr::Parse(e.to_string())),
    };
    let mut out = Vec::new();
    for row in rows.flatten() {
        if let Ok(value) = serde_json::from_str::<Value>(&row) {
            out.push(value);
        }
    }
    Ok(out)
}

fn read_cline_db(agent: &str, path: &std::path::Path, display: &str) -> Result<Vec<Raw>, ReadErr> {
    let values = vscdb_values(path, "%claude-dev%")?;
    // SecretStorage rows in the same database name which providers hold a
    // key (`secret://{...claude-dev...openRouterApiKey}`): the key names are
    // read, never their values, and they say how the credential is supplied.
    let secret_key_names: Vec<String> = {
        let conn = open_readonly(path)?;
        let mut names = Vec::new();
        if let Ok(mut stmt) = conn.prepare("select key from ItemTable where key like 'secret://%'")
        {
            if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
                for row in rows.flatten() {
                    names.push(row.to_ascii_lowercase());
                }
            }
        }
        names
    };
    let has_secret_for = |provider: &str| {
        let needle = format!("{}apikey", squash(provider));
        secret_key_names.iter().any(|key| key.contains(&needle))
    };

    // (provider name, model, declared endpoint, active)
    let mut found: Vec<(String, Option<String>, Option<String>, bool)> = Vec::new();
    let push_found =
        |name: &str,
         model: Option<String>,
         endpoint: Option<String>,
         active: bool,
         found: &mut Vec<(String, Option<String>, Option<String>, bool)>| {
            if let Some(existing) = found.iter_mut().find(|(n, _, _, _)| n.as_str() == name) {
                if existing.1.is_none() {
                    existing.1 = model;
                }
                if existing.2.is_none() {
                    existing.2 = endpoint;
                }
                existing.3 = existing.3 || active;
            } else {
                found.push((name.to_string(), model, endpoint, active));
            }
        };

    for value in &values {
        let mut objects = Vec::new();
        find_objects(value, &|_| true, &mut objects);
        for obj in objects {
            // Named provider selections at any depth: `apiProvider` with
            // `apiModelId`, and the plan/act pairings beside it.
            for (provider_key, model_key, active) in [
                ("apiProvider", "apiModelId", true),
                ("planModeApiProvider", "planModeApiModelId", false),
                ("actModeApiProvider", "actModeApiModelId", false),
            ] {
                if let Some(name) = str_field(obj, &[provider_key]) {
                    let model = str_field(obj, &[model_key]).map(str::to_string);
                    push_found(name, model, None, active, &mut found);
                }
            }
            // Configurations that do declare a base URL (a custom OpenAI
            // endpoint, a bring-your-own key provider): one declaration
            // per endpoint they name.
            let has_base_url = obj
                .keys()
                .any(|k| k.to_ascii_lowercase().contains("baseurl"));
            if has_base_url {
                let name = str_field(obj, &["apiProvider"])
                    .unwrap_or("cline")
                    .to_string();
                let model = str_field(obj, &["apiModelId", "modelId", "model"]).map(str::to_string);
                for (key, entry) in obj {
                    if key.to_ascii_lowercase().contains("baseurl") {
                        if let Some(url) = entry.as_str().filter(|u| u.contains("://")) {
                            push_found(
                                &name,
                                model.clone(),
                                Some(url.to_string()),
                                true,
                                &mut found,
                            );
                        }
                    }
                }
            }
        }
    }

    let mut out: Vec<Raw> = Vec::new();
    for (name, model, declared, active) in found {
        let endpoint = endpoint_for(&name, declared.as_deref());
        let snippet_obj = serde_json::json!({
            "apiProvider": name,
            "apiModelId": model.as_deref().unwrap_or(""),
            "endpoint": endpoint.as_deref().unwrap_or(""),
        });
        out.push(plain_decl(
            agent,
            name.clone(),
            endpoint,
            if has_secret_for(&name) {
                ProviderAuth::ApiKey
            } else {
                ProviderAuth::Unknown
            },
            None,
            model.into_iter().collect(),
            active,
            provenance(display, path, None),
            Vec::new(),
            db_snippet(&snippet_obj),
        ));
    }
    Ok(out)
}

fn read_crush_db(agent: &str, path: &std::path::Path, display: &str) -> Result<Vec<Raw>, ReadErr> {
    let conn = open_readonly(path)?;
    let mut stmt = match conn.prepare(
        "select distinct provider, model from messages \
         where provider is not null and provider <> ''",
    ) {
        Ok(stmt) => stmt,
        Err(e) if schema_unknown(&e.to_string()) => return Err(ReadErr::Schema(e.to_string())),
        Err(e) => return Err(ReadErr::Parse(e.to_string())),
    };
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
    });
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) if schema_unknown(&e.to_string()) => return Err(ReadErr::Schema(e.to_string())),
        Err(e) => return Err(ReadErr::Parse(e.to_string())),
    };
    let mut by_provider: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for row in rows.flatten() {
        let entry = by_provider.entry(row.0).or_default();
        if let Some(model) = row.1.filter(|m| !m.is_empty()) {
            if !entry.contains(&model) {
                entry.push(model);
            }
        }
    }
    let mut out: Vec<Raw> = Vec::new();
    for (provider, models) in by_provider {
        let snippet_obj = serde_json::json!({
            "provider": provider,
            "models": models,
        });
        out.push(plain_decl(
            agent,
            provider.clone(),
            canonical_endpoint(&provider).map(str::to_string),
            ProviderAuth::Unknown,
            None,
            models,
            false,
            provenance(display, path, None),
            Vec::new(),
            db_snippet(&snippet_obj),
        ));
    }
    Ok(out)
}

fn read_unsloth_db(
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let conn = open_readonly(path)?;
    let mut stmt = match conn.prepare(
        "select id, provider_type, display_name, base_url, models_json, \
         available_models_json from llm_providers",
    ) {
        Ok(stmt) => stmt,
        Err(e) if schema_unknown(&e.to_string()) => return Err(ReadErr::Schema(e.to_string())),
        Err(e) => return Err(ReadErr::Parse(e.to_string())),
    };
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<String>>(5)?,
        ))
    });
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) if schema_unknown(&e.to_string()) => return Err(ReadErr::Schema(e.to_string())),
        Err(e) => return Err(ReadErr::Parse(e.to_string())),
    };
    let mut out: Vec<Raw> = Vec::new();
    for row in rows.flatten() {
        let (id, provider_type, display_name, base_url, models_json, available_json) = row;
        let name = display_name
            .filter(|v| !v.is_empty())
            .or(provider_type.clone())
            .unwrap_or(id.clone());
        let mut models: Vec<String> = Vec::new();
        for raw_json in [&models_json, &available_json].into_iter().flatten() {
            {
                let text = raw_json;
                if let Ok(value) = serde_json::from_str::<Value>(text) {
                    for model in model_names(Some(&value)) {
                        if !models.contains(&model) {
                            models.push(model);
                        }
                    }
                }
            }
        }
        // Credentials are encrypted in a sibling table; only whether one
        // exists for this provider is read.
        let has_secret = conn
            .query_row(
                "select count(*) from credential_secrets where scope_id = ?1",
                [&id],
                |row| row.get::<_, i64>(0),
            )
            .unwrap_or(0)
            > 0;
        let snippet_obj = serde_json::json!({
            "provider_type": provider_type.as_deref().unwrap_or(""),
            "display_name": name,
            "base_url": base_url.as_deref().unwrap_or(""),
        });
        out.push(plain_decl(
            agent,
            name,
            endpoint_for(&id, base_url.as_deref()),
            if has_secret {
                ProviderAuth::ApiKey
            } else {
                ProviderAuth::Unknown
            },
            None,
            models,
            false,
            provenance(display, path, None),
            Vec::new(),
            db_snippet(&snippet_obj),
        ));
    }
    Ok(out)
}

/// Whether any string value under a credential-shaped key is present in a
/// JSON document. Presence only; the value never leaves this check.
fn credential_present(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.iter().any(|(key, entry)| {
            (key.to_ascii_lowercase().contains("token")
                || key.to_ascii_lowercase().contains("apikey")
                || key.to_ascii_lowercase().contains("api_key"))
                && entry.as_str().is_some_and(|text| !text.is_empty())
                || credential_present(entry)
        }),
        Value::Array(items) => items.iter().any(credential_present),
        _ => false,
    }
}

fn read_implicit_auth(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let Some(map) = doc.as_object().filter(|map| !map.is_empty()) else {
        return Vec::new();
    };
    let has_tokens = map
        .get("tokens")
        .and_then(Value::as_object)
        .is_some_and(|tokens| !tokens.is_empty());
    let has_key = map
        .get("OPENAI_API_KEY")
        .and_then(Value::as_str)
        .is_some_and(|key| !key.is_empty());
    let (snippet, line) = snippet_at(raw, &["auth_mode", "tokens"]);
    vec![plain_decl(
        agent,
        "openai".to_string(),
        canonical_endpoint("openai").map(str::to_string),
        if has_tokens {
            ProviderAuth::Oauth
        } else if has_key {
            ProviderAuth::ApiKey
        } else {
            ProviderAuth::Unknown
        },
        None,
        Vec::new(),
        true,
        provenance(display, path, line),
        Vec::new(),
        snippet,
    )]
}

fn read_freebuff(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    if !credential_present(doc) {
        return Vec::new();
    }
    let (snippet, line) = snippet_at(raw, &["authToken", "token"]);
    let snippet = if snippet.is_empty() {
        format!("{{\"authToken\": {}}}", secrets::REDACTED)
    } else {
        snippet
    };
    vec![plain_decl(
        agent,
        "freebuff".to_string(),
        canonical_endpoint("freebuff").map(str::to_string),
        ProviderAuth::Oauth,
        None,
        Vec::new(),
        true,
        provenance(display, path, line),
        Vec::new(),
        snippet,
    )]
}

fn read_ollama(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    if doc.as_object().is_none() {
        return Vec::new();
    }
    let model = doc
        .get("last_model")
        .and_then(Value::as_str)
        .map(str::to_string);
    let (snippet, line) = snippet_at(raw, &["last_model"]);
    vec![plain_decl(
        agent,
        "ollama".to_string(),
        canonical_endpoint("ollama").map(str::to_string),
        ProviderAuth::None,
        None,
        model.into_iter().collect(),
        true,
        provenance(display, path, line),
        Vec::new(),
        snippet,
    )]
}

fn read_commandcode(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
    auth_path: Option<&std::path::Path>,
) -> Vec<Raw> {
    let Some(obj) = doc.as_object() else {
        return Vec::new();
    };
    let Some(provider) = str_field(obj, &["provider"]) else {
        return Vec::new();
    };
    let model = str_field(obj, &["model"]).map(str::to_string);
    let has_subscription_key = auth_path
        .and_then(|auth| fs::read_to_string(auth).ok())
        .and_then(|text| jsonc::parse_jsonc(&text).ok())
        .and_then(|auth| {
            auth.get("apiKey")
                .and_then(Value::as_str)
                .filter(|key| !key.is_empty())
                .map(|_| ())
        })
        .is_some();
    let (snippet, line) = snippet_at(raw, &["provider"]);
    vec![plain_decl(
        agent,
        provider.to_string(),
        canonical_endpoint(provider).map(str::to_string),
        if has_subscription_key {
            ProviderAuth::ApiKey
        } else {
            ProviderAuth::Unknown
        },
        None,
        model.into_iter().collect(),
        true,
        provenance(display, path, line),
        Vec::new(),
        snippet,
    )]
}

fn read_managed(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    // The service each settings file belongs to is its provider; the file
    // names only the selected model. Shapes are the vendors' documented
    // ones: Augment `defaultModel`, Devin `agent.model`, Tabnine
    // `model.name`, Hanzo `model`, Rovo Dev `agent.modelId`.
    let name = match agent {
        "augment" => "Augment",
        "devin" => "Devin",
        "tabnine" => "Tabnine",
        "hanzo" => "Hanzo",
        "rovodev" => "Rovo Dev",
        "freebuff" | "freebuff-cli" | "codebuff" => "Freebuff",
        _ => agent,
    };
    let mut models: Vec<String> = Vec::new();
    let mut push = |model: Option<String>| {
        if let Some(model) = model.filter(|m| !m.is_empty()) {
            if !models.contains(&model) {
                models.push(model);
            }
        }
    };
    match agent {
        "augment" => push(
            doc.get("defaultModel")
                .and_then(Value::as_str)
                .map(str::to_string),
        ),
        "devin" => push(
            doc.get("agent")
                .and_then(|agent| agent.get("model"))
                .and_then(Value::as_str)
                .map(str::to_string),
        ),
        "tabnine" => {
            push(
                doc.get("model")
                    .and_then(|model| model.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
            );
            push(doc.get("model").and_then(Value::as_str).map(str::to_string));
            push(
                doc.get("fastModel")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            );
        }
        "hanzo" => {
            push(doc.get("model").and_then(Value::as_str).map(str::to_string));
            push(
                doc.get("smallFastModel")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            );
        }
        "rovodev" => push(
            doc.get("agent")
                .and_then(|agent| agent.get("modelId"))
                .and_then(Value::as_str)
                .map(str::to_string),
        ),
        // Manicode settings name the managed catalog model (`vendor/model`).
        "freebuff" | "freebuff-cli" => push(
            doc.get("freebuffModel")
                .and_then(Value::as_str)
                .map(str::to_string),
        ),
        _ => {}
    }
    if models.is_empty() {
        return Vec::new();
    }
    let (snippet, line) = snippet_at(raw, &[&models[0]]);
    vec![plain_decl(
        agent,
        name.to_string(),
        canonical_endpoint(name).map(str::to_string),
        ProviderAuth::Unknown,
        None,
        models,
        true,
        provenance(display, path, line),
        Vec::new(),
        snippet,
    )]
}

fn read_cursor_db(agent: &str, path: &std::path::Path, display: &str) -> Result<Vec<Raw>, ReadErr> {
    let values = vscdb_values(path, "%applicationUser%")?;
    let mut out: Vec<Raw> = Vec::new();
    for value in &values {
        let declared = find_base_url(value).filter(|url| {
            // Cursor's blob also carries anonymized-analytics hosts; only its
            // OpenAI-compatible override is a model endpoint, and it names
            // itself as such.
            let mut objects = Vec::new();
            find_objects(
                value,
                &|map| map.contains_key("openAIBaseUrl"),
                &mut objects,
            );
            objects
                .iter()
                .any(|obj| obj.get("openAIBaseUrl").and_then(Value::as_str) == Some(url.as_str()))
        });
        let Some(declared) = declared else { continue };
        let mut models = Vec::new();
        let mut objects = Vec::new();
        find_objects(
            value,
            &|map| map.contains_key("userAddedModels"),
            &mut objects,
        );
        for obj in objects {
            models.extend(model_names(obj.get("userAddedModels")));
        }
        let name = if declared.contains("api.openai.com") {
            "openai".to_string()
        } else {
            "cursor-custom".to_string()
        };
        out.push(plain_decl(
            agent,
            name.clone(),
            endpoint_for(&name, Some(&declared)),
            ProviderAuth::Unknown,
            None,
            models,
            true,
            provenance(display, path, None),
            Vec::new(),
            db_snippet(value),
        ));
    }
    Ok(out)
}

fn secret_key_rows(path: &std::path::Path) -> Vec<String> {
    let Ok(conn) = open_readonly(path) else {
        return Vec::new();
    };
    let Ok(mut stmt) = conn.prepare("select key from ItemTable where key like 'secret://%'") else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) else {
        return Vec::new();
    };
    rows.flatten().map(|key| key.to_ascii_lowercase()).collect()
}

fn read_roo_db(agent: &str, path: &std::path::Path, display: &str) -> Result<Vec<Raw>, ReadErr> {
    let values = vscdb_values(path, "%roo-cline%")?;
    let has_secret = secret_key_rows(path)
        .iter()
        .any(|key| key.contains("roo_cline_config_api_config") || key.contains("rooveterinaryinc"));
    // (provider name, models, declared endpoint, active)
    let mut found: BTreeMap<String, (Vec<String>, Option<String>, bool)> = BTreeMap::new();
    let add = |name: &str,
               model: Option<String>,
               endpoint: Option<String>,
               active: bool,
               found: &mut BTreeMap<String, (Vec<String>, Option<String>, bool)>| {
        let entry = found.entry(name.to_string()).or_default();
        if let Some(model) = model.filter(|m| !m.is_empty()) {
            if !entry.0.contains(&model) {
                entry.0.push(model);
            }
        }
        if entry.1.is_none() {
            entry.1 = endpoint;
        }
        entry.2 = entry.2 || active;
    };
    for value in &values {
        let Some(obj) = value.as_object() else {
            continue;
        };
        if let Some(provider) = str_field(obj, &["apiProvider"]) {
            add(
                provider,
                str_field(obj, &["apiModelId", "modelId"]).map(str::to_string),
                str_field(
                    obj,
                    &["openAiBaseUrl", "openAIBaseUrl", "baseUrl", "base_url"],
                )
                .map(str::to_string),
                true,
                &mut found,
            );
        }
        if let Some(meta) = obj.get("listApiConfigMeta").and_then(Value::as_array) {
            for entry in meta {
                let Some(entry) = entry.as_object() else {
                    continue;
                };
                let Some(provider) = str_field(entry, &["apiProvider"]) else {
                    continue;
                };
                let active =
                    str_field(entry, &["name"]) == str_field(obj, &["currentApiConfigName"]);
                add(
                    provider,
                    str_field(entry, &["modelId"]).map(str::to_string),
                    None,
                    active,
                    &mut found,
                );
            }
        }
        if let Some(url) = str_field(obj, &["openRouterBaseUrl"]) {
            if let Some(entry) = found.get_mut("openrouter") {
                entry.1 = Some(url.to_string());
            }
        }
    }
    let mut out: Vec<Raw> = Vec::new();
    for (name, (models, declared, active)) in found {
        let endpoint = endpoint_for(&name, declared.as_deref());
        let snippet_obj = serde_json::json!({
            "apiProvider": name,
            "endpoint": endpoint.as_deref().unwrap_or(""),
        });
        out.push(plain_decl(
            agent,
            name,
            endpoint,
            if has_secret {
                ProviderAuth::ApiKey
            } else {
                ProviderAuth::Unknown
            },
            None,
            models,
            active,
            provenance(display, path, None),
            Vec::new(),
            db_snippet(&snippet_obj),
        ));
    }
    Ok(out)
}

fn read_trae_db(agent: &str, path: &std::path::Path, display: &str) -> Result<Vec<Raw>, ReadErr> {
    let values = vscdb_values(path, "%model_list_map%")?;
    let mut out: Vec<Raw> = Vec::new();
    for value in &values {
        let mut objects = Vec::new();
        find_objects(
            value,
            &|map| {
                map.contains_key("provider")
                    && (map.contains_key("base_url") || map.contains_key("baseUrl"))
            },
            &mut objects,
        );
        for obj in objects {
            let declared = str_field(obj, &["base_url", "baseUrl"]).map(str::to_string);
            let name = str_field(obj, &["display_name", "name", "provider"])
                .unwrap_or("trae-custom")
                .to_string();
            let model = str_field(obj, &["custom_model_id", "model", "name"]).map(str::to_string);
            let has_secret = ["ak", "sk"].iter().any(|key| {
                obj.get(*key)
                    .and_then(Value::as_str)
                    .is_some_and(|text| !text.is_empty())
            });
            let active = obj.get("is_default").and_then(Value::as_bool) == Some(true);
            let snippet_obj = serde_json::json!({
                "provider": str_field(obj, &["provider"]).unwrap_or(""),
                "base_url": declared.as_deref().unwrap_or(""),
                "auth": if has_secret { "present" } else { "none" },
            });
            out.push(plain_decl(
                agent,
                name.clone(),
                endpoint_for(&name, declared.as_deref()),
                if has_secret {
                    ProviderAuth::ApiKey
                } else {
                    ProviderAuth::Unknown
                },
                None,
                model.into_iter().collect(),
                active,
                provenance(display, path, None),
                Vec::new(),
                db_snippet(&snippet_obj),
            ));
        }
    }
    Ok(out)
}

fn read_qoder_db(agent: &str, path: &std::path::Path, display: &str) -> Result<Vec<Raw>, ReadErr> {
    let values = vscdb_values(path, "%customModels%")?;
    let mut by_provider: BTreeMap<String, (String, Vec<String>, bool)> = BTreeMap::new();
    for value in &values {
        let entries: Vec<&Value> = match value {
            Value::Array(items) => items.iter().collect(),
            Value::Object(map) => map.values().collect(),
            _ => Vec::new(),
        };
        for entry in entries {
            let Some(obj) = entry.as_object() else {
                continue;
            };
            let Some(provider) = str_field(obj, &["provider"]) else {
                continue;
            };
            let label = str_field(obj, &["providerDisplayName", "provider"])
                .unwrap_or(provider)
                .to_string();
            let has_key = obj.get("hasApiKey").and_then(Value::as_bool) == Some(true);
            let slot = by_provider
                .entry(provider.to_string())
                .or_insert_with(|| (label, Vec::new(), false));
            slot.2 = slot.2 || has_key;
            if let Some(model) = str_field(obj, &["model", "displayName"]) {
                if !slot.1.contains(&model.to_string()) {
                    slot.1.push(model.to_string());
                }
            }
        }
    }
    let mut out: Vec<Raw> = Vec::new();
    for (provider, (label, models, has_key)) in by_provider {
        let snippet_obj = serde_json::json!({
            "provider": provider,
            "hasApiKey": has_key,
        });
        out.push(plain_decl(
            agent,
            label,
            canonical_endpoint(&provider).map(str::to_string),
            if has_key {
                ProviderAuth::ApiKey
            } else {
                ProviderAuth::Unknown
            },
            None,
            models,
            false,
            provenance(display, path, None),
            Vec::new(),
            db_snippet(&snippet_obj),
        ));
    }
    Ok(out)
}

fn read_nod_db(agent: &str, path: &std::path::Path, display: &str) -> Result<Vec<Raw>, ReadErr> {
    use crate::mcp::NodRead;
    let mut client = match crate::mcp::nod_connect(path) {
        Ok(client) => client,
        Err(NodRead::NotRunning) => {
            return Err(ReadErr::Schema(
                "the model_connections table, database not running".into(),
            ))
        }
        Err(NodRead::Unreadable(detail)) => return Err(ReadErr::Schema(detail)),
        Err(_) => {
            return Err(ReadErr::Schema(
                "the model connection could not be established".into(),
            ))
        }
    };
    let rows = match client.query(
        "select provider, method, label, coalesce(models::text, '[]') from model_connections",
        &[],
    ) {
        Ok(rows) => rows,
        Err(error) => return Err(ReadErr::Schema(error.to_string())),
    };
    // The selection names the active connection and model; schema drift
    // here must not lose the connections themselves.
    let mut selected: Option<(String, Option<String>)> = None;
    if let Ok(sel_rows) = client.query("select selection::text from model_settings limit 1", &[]) {
        if let Some(row) = sel_rows.first() {
            if let Ok(text) = row.try_get::<_, String>(0) {
                if let Ok(value) = serde_json::from_str::<Value>(&text) {
                    let connection = value
                        .get("connectionId")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    let model = value
                        .get("modelId")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    if let Some(connection) = connection {
                        selected = Some((connection, model));
                    }
                }
            }
        }
    }
    let mut out: Vec<Raw> = Vec::new();
    for row in rows {
        let Ok(provider) = row.try_get::<_, String>(0) else {
            continue;
        };
        if provider.is_empty() {
            continue;
        }
        let method = row.try_get::<_, Option<String>>(1).ok().flatten();
        let label = row.try_get::<_, Option<String>>(2).ok().flatten();
        let models_text = row.try_get::<_, String>(3).unwrap_or_else(|_| "[]".into());
        let mut models: Vec<String> = Vec::new();
        if let Ok(value) = serde_json::from_str::<Value>(&models_text) {
            models = model_names(Some(&value));
        }
        // BYOK/compatible endpoints live in the encrypted vault; the label
        // carries the host for endpoint-type connections.
        let declared = label.as_deref().and_then(|label| {
            if label.contains("://") {
                Some(label.to_string())
            } else if matches!(provider.as_str(), "compatible" | "bifrost" | "azure")
                && label.contains('.')
                && !label.contains(char::is_whitespace)
            {
                Some(format!("https://{label}"))
            } else {
                None
            }
        });
        let active = selected.as_ref().is_some_and(|(connection, _)| {
            connection == &provider || connection == &label.clone().unwrap_or_default()
        });
        if let Some((_, selected_model)) = &selected {
            if active {
                if let Some(model) = selected_model {
                    if !models.contains(model) {
                        models.push(model.clone());
                    }
                }
            }
        }
        let auth = match method.as_deref() {
            Some("api_key") => ProviderAuth::ApiKey,
            Some("oauth") | Some("subscription") => ProviderAuth::Oauth,
            _ => ProviderAuth::Unknown,
        };
        let snippet_obj = serde_json::json!({
            "provider": provider,
            "method": method.as_deref().unwrap_or(""),
            "label": label.as_deref().unwrap_or(""),
        });
        // A named provider (Xiaomi Token Plan) reads by its provider id and
        // canonical endpoint; an endpoint-type connection (`compatible`)
        // reads by its label, which carries the host.
        let decl_name = if canonical_display_name(&squash(&provider)).is_some()
            || canonical_endpoint(&provider).is_some()
        {
            provider.clone()
        } else {
            label
                .clone()
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| provider.clone())
        };
        out.push(plain_decl(
            agent,
            decl_name,
            endpoint_for(&provider, declared.as_deref()),
            auth,
            None,
            models,
            active,
            provenance(display, path, None),
            Vec::new(),
            db_snippet(&snippet_obj),
        ));
    }
    Ok(out)
}

fn read_openworker(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
    let Some(root) = doc.as_object() else {
        return Vec::new();
    };
    // Sibling prefs name the default `provider:model` selection.
    let mut selected: Option<(String, String)> = None;
    if let Some(dir) = path.parent() {
        if let Ok(text) = fs::read_to_string(dir.join("prefs.json")) {
            if let Ok(prefs) = jsonc::parse_jsonc(&text) {
                if let Some(selection) = prefs.get("default_model").and_then(Value::as_str) {
                    if let Some((provider, model)) = selection.split_once(':') {
                        selected = Some((provider.to_string(), model.to_string()));
                    }
                }
            }
        }
    }
    let mut out: Vec<Raw> = Vec::new();
    for (key, entry) in root {
        let Some(name) = key.strip_prefix("provider:") else {
            continue;
        };
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let declared = str_field(obj, &["base_url", "baseUrl", "url"]).map(str::to_string);
        let has_key = obj
            .get("api_key")
            .and_then(Value::as_str)
            .is_some_and(|key| !key.is_empty());
        let active = selected
            .as_ref()
            .is_some_and(|(provider, _)| provider == name);
        let models = selected
            .as_ref()
            .filter(|(provider, _)| provider == name)
            .map(|(_, model)| model.clone())
            .into_iter()
            .collect::<Vec<String>>();
        let snippet_obj = serde_json::json!({
            "provider": name,
            "base_url": declared.as_deref().unwrap_or(""),
            "api_key": if has_key { secrets::REDACTED } else { "<not stored here>" },
        });
        let _ = raw;
        out.push(plain_decl(
            agent,
            name.to_string(),
            declared
                .as_deref()
                .and_then(normalize_endpoint)
                .or_else(|| canonical_endpoint(name).map(str::to_string)),
            if has_key {
                ProviderAuth::ApiKey
            } else {
                ProviderAuth::Unknown
            },
            None,
            models,
            active,
            provenance(display, path, None),
            Vec::new(),
            db_snippet(&snippet_obj),
        ));
    }
    out
}

fn read_warp(
    agent: &str,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let doc: toml_edit::ImDocument<&str> =
        toml_edit::ImDocument::parse(raw).map_err(|e| ReadErr::Parse(e.to_string()))?;
    let mut out: Vec<Raw> = Vec::new();
    let Some(custom) = doc
        .get("agents")
        .and_then(|agents| agents.as_table_like())
        .and_then(|agents| agents.get("custom_endpoints"))
        .and_then(|custom| custom.as_table_like())
    else {
        return Ok(out);
    };
    for (id, item) in custom.iter() {
        let Some(table) = item.as_table_like() else {
            continue;
        };
        let name = toml_str(table, "name").unwrap_or_else(|| id.to_string());
        let declared = toml_str(table, "base_url").or_else(|| toml_str(table, "baseUrl"));
        let mut models: Vec<String> = Vec::new();
        if let Some(list) = table
            .get("models")
            .and_then(|item| item.as_array_of_tables())
        {
            for entry in list.iter() {
                if let Some(model) = toml_str(entry, "name") {
                    models.push(model);
                }
            }
        }
        let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), &name]);
        out.push(plain_decl(
            agent,
            name,
            endpoint_for(id, declared.as_deref()),
            // Warp keeps the key itself in OS secure storage; this file
            // declares the endpoint whether or not a key is saved yet.
            ProviderAuth::Unknown,
            None,
            models,
            false,
            provenance(display, path, line),
            Vec::new(),
            snippet,
        ));
    }
    Ok(out)
}

fn read_freebuff_byok(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let Some(entries) = doc.as_array() else {
        return Err(ReadErr::Shape(
            "the BYOK connections file is not a list".into(),
        ));
    };
    let mut out: Vec<Raw> = Vec::new();
    for entry in entries {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let provider_kind = str_field(obj, &["provider"]).unwrap_or("");
        let name = str_field(obj, &["name"])
            .map(str::to_string)
            .unwrap_or_else(|| provider_kind.to_string());
        if name.is_empty() {
            continue;
        }
        let declared = str_field(obj, &["baseUrl", "base_url", "url"]).map(str::to_string);
        let endpoint = match provider_kind {
            "openrouter" => declared
                .as_deref()
                .and_then(normalize_endpoint)
                .or_else(|| canonical_endpoint("openrouter").map(str::to_string)),
            "chatgpt" => canonical_endpoint("openai").map(str::to_string),
            _ => declared.as_deref().and_then(normalize_endpoint),
        };
        let credential_ref = str_field(obj, &["credentialRef", "credential_ref"]);
        let (auth, auth_ref) = match credential_ref {
            Some(reference) if reference.starts_with("chatgpt:") => (ProviderAuth::Oauth, None),
            Some(reference) if let Some(var) = reference.strip_prefix("env:") => {
                (ProviderAuth::EnvKey, Some(var.to_string()))
            }
            Some(_) => (ProviderAuth::ApiKey, None),
            None => (ProviderAuth::Unknown, None),
        };
        let models = str_field(obj, &["model"])
            .map(str::to_string)
            .into_iter()
            .collect();
        let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), &name]);
        out.push(plain_decl(
            agent,
            name,
            endpoint,
            auth,
            auth_ref,
            models,
            true,
            provenance(display, path, line),
            Vec::new(),
            snippet,
        ));
    }
    Ok(out)
}

fn read_muse(agent: &str, doc: &Value, path: &std::path::Path, display: &str) -> Vec<Raw> {
    // Muse runs on Meta's cloud VM: Meta AI is its only provider, with no
    // local endpoint to declare. The bridge config's presence is the setup
    // evidence; its secret/socket contents are never read into output.
    if doc.as_object().is_none() {
        return Vec::new();
    }
    let snippet_obj = serde_json::json!({ "provider": "meta.ai" });
    vec![plain_decl(
        agent,
        "meta.ai".to_string(),
        canonical_endpoint("metaai").map(str::to_string),
        ProviderAuth::Unknown,
        None,
        Vec::new(),
        true,
        provenance(display, path, None),
        Vec::new(),
        db_snippet(&snippet_obj),
    )]
}

fn read_crush_json(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let Some(root) = doc.as_object() else {
        return Err(ReadErr::Shape("the document is not a mapping".into()));
    };
    let Some(providers) = root.get("providers").and_then(Value::as_object) else {
        return Ok(Vec::new());
    };
    // Selected models, large first: models.large is the active selection,
    // models.small and recent_models name the rest.
    let large = root
        .get("models")
        .and_then(|models| models.get("large"))
        .and_then(|entry| entry.as_object())
        .and_then(|entry| {
            Some((
                str_field(entry, &["provider"])?.to_string(),
                str_field(entry, &["model"])?.to_string(),
            ))
        });
    let small = root
        .get("models")
        .and_then(|models| models.get("small"))
        .and_then(|entry| entry.as_object())
        .and_then(|entry| {
            Some((
                str_field(entry, &["provider"])?.to_string(),
                str_field(entry, &["model"])?.to_string(),
            ))
        });

    let mut out: Vec<Raw> = Vec::new();
    for (id, entry) in providers {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let declared = str_field(obj, &["base_url", "baseUrl", "url"]).map(str::to_string);
        let endpoint = endpoint_for(id, declared.as_deref());
        let mut redacted: Vec<String> = Vec::new();
        let mut inline_secret: Option<String> = None;
        let has_oauth = obj
            .get("oauth")
            .and_then(Value::as_object)
            .is_some_and(|oauth| {
                oauth
                    .get("access_token")
                    .and_then(Value::as_str)
                    .is_some_and(|token| !token.is_empty())
            });
        let (auth, auth_ref) = if has_oauth {
            // The inline api_key mirrors the OAuth access token on this
            // shape; either way it is a plaintext credential in the file.
            if let Some(key) = obj.get("api_key").and_then(Value::as_str) {
                let (_, _, inline) = classify_credential(key);
                if inline {
                    redacted.push("api_key".to_string());
                    inline_secret = Some("api_key".to_string());
                }
            }
            (ProviderAuth::Oauth, None)
        } else {
            match obj.get("api_key").and_then(Value::as_str) {
                Some(value) => {
                    let (auth, auth_ref, inline) = classify_credential(value);
                    if inline {
                        redacted.push("api_key".to_string());
                        inline_secret = Some("api_key".to_string());
                    }
                    (auth, auth_ref)
                }
                None => (ProviderAuth::Unknown, None),
            }
        };
        let mut models: Vec<String> = Vec::new();
        for (provider, model) in [&large, &small].into_iter().flatten() {
            if provider == id && !models.contains(model) {
                models.push(model.clone());
            }
        }
        if let Some(recent) = root.get("recent_models").and_then(Value::as_object) {
            for entries in recent.values() {
                let Some(entries) = entries.as_array() else {
                    continue;
                };
                for entry in entries {
                    let Some(entry) = entry.as_object() else {
                        continue;
                    };
                    if str_field(entry, &["provider"]) == Some(id.as_str()) {
                        if let Some(model) = str_field(entry, &["model"]) {
                            if !models.contains(&model.to_string()) {
                                models.push(model.to_string());
                            }
                        }
                    }
                }
            }
        }
        let active = large.as_ref().is_some_and(|(provider, _)| provider == id);
        let (snippet, line) = snippet_at(raw, &[declared.as_deref().unwrap_or(""), id]);
        let mut decl = plain_decl(
            agent,
            id.clone(),
            endpoint,
            auth,
            auth_ref,
            models,
            active,
            provenance(display, path, line),
            redacted,
            snippet,
        );
        decl.inline_secret = inline_secret;
        out.push(decl);
    }
    Ok(out)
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
        _ => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_names_read_consistently() {
        // The spellings files actually use, and the one name each reads as
        // everywhere: poolside is Poolside, ollama is Ollama, in every agent.
        for (declared, expected) in [
            ("openai", "OpenAI"),
            ("anthropic", "Anthropic"),
            ("gemini", "Google Gemini"),
            ("google", "Google"),
            ("ollama", "Ollama"),
            ("llamacpp", "llama.cpp"),
            ("llama.cpp", "llama.cpp"),
            ("poolside", "Poolside"),
            ("zhipu", "Z.ai"),
            ("zai-coding-plan", "Z.ai"),
            ("deepseek", "DeepSeek"),
            ("moonshot-ai", "Moonshot AI"),
            ("aihubmix.com", "AIHubMix"),
            ("hyper", "Charm Hyper"),
            ("cherry-gateway", "Cherry Gateway"),
            ("ossington", "Ossington"),
        ] {
            assert_eq!(display_name(declared, None), expected, "{declared}");
        }
        // An endpoint host names its provider for an id-like declared name…
        assert_eq!(
            display_name("ollama.home.lan", Some("http://ollama.home.lan:11434/v1")),
            "Ollama"
        );
        assert_eq!(
            display_name("custom-gateway", Some("https://api.deepseek.com/v1")),
            "DeepSeek"
        );
        // …but a proper multi-word name is already a display name and stays.
        assert_eq!(
            display_name(
                "Z.ai GLM Coding Plan",
                Some("https://api.z.ai/api/coding/paas/v4")
            ),
            "Z.ai GLM Coding Plan"
        );
        assert_eq!(display_name("Corp", None), "Corp");
        assert_eq!(display_name("Contract Gateway", None), "Contract Gateway");
    }

    #[test]
    fn canonical_defaults_are_already_normalised() {
        // Every documented default, in normalised form: an implicit sign-in
        // and a declared `…/v1` base URL must land on the same endpoint.
        for (id, expected) in [
            ("openai", "https://api.openai.com"),
            ("anthropic", "https://api.anthropic.com"),
            ("google", "https://generativelanguage.googleapis.com"),
            ("github-copilot", "https://api.githubcopilot.com"),
            ("openrouter", "https://openrouter.ai/api"),
            ("mistral", "https://api.mistral.ai"),
            ("ollama", "http://127.0.0.1:11434"),
            ("groq", "https://api.groq.com/openai"),
            ("deepseek", "https://api.deepseek.com"),
            ("moonshot-ai", "https://api.moonshot.ai"),
            ("zai", "https://api.z.ai/api/paas"),
            ("xai", "https://api.x.ai"),
            ("hyper", "https://hyper.charm.land"),
            ("hanzo", "https://api.hanzo.ai"),
            ("opencode", "https://opencode.ai/inference/openai"),
            ("inception", "https://api.inceptionlabs.ai"),
            ("infron", "https://llm.onerouter.pro"),
            ("cline", "https://api.cline.bot/api"),
            ("commandcode", "https://api.commandcode.ai/provider"),
            ("aihubmix", "https://aihubmix.com"),
            ("cherryai", "https://api.cherry-ai.com"),
            ("cherryin", "https://open.cherryin.net"),
            ("siliconflow", "https://api.siliconflow.com"),
            ("together", "https://api.together.ai"),
            ("zai-coding-plan", "https://api.z.ai/api/coding/paas"),
            (
                "zhipuai-coding-plan",
                "https://open.bigmodel.cn/api/coding/paas",
            ),
            (
                "xiaomi-token-plan-sgp",
                "https://token-plan-sgp.xiaomimimo.com",
            ),
            ("lmstudio", "http://localhost:1234"),
            ("metaai", "https://api.meta.ai"),
            ("freebuff", "https://www.codebuff.com/api"),
        ] {
            assert_eq!(canonical_endpoint(id), Some(expected), "{id}");
            assert_eq!(
                normalize_endpoint(expected),
                Some(expected.to_string()),
                "{id} default is not in normalised form"
            );
        }
        // No single default exists for these: tenant-, region- or
        // customer-specific endpoints stay unclaimed rather than guessed.
        for id in ["augment", "tabnine", "rovodev", "kiro", "devin", "bedrock"] {
            assert_eq!(canonical_endpoint(id), None, "{id}");
        }
    }

    #[test]
    fn endpoints_normalise_to_one_identifier() {
        let expected = Some("https://api.openai.com".to_string());
        assert_eq!(normalize_endpoint("https://api.openai.com/v1"), expected);
        assert_eq!(
            normalize_endpoint("https://API.OpenAI.com:443/v1/"),
            expected
        );
        assert_eq!(
            normalize_endpoint("https://api.openai.com/v1/chat/completions"),
            expected
        );
        assert_eq!(
            normalize_endpoint("https://api.openai.com/v1/responses"),
            expected
        );
        assert_eq!(
            normalize_endpoint("https://user:token@api.openai.com/v1?sig=abc"),
            expected,
            "userinfo and query never reach an identifier"
        );
        assert_eq!(
            normalize_endpoint("http://127.0.0.1:11434/v1"),
            Some("http://127.0.0.1:11434".to_string()),
            "the version goes, a non-default port stays"
        );
        assert_eq!(
            normalize_endpoint("http://127.0.0.1:11434/v1"),
            normalize_endpoint("http://127.0.0.1:11434")
        );
        assert_eq!(normalize_endpoint("{env:BASE}/v1"), None);
        assert_eq!(normalize_endpoint("api.openai.com/v1"), None);
        assert_eq!(
            normalize_endpoint("https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"),
            Some("https://generativelanguage.googleapis.com".to_string())
        );
        // The version is stripped wherever it trails the path prefix, and
        // only there: Z.ai's coding plan spells its base both ways and is
        // one provider, while the regular API keeps a different prefix
        // before its version and stays a different one.
        assert_eq!(
            normalize_endpoint("https://api.z.ai/api/coding/paas/v4"),
            normalize_endpoint("https://api.z.ai/api/coding/paas")
        );
        assert_eq!(
            normalize_endpoint("https://api.z.ai/api/paas/v4"),
            Some("https://api.z.ai/api/paas".to_string())
        );
        assert_ne!(
            normalize_endpoint("https://api.z.ai/api/coding/paas/v4"),
            normalize_endpoint("https://api.z.ai/api/paas/v4")
        );
        assert_eq!(
            normalize_endpoint("https://openrouter.ai/api/v1/chat/completions"),
            Some("https://openrouter.ai/api".to_string())
        );
        // A segment that merely starts with v is not a version.
        assert_eq!(
            normalize_endpoint("https://example.com/vibe/v1"),
            Some("https://example.com/vibe".to_string())
        );
        assert_eq!(
            normalize_endpoint("https://example.com/vibe"),
            Some("https://example.com/vibe".to_string())
        );
    }

    #[test]
    fn two_agents_one_endpoint_group_together() {
        let make = |agent: &str, endpoint: &str| Raw {
            inline_secret: None,
            decl: ProviderDeclaration {
                agent: agent.into(),
                name: "gateway".into(),
                endpoint: normalize_endpoint(endpoint),
                auth: ProviderAuth::ApiKey,
                auth_ref: None,
                models: vec!["m1".into()],
                active: true,
                configured: true,
                from_database: false,
                source: Provenance::new("~/.x", None),
                redacted: Vec::new(),
                snippet: String::new(),
            },
        };
        let mut findings = Vec::new();
        let decls = dedupe(
            vec![
                make("codex", "https://llm.example.com/v1"),
                make(
                    "opencode",
                    "https://LLM.example.com:443/v1/chat/completions",
                ),
            ],
            &mut findings,
        );
        let providers = group(decls);
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0].agents, ["codex", "opencode"]);
        assert_eq!(
            providers[0].endpoint.as_deref(),
            Some("https://llm.example.com")
        );
    }

    #[test]
    fn a_credential_template_is_not_a_plaintext_secret() {
        assert_eq!(
            classify_credential("{env:OPENAI_API_KEY}"),
            (ProviderAuth::EnvKey, Some("OPENAI_API_KEY".into()), false)
        );
        assert_eq!(
            classify_credential("${OPENAI_API_KEY}"),
            (ProviderAuth::EnvKey, Some("OPENAI_API_KEY".into()), false)
        );
        assert_eq!(
            classify_credential("sk-live-1234567890"),
            (ProviderAuth::ApiKey, None, true)
        );
    }

    /// The redaction invariant: a fixture token appears nowhere in what a
    /// reader publishes — not the snippet, not a field, not a finding.
    #[test]
    fn an_inline_provider_key_never_reaches_output() {
        let raw = r#"{"provider":{"gw":{"name":"GW","options":{"baseURL":"https://gw.example.com/v1","apiKey":"sk-fixture-token-99887766"},"models":{"m1":{}}}}}"#;
        let doc = jsonc::parse_jsonc(raw).unwrap();
        let decls = read_opencode_map(
            "opencode",
            &doc,
            raw,
            std::path::Path::new("/x/opencode.json"),
            "~/opencode.json",
            &BTreeMap::new(),
            None,
        )
        .unwrap();
        let mut findings = Vec::new();
        let merged = dedupe(decls, &mut findings);
        let text =
            serde_json::to_string(&merged).unwrap() + &serde_json::to_string(&findings).unwrap();
        assert!(!text.contains("sk-fixture-token-99887766"), "{text}");
        assert!(text.contains(secrets::REDACTED));
        assert!(findings
            .iter()
            .any(|f| f.kind == FindingKind::SecretInPlaintext));
    }

    /// An auth-store-only provider (no entry in the config's `provider` map)
    /// is sourced from the auth store: provenance names auth.json, and the
    /// snippet is the entry with every value redacted — never a `model` line
    /// of the config. A provider present in both keeps its config declaration.
    #[test]
    fn opencode_auth_store_declarations_point_at_the_auth_store() {
        let auth_path = std::env::temp_dir().join(format!(
            "atb-opencode-auth-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::write(
            &auth_path,
            "{\n  \"hyper\": {\n    \"type\": \"api\",\n    \"key\": \"sk-hyper-fixture-secret-777\"\n  }\n}\n",
        )
        .unwrap();
        let raw = r#"{"provider":{"infron":{"name":"Infron","options":{"baseURL":"https://llm.onerouter.pro/v1"}}},"model":"infron/m1"}"#;
        let doc = jsonc::parse_jsonc(raw).unwrap();
        let auth_types = auth_store_types(Some(&auth_path));
        let decls = read_opencode_map(
            "opencode",
            &doc,
            raw,
            std::path::Path::new("/x/opencode.json"),
            "~/opencode.json",
            &auth_types,
            Some(&auth_path),
        )
        .unwrap();
        let infron = decls
            .iter()
            .find(|d| d.decl.name == "Infron")
            .expect("infron from the config map");
        // Declared in the config, so the auth store must not clone it.
        assert_eq!(decls.len(), 2);
        assert_eq!(infron.decl.source.line, Some(1));
        assert!(infron.decl.snippet.contains("\"infron\""));
        assert!(infron.decl.configured);
        let hyper = decls
            .iter()
            .find(|d| d.decl.name == "Charm Hyper")
            .expect("hyper from the auth store only");
        assert_eq!(
            hyper.decl.endpoint.as_deref(),
            Some("https://hyper.charm.land")
        );
        // The source is the auth store, not the config.
        assert_eq!(
            hyper.decl.source.file,
            crate::paths::display(&auth_path),
            "source file"
        );
        assert_eq!(hyper.decl.source.line, Some(2));
        // Auth-store only: present but not configured, and never active.
        assert!(!hyper.decl.configured);
        assert!(!hyper.decl.active);
        // The value is redacted; the type survives.
        assert!(hyper.decl.snippet.contains(secrets::REDACTED));
        assert!(!hyper.decl.snippet.contains("sk-hyper-fixture-secret-777"));
        assert!(hyper.decl.snippet.contains("\"api\""));
        std::fs::remove_file(&auth_path).ok();
    }
    #[test]
    fn codex_custom_provider_and_selection_read() {
        let raw = "model_provider = \"corp\"\nmodel = \"corp-1\"\n\n[model_providers.corp]\nname = \"Corp\"\nbase_url = \"https://llm.corp.example/v1/\"\nwire_api = \"chat\"\nenv_key = \"CORP_KEY\"\n";
        let decls = read_codex(
            "codex",
            raw,
            std::path::Path::new("/x/config.toml"),
            "~/config.toml",
            None,
        )
        .unwrap();
        assert_eq!(decls.len(), 1);
        let decl = &decls[0].decl;
        assert_eq!(decl.endpoint.as_deref(), Some("https://llm.corp.example"));
        assert_eq!(decl.auth, ProviderAuth::EnvKey);
        assert_eq!(decl.auth_ref.as_deref(), Some("CORP_KEY"));
        assert!(decl.active);
        assert_eq!(decl.models, ["corp-1"]);
    }

    #[test]
    fn vibe_providers_link_their_models() {
        let raw = "active_model = \"m1\"\n\n[[providers]]\nname = \"mistral\"\napi_base = \"https://api.mistral.ai/v1\"\napi_key_env_var = \"MISTRAL_API_KEY\"\napi_style = \"openai\"\n\n[[models]]\nname = \"m1\"\nprovider = \"mistral\"\n";
        let decls = read_vibe(
            "vibe",
            raw,
            std::path::Path::new("/x/config.toml"),
            "~/config.toml",
        )
        .unwrap();
        assert_eq!(decls.len(), 1);
        assert_eq!(
            decls[0].decl.endpoint.as_deref(),
            Some("https://api.mistral.ai")
        );
        assert_eq!(decls[0].decl.auth_ref.as_deref(), Some("MISTRAL_API_KEY"));
        assert_eq!(decls[0].decl.models, ["m1"]);
        assert!(decls[0].decl.active);
    }

    fn scratch_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "atb-providers-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    #[test]
    fn crush_json_declares_charm_hyper_and_redacts_its_key() {
        let raw = "{\n  \"providers\": {\n    \"hyper\": {\n      \"api_key\": \"sk-hyper-fixture-token-1234567890\",\n      \"oauth\": {\"access_token\": \"eyJ-fixture-oauth-token-1234567890\", \"refresh_token\": \"r1\"}\n    }\n  },\n  \"models\": {\n    \"large\": {\"provider\": \"hyper\", \"model\": \"glm-5.3-flash\"},\n    \"small\": {\"provider\": \"hyper\", \"model\": \"prism-flash\"}\n  }\n}";
        let doc = jsonc::parse_jsonc(raw).expect("fixture parses");
        let decls = read_crush_json(
            "crush",
            &doc,
            raw,
            std::path::Path::new("/x/crush.json"),
            "~/.local/share/crush/crush.json",
        )
        .expect("crush json reads");
        assert_eq!(decls.len(), 1);
        let decl = &decls[0].decl;
        assert_eq!(decl.name, "Charm Hyper");
        assert_eq!(decl.endpoint.as_deref(), Some("https://hyper.charm.land"));
        assert_eq!(decl.auth, ProviderAuth::Oauth);
        assert!(decl.active);
        assert_eq!(decl.models, ["glm-5.3-flash", "prism-flash"]);
        let text = serde_json::to_string(decl).expect("serialise");
        assert!(
            !text.contains("sk-hyper-fixture-token-1234567890"),
            "{text}"
        );
        assert!(
            !text.contains("eyJ-fixture-oauth-token-1234567890"),
            "{text}"
        );
        assert!(decls[0].inline_secret.is_some());
    }

    #[test]
    fn crush_reads_providers_from_its_session_database() {
        let dir = scratch_dir("crush");
        let db = dir.join("crush.db");
        let conn = rusqlite::Connection::open(&db).expect("fixture db");
        conn.execute("create table messages (provider text, model text)", [])
            .expect("fixture table");
        conn.execute(
            "insert into messages values ('openrouter', 'acme/model'), ('openrouter', 'acme/model'), ('zai', 'glm-5')",
            [],
        )
        .expect("fixture rows");
        drop(conn);
        let decls = read_crush_db("crush", &db, "~/crush.db").expect("crush reads");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(decls.len(), 2);
        let openrouter = decls
            .iter()
            .find(|d| d.decl.name == "OpenRouter")
            .expect("openrouter row");
        assert_eq!(
            openrouter.decl.endpoint.as_deref(),
            Some("https://openrouter.ai/api")
        );
        assert_eq!(openrouter.decl.models, ["acme/model"]);
    }

    #[test]
    fn cherry_current_schema_reads_configured_providers_only() {
        let dir = scratch_dir("cherry");
        let db = dir.join("cherrystudio.sqlite");
        let conn = rusqlite::Connection::open(&db).expect("fixture db");
        conn.execute(
            "create table user_provider (provider_id text, preset_provider_id text, \
             name text, endpoint_configs text, api_keys text, is_enabled integer, \
             default_chat_endpoint text)",
            [],
        )
        .expect("provider table");
        conn.execute(
            "create table user_model (provider_id text, model_id text)",
            [],
        )
        .expect("model table");
        conn.execute(
            "insert into user_provider values \
             ('custom1', 'openai', 'Mine', \
              '{\"openai-chat-completions\":{\"baseUrl\":\"https://llm.example.com/v1\"}}', \
              '[{\"id\":\"k1\",\"key\":\"sk-fixture-1234567890\",\"isEnabled\":1}]', 1, 'openai-chat-completions'), \
             ('presetoff', 'anthropic', 'Anthropic', '{}', '[]', 0, null), \
             ('local1', '', 'Local', \
              '{\"openai-chat-completions\":{\"baseUrl\":\"http://127.0.0.1:8080/v1\"}}', '[]', 1, null)",
            [],
        )
        .expect("provider rows");
        conn.execute("insert into user_model values ('custom1', 'm1')", [])
            .expect("model row");
        drop(conn);
        let decls = read_cherry_db("cherry", &db, "~/cherrystudio.sqlite").expect("cherry reads");
        let _ = std::fs::remove_dir_all(&dir);
        let names: Vec<&str> = decls.iter().map(|d| d.decl.name.as_str()).collect();
        assert_eq!(names, ["Mine", "Local"], "preset rows stay out");
        let text = serde_json::to_string(&decls.iter().map(|d| &d.decl).collect::<Vec<_>>())
            .expect("serialise");
        assert!(
            !text.contains("sk-fixture-1234567890"),
            "the stored key never reaches output: {text}"
        );
        assert_eq!(
            decls[0].decl.endpoint.as_deref(),
            Some("https://llm.example.com")
        );
    }

    #[test]
    fn warp_custom_endpoints_read_from_settings_toml() {
        let raw = "[agents.custom_endpoints.doubleword]\nname = \"Doubleword\"\nbase_url = \"https://api.doubleword.ai/v1\"\nschema = \"openai_chat_completions\"\n\n[[agents.custom_endpoints.doubleword.models]]\nname = \"moonshotai/kimi-k3\"\n";
        let decls = read_warp(
            "warp",
            raw,
            std::path::Path::new("/x/settings.toml"),
            "~/settings.toml",
        )
        .expect("warp reads");
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].decl.name, "Doubleword");
        assert_eq!(
            decls[0].decl.endpoint.as_deref(),
            Some("https://api.doubleword.ai")
        );
        assert_eq!(decls[0].decl.models, ["moonshotai/kimi-k3"]);
    }

    #[test]
    fn implicit_and_managed_readers_name_their_service() {
        let path = std::path::Path::new("/x/auth.json");
        let chatgpt = read_implicit_auth(
            "chatgpt",
            &serde_json::json!({"tokens": {"access_token": "x"}}),
            "{\"tokens\": {}}",
            path,
            "~/auth.json",
        );
        assert_eq!(chatgpt[0].decl.name, "OpenAI");
        assert_eq!(chatgpt[0].decl.auth, ProviderAuth::Oauth);

        let freebuff = read_freebuff(
            "freebuff",
            &serde_json::json!({"default": {"authToken": "tok-fixture"}}),
            "{\"default\": {\"authToken\": \"tok-fixture\"}}",
            path,
            "~/credentials.json",
        );
        assert_eq!(freebuff[0].decl.name, "Freebuff");
        assert_eq!(freebuff[0].decl.auth, ProviderAuth::Oauth);
        assert_eq!(
            freebuff[0].decl.endpoint.as_deref(),
            Some("https://www.codebuff.com/api")
        );
        let text = serde_json::to_string(&freebuff[0].decl).expect("serialise");
        assert!(!text.contains("tok-fixture"), "{text}");

        let ollama = read_ollama(
            "ollama",
            &serde_json::json!({"last_model": "gemma4:e2b"}),
            "{}",
            path,
            "~/config.json",
        );
        assert_eq!(ollama[0].decl.name, "Ollama");
        assert_eq!(ollama[0].decl.auth, ProviderAuth::None);
        assert_eq!(
            ollama[0].decl.endpoint.as_deref(),
            Some("http://127.0.0.1:11434")
        );

        let hanzo = read_managed(
            "hanzo",
            &serde_json::json!({"model": "enso-auto"}),
            "{}",
            path,
            "~/settings.json",
        );
        assert_eq!(hanzo[0].decl.name, "Hanzo");
        assert_eq!(hanzo[0].decl.models, ["enso-auto"]);

        let muse = read_muse(
            "muse",
            &serde_json::json!({"secret": "fixture-secret-value", "socket": "/tmp/x"}),
            path,
            "~/config.json",
        );
        assert_eq!(muse[0].decl.name, "Meta AI");
        assert_eq!(
            muse[0].decl.endpoint.as_deref(),
            Some("https://api.meta.ai")
        );
        let muse_text = serde_json::to_string(&muse[0].decl).expect("serialise");
        assert!(
            !muse_text.contains("fixture-secret-value"),
            "the bridge secret never reaches output: {muse_text}"
        );

        let byok = read_freebuff_byok(
            "freebuff-cli",
            &serde_json::json!([{
                "name": "Mine",
                "provider": "openai-compatible",
                "model": "m1",
                "baseUrl": "https://llm.example.com/v1",
                "credentialRef": "env:MY_KEY"
            }]),
            "[]",
            path,
            "~/connections.json",
        )
        .expect("byok reads");
        assert_eq!(byok[0].decl.name, "Mine");
        assert_eq!(byok[0].decl.auth, ProviderAuth::EnvKey);
        assert_eq!(byok[0].decl.auth_ref.as_deref(), Some("MY_KEY"));
        assert_eq!(
            byok[0].decl.endpoint.as_deref(),
            Some("https://llm.example.com")
        );
    }

    #[test]
    fn openworker_secret_store_never_leaks_its_key() {
        let dir = scratch_dir("openworker");
        std::fs::write(dir.join("prefs.json"), r#"{"default_model": "zai:glm-5"}"#)
            .expect("prefs fixture");
        let secrets = dir.join("secrets.json");
        let doc = serde_json::json!({
            "provider:zai": {
                "api_key": "sk-fixture-openworker-key-1",
                "base_url": "https://api.z.ai/api/paas/v4",
                "key_set_at": 1
            }
        });
        let decls = read_openworker(
            "openworker",
            &doc,
            "{}",
            &secrets,
            "~/.config/coworker/secrets.json",
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(decls.len(), 1);
        let text = serde_json::to_string(&decls[0].decl).expect("serialise");
        assert!(
            !text.contains("sk-fixture-openworker-key-1"),
            "the secret-store key never reaches output: {text}"
        );
        assert_eq!(
            decls[0].decl.endpoint.as_deref(),
            Some("https://api.z.ai/api/paas")
        );
        assert!(decls[0].decl.active);
    }
}
