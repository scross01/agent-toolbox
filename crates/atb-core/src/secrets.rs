//! Secret detection and redaction.
//!
//! A config viewer is also a leak vector, so detection happens on read and the
//! value is replaced before anything is serialised. The raw value is never stored
//! on the model, never logged, and never written to the journal.

pub const REDACTED: &str = "⟨redacted⟩";

const SECRET_KEY_PARTS: &[&str] = &[
    "token",
    "secret",
    "password",
    "passwd",
    "api_key",
    "apikey",
    "api-key",
    "authorization",
    "bearer",
    "access_key",
    "private_key",
    "credential",
];

const SECRET_PREFIXES: &[&str] = &[
    "sk-",
    "sk_",
    "ctx7sk-",
    "ghp_",
    "gho_",
    "ghu_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "AIza",
    "Bearer ",
    "Basic ",
];

/// Words that make a key a credential when they end it: `GH_TOKEN` and
/// `access_token` match, `MAX_TOKENS` and `TOKENIZERS_PARALLELISM` do not.
const SECRET_WORDS: &[&str] = &[
    "token",
    "secret",
    "password",
    "passwd",
    "credential",
    "authorization",
    "bearer",
];

/// The words that turn `key` into a credential: `api_key`, `access_key` and
/// `private_key` match, `sort_key` and `public_key` do not.
const KEY_QUALIFIERS: &[&str] = &["api", "access", "private", "secret", "auth", "client"];

/// Compound names that read as one word after camelCase and separators are
/// removed.
const SECRET_COMPOUNDS: &[&str] = &[
    "apikey",
    "accesskey",
    "privatekey",
    "clientsecret",
    "authtoken",
    "bearertoken",
    "password",
];

/// Split a key into lowercase words at `_`, `-`, `.`, spaces and case changes,
/// so `apiKey`, `api_key` and `API-KEY` read alike.
fn key_words(key: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut previous_lower = false;
    let flush = |current: &mut String, words: &mut Vec<String>| {
        if !current.is_empty() {
            words.push(current.to_ascii_lowercase());
            current.clear();
        }
    };
    for ch in key.chars() {
        if !ch.is_alphanumeric() {
            flush(&mut current, &mut words);
            previous_lower = false;
            continue;
        }
        if ch.is_uppercase() && previous_lower {
            flush(&mut current, &mut words);
        }
        previous_lower = ch.is_lowercase() || ch.is_numeric();
        current.push(ch);
    }
    flush(&mut current, &mut words);
    words
}

/// A key whose value is a credential by name alone. The test is on whole words:
/// a substring match made `MAX_TOKENS` a plaintext-credential blocker.
pub fn is_secret_key(key: &str) -> bool {
    let words = key_words(key);
    let Some(last) = words.last() else {
        return false;
    };
    if SECRET_WORDS.contains(&last.as_str()) {
        return true;
    }
    if last == "key"
        && words.len() >= 2
        && KEY_QUALIFIERS.contains(&words[words.len() - 2].as_str())
    {
        return true;
    }
    let squashed: String = key
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    SECRET_COMPOUNDS.contains(&squashed.as_str())
}

/// A value that is a credential by shape, even under an innocuous key.
pub fn looks_secret(value: &str) -> bool {
    let v = value.trim();
    if v.len() < 8 {
        return false;
    }
    if SECRET_PREFIXES.iter().any(|p| v.starts_with(p)) {
        return true;
    }
    // A long unbroken run of base64/hex is worth flagging only alongside a
    // secret-shaped key, which the caller checks; shape alone is too noisy.
    false
}

pub fn is_secret(key: &str, value: &str) -> bool {
    is_secret_key(key) || looks_secret(value)
}

/// Replacement text. Deliberately length-independent so the redaction cannot be
/// inverted by counting characters.
pub fn redact() -> String {
    REDACTED.to_string()
}

