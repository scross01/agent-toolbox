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

    // Current configs name the selected provider with `active_provider`;
    // `GOOSE_PROVIDER` is the legacy flat key in older configs. An empty value
    // means unset, so it falls back to the legacy key.
    let active_id = root
        .get("active_provider")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            root.get("GOOSE_PROVIDER")
                .and_then(Value::as_str)
                .filter(|value| !value.trim().is_empty())
        })
        .map(str::to_string);

    // Squashed identities of the custom providers read below. The active
    // provider may name one of them; that row is marked active here and the
    // config loop skips its identity so it is not declared a second time.
    let mut custom_ids: Vec<String> = Vec::new();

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
                let active = active_id
                    .as_deref()
                    .is_some_and(|id| squash(id) == squash(name) || squash(id) == squash(label));
                custom_ids.push(squash(name));
                custom_ids.push(squash(label));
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
                    active,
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

    // Declared providers are keyed by their squashed identity so the same
    // provider spelled differently (case, separators) in `providers:`, a host
    // key and `active_provider` is still one provider, not three.
    let mut declared: BTreeMap<String, String> = BTreeMap::new();
    let mut declare = |id: &str| {
        let key = squash(id);
        if custom_ids.contains(&key) {
            return;
        }
        declared.entry(key).or_insert_with(|| id.to_string());
    };
    if let Some(providers) = root.get("providers").and_then(Value::as_object) {
        for id in providers.keys() {
            declare(id);
        }
    }
    for id in hosts.keys() {
        declare(id);
    }
    if let Some(id) = &active_id {
        declare(id);
    }

    for (_, id) in declared {
        // Match case-insensitively (ignoring separators) so `active_provider`
        // never has to byte-match the `providers:` key's spelling.
        let active = active_id
            .as_deref()
            .is_some_and(|a| squash(a) == squash(&id));
        // Host keys are lowercased but keep their separators, so look them up
        // by squashed identity to match the declared set's keying.
        let host = hosts
            .iter()
            .find(|(key, _)| squash(key) == squash(&id))
            .map(|(_, value)| value)
            .or_else(|| {
                // Goose spells the Z.ai env prefix ZHIPU while custom providers
                // carry zai in their id; the alias joins the two spellings.
                if squash(&id).contains("zai") {
                    hosts.get("zhipu")
                } else {
                    None
                }
            });
        let endpoint = host
            .and_then(|host| normalize_endpoint(host))
            .or_else(|| canonical_endpoint(&id).map(str::to_string));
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

// ---------------------------------------------------------------------------
// Raycast providers.yaml
// ---------------------------------------------------------------------------

/// Raycast's custom providers: a `providers:` list, each entry naming a
/// display name, an OpenAI-compatible base URL and optionally a map of key
/// aliases. A non-empty key is a literal credential: it is labelled and never
/// kept. An empty one means the key lives in Raycast's encrypted settings.
pub(in crate::providers) fn read_raycast(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let Some(root) = doc.as_object() else {
        return Err(ReadErr::Shape("the document is not a mapping".into()));
    };
    let entries = match root.get("providers") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(entries)) => entries,
        Some(_) => return Err(ReadErr::Shape("providers is not a list".into())),
    };
    let mut out = Vec::new();
    for entry in entries {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let name = str_field(obj, &["name", "id"]).unwrap_or("Raycast provider");
        let declared = str_field(obj, &["base_url", "baseUrl"]).unwrap_or("");
        let endpoint = normalize_endpoint(declared);
        let mut redacted = Vec::new();
        let mut inline_secret = None;
        let mut has_key = false;
        let mut safe_raw = raw.to_string();
        if let Some(keys) = obj.get("api_keys").and_then(Value::as_object) {
            for (alias, value) in keys {
                // An alias left blank for the Settings UI is YAML null, not "".
                let value = match value {
                    Value::String(text) => text.as_str(),
                    Value::Null => "",
                    _ => continue,
                };
                has_key = true;
                if value.is_empty() {
                    continue;
                }
                // A reference is not a credential: it stays visible, and no
                // label claims it was redacted.
                if secrets::is_reference(value) {
                    continue;
                }
                // Take a literal out of the text the snippet is cut from, not
                // only out of the label: an alias line names no credential, so
                // redaction by key name cannot see it.
                safe_raw = safe_raw.replace(value, secrets::REDACTED);
                let field = format!("api_keys.{alias}");
                redacted.push(field.clone());
                if inline_secret.is_none() {
                    inline_secret = Some(field);
                }
            }
        }
        let auth = match &endpoint {
            Some(endpoint) if is_loopback(endpoint) => ProviderAuth::None,
            _ if has_key => ProviderAuth::ApiKey,
            _ => ProviderAuth::Unknown,
        };
        let (snippet, line) = snippet_at(&safe_raw, &[declared, name]);
        let mut row = plain_decl(
            agent,
            name.to_string(),
            endpoint,
            auth,
            None,
            false,
            provenance(display, path, line),
            redacted,
            snippet,
        );
        row.inline_secret = inline_secret;
        out.push(row);
    }
    Ok(out)
}
