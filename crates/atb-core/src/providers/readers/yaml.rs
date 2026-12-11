//! Readers whose primary file is YAML.

use super::super::*;

pub(in crate::providers) fn read_goose(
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
