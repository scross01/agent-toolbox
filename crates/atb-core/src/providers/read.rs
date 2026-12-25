//! Helpers shared by the vendor readers: field lookup, snippets, auth.

use super::*;

/// Classify a credential value the way the config offers it. A template
/// (`{env:VAR}`, `${VAR}`) names its variable and is no secret; a shell
/// command (`!…`) mints the key; anything else sitting in the file is a
/// plaintext credential the user should be told about.
pub(in crate::providers) fn classify_credential(
    value: &str,
) -> (ProviderAuth, Option<String>, bool) {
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

/// The first line carrying any needle and the four lines after it, redacted,
/// with that line's number. The snippet starts at the line the provenance
/// names, so the panel's line numbers always match the text they show. `None`
/// when no needle is found.
pub(in crate::providers) fn snippet_at(raw: &str, needles: &[&str]) -> (String, Option<u32>) {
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
    snippet_at_index(&lines, index)
}

/// The snippet for a line whose number is already known, as a TOML item's
/// byte span gives it.
pub(in crate::providers) fn snippet_at_line(raw: &str, line: Option<u32>) -> (String, Option<u32>) {
    let Some(line) = line else {
        return (String::new(), None);
    };
    let lines: Vec<&str> = raw.lines().collect();
    let index = (line as usize).saturating_sub(1);
    if index >= lines.len() {
        return (String::new(), None);
    }
    snippet_at_index(&lines, index)
}

fn snippet_at_index(lines: &[&str], index: usize) -> (String, Option<u32>) {
    let end = (index + 5).min(lines.len());
    let mut snippet = secrets::redact_text(&lines[index..end].join("\n"));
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

/// The 1-based line of a parsed TOML item's value in the source text. The
/// item's span names the exact table entry, so a key in another section or
/// in a comment cannot be picked instead.
pub(in crate::providers) fn toml_item_line(
    raw: &str,
    item: Option<&toml_edit::Item>,
) -> Option<u32> {
    let span = item?.span()?;
    let offset = span.start.min(raw.len());
    Some(
        raw.as_bytes()[..offset]
            .iter()
            .filter(|b| **b == b'\n')
            .count() as u32
            + 1,
    )
}

pub(in crate::providers) fn provenance(
    display: &str,
    path: &std::path::Path,
    line: Option<u32>,
) -> Provenance {
    Provenance::new(display.to_string(), line).with_path(path.display().to_string())
}

#[allow(clippy::too_many_arguments)]
pub(in crate::providers) fn plain_decl(
    agent: &str,
    name: String,
    endpoint: Option<String>,
    auth: ProviderAuth,
    auth_ref: Option<String>,
    active: bool,
    source: Provenance,
    redacted: Vec<String>,
    snippet: String,
) -> Raw {
    let name = display_name(&name, endpoint.as_deref());
    Raw {
        inline_secret: None,
        provider_id: None,
        secret_only: false,
        secret_source: None,
        gptme_merge: false,
        decl: ProviderDeclaration {
            agent: agent.to_string(),
            name,
            endpoint,
            auth,
            auth_ref,
            active,
            configured: true,
            enabled: None,
            from_database: false,
            source,
            redacted,
            snippet,
            // Stamped by `dedupe`, once every reader's fields are merged.
            normalised: None,
        },
    }
}

/// The declaration's normalised fields as JSON: what this build understood,
/// independent of the vendor's spelling. The provider's name is the wrapper
/// key; a credential field is named through `redacted`, never valued.
pub(in crate::providers) fn normalised_declaration(decl: &ProviderDeclaration) -> String {
    let mut body = Map::new();
    if let Some(endpoint) = &decl.endpoint {
        body.insert("endpoint".into(), Value::String(endpoint.clone()));
    }
    body.insert("auth".into(), serde_json::json!(decl.auth));
    if let Some(auth_ref) = &decl.auth_ref {
        body.insert("auth_ref".into(), Value::String(auth_ref.clone()));
    }
    if decl.active {
        body.insert("active".into(), Value::Bool(true));
    }
    if let Some(enabled) = decl.enabled {
        body.insert("enabled".into(), Value::Bool(enabled));
    }
    if !decl.configured {
        body.insert("configured".into(), Value::Bool(false));
    }
    if decl.from_database {
        body.insert("from_database".into(), Value::Bool(true));
    }
    if !decl.redacted.is_empty() {
        body.insert("redacted".into(), serde_json::json!(decl.redacted));
    }
    let mut root = Map::new();
    root.insert(decl.name.clone(), Value::Object(body));
    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default()
}

pub(in crate::providers) fn str_field<'a>(
    obj: &'a Map<String, Value>,
    keys: &[&str],
) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| obj.get(*key).and_then(Value::as_str))
}

