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

/// A credential found in text, named without its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaintextSecret {
    /// The key or field it sits under (`API_KEY`, `Authorization`, …).
    pub field: String,
    /// A coarse type for the advice (`github_token`, `api_key`, `bearer`, …).
    pub kind: &'static str,
    /// 1-based line of the hit, so the caller never searches for the value.
    pub line: u32,
}

/// Strip one layer of matching quotes, a trailing comma, and the space around
/// them: `"sk-live",` reads as `sk-live`.
fn unquote(value: &str) -> &str {
    let value = value.trim().trim_end_matches(',').trim();
    for quote in ['"', '\'', '`'] {
        if value.len() >= 2 && value.starts_with(quote) && value.ends_with(quote) {
            return value[1..value.len() - 1].trim();
        }
    }
    value
}

/// A value that is a reference or a placeholder, not a credential. This is the
/// false-positive boundary: every vendor syntax goes here with a test before
/// the advice table mentions it.
pub fn is_reference(value: &str) -> bool {
    let value = unquote(value);
    if value.is_empty() {
        return true;
    }
    let lower = value.to_ascii_lowercase();
    // An auth scheme is a wrapper; the remainder decides.
    if let Some(rest) = lower
        .strip_prefix("bearer ")
        .or_else(|| lower.strip_prefix("basic "))
    {
        return is_reference(rest);
    }
    if lower == "changeme"
        || lower == "redacted"
        || lower == REDACTED.to_lowercase()
        || lower.starts_with("your-")
        || lower.starts_with("your_")
        || lower.starts_with("xxx")
        || lower.starts_with("example")
    {
        return true;
    }
    if (value.starts_with("${") && value.ends_with('}'))
        || (value.starts_with('$') && value.len() > 1)
        || lower.starts_with("{env:")
        || lower.starts_with("env:")
        || (value.starts_with('%') && value.ends_with('%') && value.len() > 1)
        || (value.starts_with('<') && value.ends_with('>'))
    {
        return true;
    }
    false
}

/// Documentation-shaped text: one repeated character, or a word that says it
/// is an example. Used for shape hits, where there is no key name to gate on.
fn is_placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    if lower.contains("your")
        || lower.contains("example")
        || lower.contains("xxx")
        || lower.contains('<')
        || lower.contains('…')
    {
        return true;
    }
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => chars.all(|ch| ch == first),
        None => true,
    }
}

/// A coarse type for one credential value, from its prefix family only.
pub fn classify(value: &str) -> &'static str {
    let value = unquote(value);
    if value.starts_with("Bearer ") || value.starts_with("Basic ") {
        return "bearer";
    }
    if value.starts_with("ghp_")
        || value.starts_with("gho_")
        || value.starts_with("ghu_")
        || value.starts_with("github_pat_")
    {
        return "github_token";
    }
    if value.starts_with("sk-") || value.starts_with("sk_") || value.starts_with("ctx7sk-") {
        return "openai_key";
    }
    if value.starts_with("AKIA") {
        return "aws_key";
    }
    if value.starts_with("AIza") {
        return "google_key";
    }
    if value.starts_with("xoxb-") || value.starts_with("xoxp-") {
        return "slack_token";
    }
    "api_key"
}

/// The value of one hit, cut at the delimiter that ends it on the line.
fn take_value(rest: &str) -> &str {
    let end = rest
        .find(|ch: char| {
            ch.is_whitespace() || matches!(ch, '"' | '\'' | ',' | '}' | ']' | ')' | ';')
        })
        .unwrap_or(rest.len());
    &rest[..end]
}

/// Whether a URL carries a credential: userinfo, or a credential-shaped query
/// parameter. A bare URL is not a secret.
fn url_has_credential(value: &str) -> bool {
    let after_scheme = value.split_once("://").map(|(_, rest)| rest).unwrap_or("");
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        let userinfo = authority.split('@').next().unwrap_or("");
        // `https://${USER}:${PASS}@host` is a reference, not a literal.
        if userinfo.contains(':') && !userinfo.contains('$') {
            return true;
        }
    }
    if let Some((_, query)) = value.split_once('?') {
        return query.split('&').any(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = key.to_ascii_lowercase();
            !value.is_empty() && (is_secret_key(&key) || key.contains("sig") || key.contains("key"))
        });
    }
    false
}