/// Redact credential-looking values in arbitrary text — a diff, a snippet, an
/// error message. Diffs are the dangerous case: the context lines of a config
/// edit contain the token the finding is about.
///
/// Deliberately coarse. Losing a little formatting in a redacted preview is
/// always better than printing the credential.
pub fn redact_text(text: &str) -> String {
    text.lines().map(redact_line).collect::<Vec<_>>().join("\n")
}

/// Redact `"key": "value"` pairs anywhere on a line. A compact JSON file keeps
/// every key on one line, so the first separator is a container and the token
/// lives far to its right; a line-start rule alone cannot see it.
fn redact_json_pairs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    loop {
        let Some(start) = rest.find('"') else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('"') else {
            out.push_str(&rest[start..]);
            break;
        };
        let key = &after[..end];
        let tail = &after[end + 1..];
        let trimmed = tail.trim_start();
        let gap = &tail[..tail.len() - trimmed.len()];
        if let Some(after_colon) = trimmed.strip_prefix(':') {
            let value_trimmed = after_colon.trim_start();
            let gap2 = &after_colon[..after_colon.len() - value_trimmed.len()];
            if let Some(value_rest) = value_trimmed.strip_prefix('"') {
                if let Some(value_end) = value_rest.find('"') {
                    let value = &value_rest[..value_end];
                    if is_secret_key(key) && !value.is_empty() {
                        out.push('"');
                        out.push_str(key);
                        out.push('"');
                        out.push_str(gap);
                        out.push(':');
                        out.push_str(gap2);
                        out.push('"');
                        out.push_str(REDACTED);
                        out.push('"');
                        rest = &value_rest[value_end + 1..];
                        continue;
                    }
                }
            }
        }
        out.push('"');
        out.push_str(key);
        out.push('"');
        rest = tail;
    }
    out
}

/// Redact the value of a credential-shaped query parameter anywhere in text,
/// including inside a JSON string. A signed URL carries its grant after `?`.
fn redact_query_pairs(text: &str) -> String {
    let mut out = text.to_string();
    let mut search = 0;
    while let Some(offset) = out[search..].find(['?', '&']) {
        let at = search + offset;
        let after = &out[at + 1..];
        let Some(eq) = after.find('=') else {
            search = at + 1;
            continue;
        };
        let key = &after[..eq];
        let key_name = key.to_ascii_lowercase();
        let credential = !key.is_empty()
            && key
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
            && (is_secret_key(key) || key_name.contains("sig") || key_name.contains("key"));
        if credential {
            let value_start = at + 1 + eq + 1;
            let value_end = out[value_start..]
                .find(|ch: char| {
                    matches!(ch, '&' | '"' | '\'' | '#' | '}' | ']') || ch.is_whitespace()
                })
                .map(|len| value_start + len)
                .unwrap_or(out.len());
            if value_end > value_start {
                out.replace_range(value_start..value_end, REDACTED);
                search = value_start + REDACTED.len();
                continue;
            }
        }
        search = at + 1;
    }
    out
}

