//! Readers whose primary file is TOML.

use super::super::*;

pub(in crate::providers) fn read_codex(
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

pub(in crate::providers) fn read_vibe(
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
            // `active_model` holds the model's name or its alias (the label
            // the picker shows), so both identify the active provider.
            let alias = toml_str(table, "alias");
            if active_model
                .as_deref()
                .is_some_and(|active| active == name || alias.as_deref() == Some(active))
            {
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
