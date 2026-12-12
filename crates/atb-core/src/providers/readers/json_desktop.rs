//! JSON readers for desktop apps and their stores.

use super::super::*;

pub(in crate::providers) fn read_zcode(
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

pub(in crate::providers) fn read_junie(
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

pub(in crate::providers) fn read_dsh(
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

pub(in crate::providers) fn read_freebuff(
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

pub(in crate::providers) fn read_ollama(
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

pub(in crate::providers) fn read_commandcode(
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

pub(in crate::providers) fn read_managed(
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

pub(in crate::providers) fn read_openworker(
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

pub(in crate::providers) fn read_warp(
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

pub(in crate::providers) fn read_freebuff_byok(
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
            false,
            provenance(display, path, line),
            Vec::new(),
            snippet,
        ));
    }
    Ok(out)
}

pub(in crate::providers) fn read_muse(
    agent: &str,
    doc: &Value,
    path: &std::path::Path,
    display: &str,
) -> Vec<Raw> {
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

pub(in crate::providers) fn read_crush_json(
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
