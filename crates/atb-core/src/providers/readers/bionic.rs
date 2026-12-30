//! Bionic's external model providers in `external-api-models.json`.
//!
//! The file is a `models` map of model entries carrying `baseUrl`, `apiKey`,
//! `apiStyle`, `model`, `enabled` and `comments`. Bionic 1.2.9 ships three
//! disabled `Example: …` entries with placeholder or empty keys; they are
//! skipped so a fresh install does not report three fake providers. A real
//! disabled entry with a literal key is kept. Credentials use the canonical
//! classification: a placeholder such as `YOUR_OPENAI_API_KEY` or a short
//! dummy key such as `lm-studio` is not a secret, while a real literal key is
//! redacted and raised as a plaintext credential by the pipeline.

use super::super::*;

pub(in crate::providers) fn read_bionic(
    agent: &str,
    doc: &Value,
    raw: &str,
    path: &std::path::Path,
    display: &str,
) -> Result<Vec<Raw>, ReadErr> {
    if !doc.is_object() {
        return Err(ReadErr::Shape("the document is not an object".into()));
    }
    let Some(models) = doc.get("models") else {
        return Ok(Vec::new());
    };
    let Some(map) = models.as_object() else {
        return Err(ReadErr::Shape("models is not an object".into()));
    };
    let mut out = Vec::new();
    for (key, entry) in map {
        let Some(obj) = entry.as_object() else {
            return Err(ReadErr::Shape(format!("models.{key} is not an object")));
        };
        let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(false);
        let api_key = obj
            .get("apiKey")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let is_example = key.starts_with("Example")
            || obj
                .get("comments")
                .and_then(Value::as_str)
                .is_some_and(|comments| comments.contains("Example"));
        if !enabled && is_example && api_key.is_none_or(secrets::is_reference) {
            continue;
        }
        let base_url = str_field(obj, &["baseUrl", "baseURL"]);
        let model = obj.get("model").and_then(Value::as_str);
        let name = if key.is_empty() {
            match model {
                Some(model) if !model.is_empty() => model.to_string(),
                _ => continue,
            }
        } else {
            key.clone()
        };
        let endpoint = endpoint_for(&name, base_url);
        let mut redacted: Vec<String> = Vec::new();
        let mut inline_secret: Option<String> = None;
        let mut snippet_source = raw.to_string();
        let (auth, auth_ref, inline) = match api_key {
            Some(value) => {
                let (auth, auth_ref, inline) = classify_credential(value);
                if secrets::is_reference(value) {
                    // Keep an environment reference; a placeholder is not a
                    // credential and not an API key.
                    if auth == ProviderAuth::EnvKey {
                        (auth, auth_ref, false)
                    } else {
                        (ProviderAuth::Unknown, None, false)
                    }
                } else {
                    (auth, auth_ref, inline)
                }
            }
            None => (ProviderAuth::Unknown, None, false),
        };
        if inline {
            redacted.push("apiKey".to_string());
            inline_secret = Some("apiKey".to_string());
            if let Some(value) = api_key {
                snippet_source = snippet_source.replace(value, secrets::REDACTED);
            }
        }
        let needles = [base_url.unwrap_or(""), model.unwrap_or(""), key.as_str()];
        let (snippet, line) = snippet_at(&snippet_source, &needles);
        let mut decl = plain_decl(
            agent,
            name,
            endpoint,
            auth,
            auth_ref,
            enabled,
            provenance(display, path, line),
            redacted,
            snippet,
        );
        decl.decl.enabled = Some(enabled);
        decl.inline_secret = inline_secret;
        out.push(decl);
    }
    Ok(out)
}