/// A value long and specific enough to be a credential rather than a path, a
/// number or a bare URL.
fn plausible(value: &str) -> bool {
    let value = unquote(value);
    if value.len() < 8 || is_reference(value) || is_placeholder(value) {
        return false;
    }
    // A credential is one compact token. Prose after a colon ("The token:
    // expires after 24 hours") is a sentence, not a secret; an auth scheme is
    // handled by the shape pass after this one.
    if value.chars().any(char::is_whitespace) {
        return false;
    }
    if value.chars().all(|ch| ch.is_ascii_digit()) {
        return false;
    }
    if value.starts_with('/') || value.starts_with("~/") || value.starts_with("./") {
        return false;
    }
    if value.starts_with("http") && !url_has_credential(value) {
        return false;
    }
    true
}

/// A credential by shape alone: an auth scheme or a known token prefix.
fn shape_hit(line: &str, field: &str) -> Option<PlaintextSecret> {
    for scheme in ["Bearer ", "Basic "] {
        if let Some(at) = line.find(scheme) {
            let value = take_value(&line[at..]);
            if plausible(value) {
                return Some(PlaintextSecret {
                    field: field.to_string(),
                    kind: "bearer",
                    line: 0,
                });
            }
        }
    }
    for prefix in SECRET_PREFIXES
        .iter()
        .filter(|prefix| !prefix.ends_with(' '))
    {
        if let Some(at) = line.find(prefix) {
            // A prefix only counts at the start of a value, not inside a word.
            // `/` is deliberately absent: `~/models/sk-…/weights` is a path
            // segment, not a credential.
            let starts_value = at == 0
                || matches!(
                    line[..at].chars().next_back(),
                    Some(' ' | '"' | '\'' | '=' | ':' | '(' | '[' | ',')
                );
            if !starts_value {
                continue;
            }
            let value = take_value(&line[at..]);
            if plausible(value) {
                return Some(PlaintextSecret {
                    field: field.to_string(),
                    kind: classify(prefix),
                    line: 0,
                });
            }
        }
    }
    None
}

/// Credential-shaped values in a block of text, one per line at most. The
/// values themselves are never returned: only the field, a coarse type and the
/// line.
pub fn find_plaintext(text: &str) -> Vec<PlaintextSecret> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line_no = index as u32 + 1;
        let pair = line.find([':', '=']).and_then(|at| {
            let key = unquote(&line[..at]);
            let value = unquote(&line[at + 1..]);
            (!key.is_empty() && !value.is_empty()).then_some((key, value))
        });
        if let Some((key, value)) = pair {
            // A key is one token (a YAML list marker stripped): "The token" in
            // a sentence is not the field `token`.
            let key = key.trim_start_matches(['-', '*']).trim();
            if !key.contains(char::is_whitespace) && is_secret_key(key) && plausible(value) {
                found.push(PlaintextSecret {
                    field: key.to_string(),
                    kind: classify(value),
                    line: line_no,
                });
                continue;
            }
        }
        let field = pair.map(|(key, _)| key).unwrap_or("value");
        if let Some(mut hit) = shape_hit(line, field) {
            hit.line = line_no;
            found.push(hit);
        }
    }
    found
}

/// Replacement text. Deliberately length-independent so the redaction cannot be
/// inverted by counting characters.
pub fn redact() -> String {
    REDACTED.to_string()
}

/// How one agent keeps a credential out of its configuration. Research, with a
/// confidence: only a HIGH row's syntax is quoted back to the user.
pub struct SecretAdvice {
    /// The vendor's reference syntax, or "" when none is documented.
    pub reference: &'static str,
    /// Where the value should live instead (keychain, credentials file, …).
    pub store: &'static str,
    pub confidence: Confidence,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    High,
    Medium,
    Low,
}

