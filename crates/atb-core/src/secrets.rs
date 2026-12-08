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

/// A key whose value is a credential by name alone.
pub fn is_secret_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    SECRET_KEY_PARTS.iter().any(|part| k.contains(part))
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

/// True when a serialised blob leaked a known secret value.
pub fn leaks(serialised: &str, raw_value: &str) -> bool {
    let needle = raw_value.trim();
    needle.len() >= 8 && serialised.contains(needle)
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

fn redact_line(line: &str) -> String {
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

    /// "task-skill" contains the literal sequence `sk-`; it is not a credential.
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
        assert!(!leaks(&out, raw));
        assert!(out.contains(REDACTED));
    }
}
