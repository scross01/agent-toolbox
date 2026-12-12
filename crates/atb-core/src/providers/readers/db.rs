//! Readers whose primary source is a vendor database.

use super::super::*;

pub(in crate::providers) fn read_cherry_db(
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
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
                let (id, name, api_key, api_host, models_json, enabled) = row;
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
                decl.decl.enabled = Some(enabled == Some(1));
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
         default_chat_endpoint, \
         case when auth_config is null or auth_config in ('', 'null') then 0 else 1 end \
         from user_provider",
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
            row.get::<_, Option<i64>>(6)?,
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
        let (id, name, endpoints_json, keys_json, enabled, default_endpoint, has_auth) = row;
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
        // The app's own on switch is `is_enabled`, and a provider with no key
        // or auth method cannot be used, so both make the effective state.
        // Cherry has no single selected default, so no row is `active`; the
        // on/off state is the app's own.
        let on = enabled == Some(1) && (has_key || has_auth == Some(1));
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
        decl.decl.enabled = Some(on);
        decl.inline_secret = inline_secret;
        out.push(decl);
    }
    Ok(out)
}

pub(in crate::providers) fn read_cline_db(
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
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
                                false,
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

pub(in crate::providers) fn read_crush_db(
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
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

pub(in crate::providers) fn read_unsloth_db(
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

pub(in crate::providers) fn read_cursor_db(
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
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
            false,
            provenance(display, path, None),
            Vec::new(),
            db_snippet(value),
        ));
    }
    Ok(out)
}

pub(in crate::providers) fn read_roo_db(
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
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

pub(in crate::providers) fn read_trae_db(
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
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

pub(in crate::providers) fn read_qoder_db(
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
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

pub(in crate::providers) fn read_nod_db(
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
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
        "select id::text, provider, method, label, coalesce(models::text, '[]') from model_connections",
        &[],
    ) {
        Ok(rows) => rows,
        Err(error) => return Err(ReadErr::Schema(error.to_string())),
    };
    // The current model and its fallbacks are the connections in rotation;
    // every other stored connection is configured but not in use. Schema
    // drift here must not lose the connections themselves.
    let mut rotation: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for query in [
        "select selection::text from model_settings limit 1",
        "select coalesce(backups::text, '[]') from model_settings limit 1",
    ] {
        let Ok(rows) = client.query(query, &[]) else {
            continue;
        };
        let Some(row) = rows.first() else { continue };
        let Ok(text) = row.try_get::<_, String>(0) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let items: Vec<&Value> = match &value {
            Value::Array(items) => items.iter().collect(),
            other => vec![other],
        };
        for item in items {
            let Some(connection) = item.get("connectionId").and_then(Value::as_str) else {
                continue;
            };
            let entry = rotation.entry(connection.to_string()).or_default();
            if let Some(model) = item.get("modelId").and_then(Value::as_str) {
                entry.push(model.to_string());
            }
        }
    }
    let mut out: Vec<Raw> = Vec::new();
    for row in rows {
        let Ok(id) = row.try_get::<_, String>(0) else {
            continue;
        };
        let Ok(provider) = row.try_get::<_, String>(1) else {
            continue;
        };
        if provider.is_empty() {
            continue;
        }
        let method = row.try_get::<_, Option<String>>(2).ok().flatten();
        let label = row.try_get::<_, Option<String>>(3).ok().flatten();
        let models_text = row.try_get::<_, String>(4).unwrap_or_else(|_| "[]".into());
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
        let active = rotation.contains_key(&id);
        if active {
            for model in rotation.get(&id).into_iter().flatten() {
                if !models.contains(model) {
                    models.push(model.clone());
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

/// Oh-My-Pi keeps its configured providers as credentials in the agent
/// database; the model roles in the sibling `config.yml` name the default.
pub(in crate::providers) fn read_omp_db(
    agent: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let conn = open_readonly(path)?;
    let mut stmt = match conn.prepare(
        "select provider, credential_type, coalesce(disabled_cause, '') from auth_credentials",
    ) {
        Ok(stmt) => stmt,
        Err(e) if schema_unknown(&e.to_string()) => {
            return Err(ReadErr::Schema(e.to_string()));
        }
        Err(e) => return Err(ReadErr::Parse(e.to_string())),
    };
    let rows = match stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    }) {
        Ok(rows) => rows,
        Err(e) if schema_unknown(&e.to_string()) => {
            return Err(ReadErr::Schema(e.to_string()));
        }
        Err(e) => return Err(ReadErr::Parse(e.to_string())),
    };

    // `modelRoles.default` names the starting model (`inception/mercury-3`);
    // its provider is the active one. The role file is readable configuration
    // beside the database, and a drift there only costs the active mark.
    let active_provider = path
        .parent()
        .map(|dir| dir.join("config.yml"))
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| serde_yaml_ng::from_str::<Value>(&text).ok())
        .and_then(|doc| {
            doc.get("modelRoles")?
                .get("default")?
                .as_str()
                .and_then(|model| model.split('/').next())
                .map(str::to_string)
        });

    let mut out: Vec<Raw> = Vec::new();
    for row in rows.flatten() {
        let (provider, credential_type, disabled_cause) = row;
        if provider.is_empty() {
            continue;
        }
        let auth = match credential_type.as_deref() {
            Some("api_key") => ProviderAuth::ApiKey,
            Some("oauth") => ProviderAuth::Oauth,
            _ => ProviderAuth::Unknown,
        };
        let active = disabled_cause.as_deref().unwrap_or("").is_empty()
            && active_provider
                .as_deref()
                .is_some_and(|id| squash(id) == squash(&provider));
        // The credential itself is never selected: only its provider and kind.
        let snippet_obj = serde_json::json!({
            "provider": provider,
            "credential_type": credential_type.as_deref().unwrap_or(""),
        });
        out.push(plain_decl(
            agent,
            provider.clone(),
            canonical_endpoint(&provider).map(str::to_string),
            auth,
            None,
            Vec::new(),
            active,
            provenance(display, path, None),
            Vec::new(),
            db_snippet(&snippet_obj),
        ));
    }
    Ok(out)
}
