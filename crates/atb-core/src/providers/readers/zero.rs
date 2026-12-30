//! Zero's provider profiles in `config.json`.

use super::super::*;

pub(in crate::providers) fn read_zero(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    let Some(entries) = doc.get("providers").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let active_name = doc.get("activeProvider").and_then(Value::as_str);
    let mut out = Vec::new();
    for entry in entries {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let Some(name) = str_field(obj, &["name"]) else {
            continue;
        };
        let declared = str_field(obj, &["baseURL", "baseUrl"]);
        let endpoint = endpoint_for(name, declared);
        let active = active_name == Some(name);

        let mut redacted: Vec<String> = Vec::new();
        let mut inline_secret: Option<String> = None;
        let mut snippet_source = raw.to_string();
        let (auth, auth_ref) = if let Some(value) = obj
            .get("authHeaderValue")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        {
            redacted.push("authHeaderValue".to_string());
            inline_secret = Some("authHeaderValue".to_string());
            snippet_source = snippet_source.replace(value, secrets::REDACTED);
            (ProviderAuth::ApiKey, None)
        } else if let Some(env) = obj
            .get("apiKeyEnv")
            .and_then(Value::as_str)
            .filter(|env| !env.is_empty())
        {
            (ProviderAuth::EnvKey, Some(env.to_string()))
        } else if obj
            .get("apiKeyStored")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            (ProviderAuth::ApiKey, None)
        } else {
            (ProviderAuth::Unknown, None)
        };

        let (snippet, line) = snippet_at(&snippet_source, &[declared.unwrap_or(""), name]);
        let mut decl = plain_decl(
            agent,
            name.to_string(),
            endpoint,
            auth,
            auth_ref,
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