/// The `type` each entry of an auth store declares, by provider id. Values —
/// keys, tokens, refresh grants — are never read into output.
pub(in crate::providers) fn auth_store_types(
    path: Option<&std::path::Path>,
) -> BTreeMap<String, String> {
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

pub(in crate::providers) fn toml_str(
    table: &dyn toml_edit::TableLike,
    key: &str,
) -> Option<String> {
    table
        .get(key)
        .and_then(|item| item.as_str())
        .map(str::to_string)
}

/// The auth-store entry for one provider, as a snippet: every string value
/// replaced by the redaction marker. Presence and type are configuration;
/// values are never carried.
pub(in crate::providers) fn auth_entry_snippet(
    auth_path: &std::path::Path,
    id: &str,
) -> (String, Option<u32>) {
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
pub(in crate::providers) fn redact_value(value: &Value) -> Value {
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

pub(in crate::providers) fn redact_entry_value(key: &str, value: &Value) -> Value {
    if key == "type" {
        value.clone()
    } else {
        redact_value(value)
    }
}

// ---------------------------------------------------------------------------
// Mistral Vibe TOML
// ---------------------------------------------------------------------------

pub(in crate::providers) fn credential_of(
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

#[allow(clippy::too_many_arguments)]
pub(in crate::providers) fn single_decl(
    agent: &str,
    name: String,
    declared: Option<&str>,
    credential: Option<&str>,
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
        true,
        provenance(display, path, line),
        redacted,
        snippet,
    );
    decl.inline_secret = inline_secret;
    decl
}

pub(in crate::providers) fn open_readonly(
    path: &std::path::Path,
) -> Result<rusqlite::Connection, ReadErr> {
    use rusqlite::OpenFlags;
    rusqlite::Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| ReadErr::Parse(e.to_string()))
}

pub(in crate::providers) fn schema_unknown(detail: &str) -> bool {
    detail.contains("no such table") || detail.contains("no such column")
}

pub(in crate::providers) fn db_snippet(obj: &Value) -> String {
    let text = serde_json::to_string_pretty(obj).unwrap_or_default();
    let redacted = secrets::redact_text(&text);
    let mut lines: Vec<&str> = redacted.lines().take(8).collect();
    if redacted.lines().count() > 8 {
        lines.push("…");
    }
    lines.join("\n")
}

/// The first `baseUrl`-shaped string in a JSON value, depth-first.
pub(in crate::providers) fn find_base_url(value: &Value) -> Option<String> {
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
pub(in crate::providers) fn find_objects<'a>(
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

pub(in crate::providers) fn vscdb_values(
    path: &std::path::Path,
    like: &str,
) -> Result<Vec<Value>, ReadErr> {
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

/// Whether any string value under a credential-shaped key is present in a
/// JSON document. Presence only; the value never leaves this check.
pub(in crate::providers) fn credential_present(value: &Value) -> bool {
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

pub(in crate::providers) fn read_implicit_auth(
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
        true,
        provenance(display, path, line),
        Vec::new(),
        snippet,
    )]
}

pub(in crate::providers) fn secret_key_rows(path: &std::path::Path) -> Vec<String> {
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