fn redact_line(line: &str) -> String {
    let line = redact_json_pairs(line);
    let line = redact_query_pairs(&line);
    let line = line.as_str();
    // 1. A line whose key names a credential: everything after the separator is
    //    the value, so it goes. Containers (`"env": {`) are left alone.
    if let Some(pos) = line.find([':', '=']) {
        let head = &line[..pos];
        let tail = line[pos + 1..].trim_start();
        let is_container = tail.starts_with('{') || tail.starts_with('[') || tail.is_empty();
        if !is_container
            && SECRET_KEY_PARTS.iter().any(|part| {
                head.eq_ignore_ascii_case(part) || head.to_ascii_lowercase().contains(part)
            })
        {
            let mut out = String::from(&line[..pos + 1]);
            if line[pos..].starts_with(": ") || line[pos..].starts_with("= ") {
                out.push(' ');
            }
            out.push_str(REDACTED);
            return out;
        }
    }

    // 2. A credential by shape anywhere on the line.
    let mut out = line.to_string();
    for prefix in ["Bearer ", "Basic "] {
        if let Some(index) = out.find(prefix) {
            let start = index + prefix.len();
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',' || c == '}')
                .map(|offset| start + offset)
                .unwrap_or(out.len());
            if end > start {
                out.replace_range(start..end, REDACTED);
            }
        }
    }
    for prefix in SECRET_PREFIXES.iter().filter(|p| !p.ends_with(' ')) {
        // A prefix only counts at the start of a value. Without this, a path
        // containing "sk-" inside a word lost its tail to redaction.
        let Some(index) = out.find(prefix).filter(|index| {
            *index == 0
                || matches!(
                    out[..*index].chars().next_back(),
                    Some(' ' | '"' | '\'' | '=' | ':' | '(' | '[' | '/' | ',')
                )
        }) else {
            continue;
        };
        {
            let end = out[index..]
                .find(|c: char| {
                    c.is_whitespace() || c == '"' || c == '\'' || c == ',' || c == '}' || c == ']'
                })
                .map(|offset| index + offset)
                .unwrap_or(out.len());
            // Keep the prefix when it is part of the visible key so the redaction
            // still reads as a credential; drop the tail entirely.
            out.replace_range(index + prefix.len()..end, REDACTED);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_by_key_name() {
        assert!(is_secret_key("Authorization"));
        assert!(is_secret_key("api_key"));
        assert!(!is_secret_key("NODE_ENV"));
    }

    /// Whole words, not substrings: a token limit or a tokenizer setting is not
    /// a credential, and neither is a token endpoint.
    #[test]
    fn a_key_is_matched_by_its_words() {
        for key in [
            "GH_TOKEN",
            "access_token",
            "Authorization",
            "api_key",
            "OPENAI_API_KEY",
            "AWS_SECRET_ACCESS_KEY",
            "x-api-key",
            "apikey",
            "clientSecret",
            "secretAccessKey",
        ] {
            assert!(is_secret_key(key), "{key} names a credential");
        }
        for key in [
            "MAX_TOKENS",
            "TOKENIZERS_PARALLELISM",
            "token_url",
            "sort_key",
            "public_key",
            "NODE_ENV",
        ] {
            assert!(!is_secret_key(key), "{key} is not a credential");
        }
    }

    /// "task-skill" contains the literal sequence `sk-`; it is not a credential.
    /// A compact JSON line has one key per object; the token is not at the
    /// start of the line, so a line-start rule alone would print it.
    #[test]
    fn a_compact_json_line_hides_a_nested_credential() {
        let raw = r#"{"mcpServers":{"s":{"command":"npx","env":{"API_TOKEN":"sk-live-99887766"},"url":"https://host/mcp?api_key=opaque99887766&mode=fast"}}}"#;
        let out = redact_text(raw);
        assert!(!out.contains("sk-live-99887766"), "{out}");
        assert!(!out.contains("opaque99887766"), "{out}");
        assert!(out.contains("mode=fast"), "a harmless parameter stays");
        assert!(out.contains(REDACTED));
    }

    #[test]
    fn prefix_only_matches_at_a_value_start() {
        let line = "path = \"/Users/me/task-skill/thing\"";
        assert_eq!(redact_text(line), line);
        let token = "Authorization: Bearer sk-ant-1234567890abcdef";
        assert!(!redact_text(token).contains("1234567890abcdef"));
        assert!(redact_text(token).contains(REDACTED));
    }

    #[test]
    fn detects_by_shape() {
        assert!(looks_secret("sk-ant-abc123456789"));
        assert!(looks_secret("ctx7sk-eb86fb7c-16bf"));
        assert!(!looks_secret("production"));
        assert!(!looks_secret("short"));
    }

    #[test]
    fn redaction_does_not_contain_the_value() {
        let raw = "ctx7sk-eb86fb7c-16bf-42a6-88e0-2a4048793182";
        let out = format!("{{\"Authorization\":\"{}\"}}", redact());
        assert!(!out.contains(raw));
        assert!(out.contains(REDACTED));
    }
}