/// Keyed by registry agent id. A grouped row is repeated for each id it
/// covers. Anything absent gets the generic advice: never guess a syntax.
static SECRET_ADVICE: &[(&str, SecretAdvice)] = &[
    (
        "claude",
        SecretAdvice {
            reference: "${VAR}",
            store: "your environment or the OS keychain",
            confidence: Confidence::High,
        },
    ),
    (
        "codex",
        SecretAdvice {
            reference: "bearer_token_env_var",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "cursor",
        SecretAdvice {
            reference: "${env:NAME}",
            store: "your environment (or a Cursor envFile)",
            confidence: Confidence::High,
        },
    ),
    (
        "copilot",
        SecretAdvice {
            reference: "${NAME}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "vscode",
        SecretAdvice {
            reference: "${input:id}",
            store: "VS Code SecretStorage",
            confidence: Confidence::High,
        },
    ),
    (
        "qwen",
        SecretAdvice {
            reference: "${VAR}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "amp",
        SecretAdvice {
            reference: "${VAR_NAME}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "augment",
        SecretAdvice {
            reference: "${VAR}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "vibe",
        SecretAdvice {
            reference: "api_key_env",
            store: "the OS keyring",
            confidence: Confidence::High,
        },
    ),
    (
        "crush",
        SecretAdvice {
            reference: "${VAR}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "opencode",
        SecretAdvice {
            reference: "{env:NAME}",
            store: "your environment or the agent's own auth store",
            confidence: Confidence::High,
        },
    ),
    (
        "kilo",
        SecretAdvice {
            reference: "{env:NAME}",
            store: "your environment or the agent's own auth store",
            confidence: Confidence::High,
        },
    ),
    (
        "mimocode",
        SecretAdvice {
            reference: "{env:NAME}",
            store: "your environment or the agent's own auth store",
            confidence: Confidence::High,
        },
    ),
    (
        "hermes",
        SecretAdvice {
            reference: "${VAR}",
            store: "~/.hermes/.env or your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "pi",
        SecretAdvice {
            reference: "${VAR}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "jan",
        SecretAdvice {
            reference: "",
            store: "Jan's own credential store (mcp_oauth.json)",
            confidence: Confidence::High,
        },
    ),
    (
        "gptme",
        SecretAdvice {
            reference: "${VAR}",
            store: "~/.config/gptme/credentials.toml or your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "openinterpreter",
        SecretAdvice {
            reference: "env:VAR",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "commandcode",
        SecretAdvice {
            reference: "${API_KEY}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "warp",
        SecretAdvice {
            reference: "${VAR_NAME}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "tabnine",
        SecretAdvice {
            reference: "${VAR}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "nanocoder",
        SecretAdvice {
            reference: "${VAR}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "muse",
        SecretAdvice {
            reference: "${VAR}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "goose",
        SecretAdvice {
            reference: "${VAR}",
            store: "~/.config/goose/secrets.yaml or your environment",
            confidence: Confidence::Medium,
        },
    ),
    (
        "minimax",
        SecretAdvice {
            reference: "${VAR}",
            store: "your environment",
            confidence: Confidence::Medium,
        },
    ),
];

pub fn secret_advice(agent: &str) -> Option<&'static SecretAdvice> {
    SECRET_ADVICE
        .iter()
        .find(|(id, _)| *id == agent)
        .map(|(_, advice)| advice)
}

/// The remediation for a plaintext-credential finding. Never includes the
/// value, a fragment of it, or its length.
pub fn secret_remediation(agent: Option<&str>, file: &str) -> String {
    let mut text = String::from("Rotate this credential first: it has been on disk in plaintext.");
    match agent.and_then(secret_advice) {
        Some(advice)
            if advice.confidence == Confidence::High && !advice.reference.is_empty() =>
        {
            text.push_str(&format!(
                " Replace the value in {file} with {} and set the variable in your environment (or {}).",
                advice.reference, advice.store
            ));
        }
        _ => text.push_str(
            " Replace the value with an environment reference the agent expands, or move it to your OS keychain, then restart the agent.",
        ),
    }
    text.push_str(" Re-run the scan to confirm the finding is gone.");
    text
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

    #[test]
    fn a_reference_is_not_a_credential() {
        for value in [
            "",
            "${API_KEY}",
            "$API_KEY",
            "{env:API_KEY}",
            "env:API_KEY",
            "%API_KEY%",
            "<API_KEY>",
            "your-api-key-here",
            "xxx-xxx",
            "example-token",
            "changeme",
            "redacted",
            REDACTED,
            "\"${TOKEN}\"",
            "Bearer ${TOKEN}",
            "Basic ${USER_PASS}",
        ] {
            assert!(is_reference(value), "{value} is a reference");
        }
        for value in ["sk-live-99887766", "ghp_abcdefghijklmnop", "plain-token"] {
            assert!(!is_reference(value), "{value} is not a reference");
        }
    }

    #[test]
    fn a_path_or_number_is_not_a_credential() {
        for text in [
            "API_KEY: /tmp/key.txt",
            "token: 12345678",
            "secret: ./relative/file",
            "api_key: https://example.com/mcp",
        ] {
            assert!(find_plaintext(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn a_documented_placeholder_is_not_a_credential() {
        for text in [
            "GITHUB_TOKEN: ghp_xxxxxxxxxxxxxxxxxxxx",
            "API_KEY: sk-your-key-here",
            "Authorization: Bearer <token>",
        ] {
            assert!(find_plaintext(text).is_empty(), "{text}");
        }
    }

    /// The regression the whole-word test exists for: a token limit is not a
    /// credential, however much it looks like one by substring.
    #[test]
    fn max_tokens_is_not_a_credential() {
        assert!(find_plaintext("MAX_TOKENS: 4096").is_empty());
        assert!(find_plaintext("TOKENIZERS_PARALLELISM: false").is_empty());
    }

    /// Prose is the false-positive risk in a SKILL.md: a sentence whose first
    /// colon follows a credential-sounding phrase must not become a blocker.
    #[test]
    fn prose_that_mentions_a_token_is_not_a_credential() {
        for text in [
            "The token: expires after 24 hours.",
            "To authenticate, set the token: it must be an environment reference.",
            "Use the API key: it is stored in your keychain.",
            "See ~/models/sk-live-99887766/model for the weights",
        ] {
            assert!(
                find_plaintext(text).is_empty(),
                "{text} -> {:?}",
                find_plaintext(text)
            );
        }
    }

    #[test]
    fn a_token_prefix_names_its_family() {
        let hits = find_plaintext("GITHUB_TOKEN: ghp_abcdefghijklmnopqrstuvwxyz");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].field, "GITHUB_TOKEN");
        assert_eq!(hits[0].kind, "github_token");
        assert_eq!(hits[0].line, 1);
        // The value never appears in what the detector returns.
        let shown = format!("{:?}", hits);
        assert!(!shown.contains("ghp_abcdefghijklmnopqrstuvwxyz"), "{shown}");
    }

    #[test]
    fn a_credential_with_a_line_number_is_reported_once_per_line() {
        let text = "name: demo\nAPI_KEY = sk-live-99887766\n";
        let hits = find_plaintext(text);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, 2);
        assert_eq!(hits[0].field, "API_KEY");
    }

    #[test]
    fn remediation_rotates_first_and_never_quotes_the_value() {
        let cursor = secret_remediation(Some("cursor"), "~/.cursor/mcp.json");
        assert!(cursor.starts_with("Rotate this credential first"));
        assert!(cursor.contains("${env:"), "{cursor}");
        assert!(!cursor.contains("sk-live-99887766"));

        let zcode = secret_remediation(Some("zcode"), "~/.zcode/cli/config.json");
        assert!(zcode.starts_with("Rotate this credential first"));
        assert!(!zcode.contains("${"), "a LOW row claims no syntax: {zcode}");
    }
}
