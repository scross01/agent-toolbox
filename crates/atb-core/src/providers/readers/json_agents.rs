//! JSON readers for the CLI agents' own provider settings.

use super::super::*;

pub(in crate::providers) fn read_opencode_map(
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
    let selected = root
        .get("model")
        .and_then(Value::as_str)
        .or_else(|| root.get("defaultModel").and_then(Value::as_str));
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
        // A sign-in in the auth store is configuration in the current config
        // generation: built-in providers are selectable from the store alone,
        // with no entry in the config map. It is active only when the model
        // selection names it, like any other declaration.
        let decl = plain_decl(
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
        out.push(decl);
    }
    Ok(out)
}

pub(in crate::providers) fn read_zed(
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

pub(in crate::providers) fn read_claude_settings(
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
    let model = doc.get("model").and_then(Value::as_str).map(str::to_string);
    if base.is_none() && credential.is_none() && !bedrock && model.is_none() {
        return Vec::new();
    }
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

pub(in crate::providers) fn read_claude_oauth(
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

pub(in crate::providers) fn read_gemini(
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
                "gemini",
                canonical_endpoint("gemini").map(str::to_string),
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
                "gemini",
                canonical_endpoint("gemini").map(str::to_string),
                ProviderAuth::ApiKey,
            )]
        }
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Goose YAML + custom provider files
// ---------------------------------------------------------------------------

pub(in crate::providers) fn read_pi(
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
        let decl = plain_decl(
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
        out.push(decl);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Kimi config JSON
// ---------------------------------------------------------------------------

pub(in crate::providers) fn read_kimi(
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

pub(in crate::providers) fn read_hermes(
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
    // no providers entry already carries that endpoint.
    if let (Some(id), Some(base)) = (&active_id, &active_base) {
        if let Some(endpoint) = normalize_endpoint(base) {
            if !out
                .iter()
                .any(|r| r.decl.endpoint.as_deref() == Some(endpoint.as_str()))
            {
                let (snippet, line) = snippet_at(raw, &[base, "base_url"]);
                out.push(plain_decl(
                    agent,
                    id.clone(),
                    Some(endpoint),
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
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Wave-2 shapes: arrays, single-provider files, and application databases
// ---------------------------------------------------------------------------
