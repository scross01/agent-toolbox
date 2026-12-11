//! JSON readers for editor extensions and CLI ad-ons.

use super::super::*;

pub(in crate::providers) fn read_array_providers(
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

pub(in crate::providers) fn read_factory(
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

pub(in crate::providers) fn read_continue(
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

pub(in crate::providers) fn read_vscode(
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

pub(in crate::providers) fn read_aider(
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

pub(in crate::providers) fn read_openhands(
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

pub(in crate::providers) fn read_iflow(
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

pub(in crate::providers) fn read_poolside(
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

pub(in crate::providers) fn read_kiro(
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

pub(in crate::providers) fn read_antigravity(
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
