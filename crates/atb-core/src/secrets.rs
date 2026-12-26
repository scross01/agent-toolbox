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
    // A field named exactly `key` carries no qualifier, so its value decides:
    // only a long opaque token counts, not prose or a path. `cache_key` and
    // `sort_key` are not in this family.
    let words = key_words(key);
    let bare_key = words.len() == 1 && words[0] == "key";
    is_secret_key(key) || looks_secret(value) || (bare_key && opaque_token(value))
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

/// Whether a URL's userinfo is documentation: `<username>:<token>`,
/// `${USER}:${PASS}`, `user:<password>`, `your-user:your-token`.
/// One placeholder part is enough: the same rule that already skips `${...}`
/// userinfo.
fn userinfo_is_placeholder(userinfo: &str) -> bool {
    userinfo
        .split(':')
        .any(|part| part.chars().count() > 1 && (is_reference(part) || is_placeholder(part)))
}

/// Whether a URL carries a credential: userinfo, or a credential-shaped query
/// parameter. A bare URL is not a secret.
fn url_has_credential(value: &str) -> bool {
    // A shell or regex pattern such as `s|https://[^:]*:\([^@]*\)@.*|\1|` is
    // not a literal URL: no credential is quoted in it. `[` alone stays
    // allowed so an IPv6 host (`postgres://u:p@[::1]/db`) is still read.
    if value.contains('\\') || value.contains("[^") {
        return false;
    }
    let after_scheme = value.split_once("://").map(|(_, rest)| rest).unwrap_or("");
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        let userinfo = authority.split('@').next().unwrap_or("");
        // `https://${USER}:${PASS}@host` and `https://<user>:<token>@host` are
        // references, not literals.
        if userinfo.contains(':') && !userinfo_is_placeholder(userinfo) {
            return true;
        }
    }
    if let Some((_, query)) = value.split_once('?') {
        return query.split('&').any(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = key.to_ascii_lowercase();
            let value = unquote(value);
            !value.is_empty()
                && !is_reference(value)
                && !is_placeholder(value)
                && (is_secret_key(&key) || key.contains("sig") || key.contains("key"))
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
    if value.contains("://") && !url_has_credential(value) {
        return false;
    }
    true
}

/// Whether a spot on a line can start a value: the start of the line, or just
/// after a separator. Prose ("use Bearer auth") and a markdown heading
/// ("### Basic Generation") do not start a credential.
fn at_value_start(line: &str, at: usize) -> bool {
    match line[..at].trim_end().chars().next_back() {
        None => true,
        Some(ch) => matches!(ch, ':' | '=' | '"' | '\'' | '(' | '[' | '{' | ','),
    }
}

/// A credential by shape alone: an auth scheme, a known token prefix, or a
/// capability URL whose path is the credential.
fn shape_hit(line: &str, field: &str) -> Option<PlaintextSecret> {
    for scheme in ["Bearer ", "Basic "] {
        let mut search = 0;
        while let Some(offset) = line[search..].find(scheme) {
            let at = search + offset;
            if !at_value_start(line, at) {
                search = at + scheme.len();
                continue;
            }
            // The scheme is a wrapper: the value is what follows it.
            let value = take_value(&line[at + scheme.len()..]);
            if plausible(value) {
                return Some(PlaintextSecret {
                    field: field.to_string(),
                    kind: "bearer",
                    line: 0,
                });
            }
            search = at + scheme.len();
        }
    }
    for prefix in SECRET_PREFIXES
        .iter()
        .filter(|prefix| !prefix.ends_with(' '))
    {
        let mut search = 0;
        while let Some(offset) = line[search..].find(prefix) {
            let at = search + offset;
            // A prefix only counts at the start of a value, not inside a word.
            // `/` is deliberately absent: `~/models/sk-…/weights` is a path
            // segment, not a credential.
            let starts_value = at == 0
                || matches!(
                    line[..at].chars().next_back(),
                    Some(' ' | '"' | '\'' | '=' | ':' | '(' | '[' | ',')
                );
            if starts_value {
                let value = take_value(&line[at..]);
                if plausible(value) {
                    return Some(PlaintextSecret {
                        field: field.to_string(),
                        kind: classify(prefix),
                        line: 0,
                    });
                }
            }
            search = at + prefix.len();
        }
    }
    if let Some(kind) = capability_url(line) {
        return Some(PlaintextSecret {
            field: field.to_string(),
            kind,
            line: 0,
        });
    }
    // A URL that carries a credential in its userinfo or query, whatever its
    // scheme: `postgres://user:pass@host` under an innocuous key is still a
    // credential.
    if line
        .split_whitespace()
        .any(|word| word.contains("://") && url_has_credential(unquote(word)))
    {
        return Some(PlaintextSecret {
            field: field.to_string(),
            kind: "url credential",
            line: 0,
        });
    }
    None
}

/// Hosts whose URL path itself is the credential (webhook / bot endpoints).
/// Detection names the service; redaction keeps the host and hides the path.
const CAPABILITY_HOSTS: &[(&str, &str)] = &[
    ("hooks.slack.com/services/", "slack webhook"),
    ("discord.com/api/webhooks/", "discord webhook"),
    ("discordapp.com/api/webhooks/", "discord webhook"),
    ("webhook.office.com/", "teams webhook"),
    ("api.telegram.org/bot", "telegram bot token"),
];

/// A URL whose path itself is the credential (webhook / bot endpoints).
fn capability_url(line: &str) -> Option<&'static str> {
    CAPABILITY_HOSTS
        .iter()
        .find(|(needle, _)| line.contains(needle))
        .map(|(_, kind)| *kind)
}

/// A long unbroken token: base64url/hex-ish, with no '/', so a filesystem path
/// is never mistaken for one.
fn opaque_token(value: &str) -> bool {
    let v = value.trim().trim_matches(['"', '\'', ',']);
    v.len() >= 20
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '='))
        && v.chars().any(|c| c.is_ascii_digit())
        && v.chars()
            .any(|c| c.is_ascii_uppercase() || c.is_ascii_lowercase())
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

/// Claude Desktop's `claude_desktop_config.json` does not document `${VAR}`
/// expansion; its Desktop Extensions store fields marked `sensitive` in the
/// OS keychain.
static CLAUDE_DESKTOP_ADVICE: SecretAdvice = SecretAdvice {
    reference: "",
    store: "a Claude Desktop Extension field marked sensitive (stored in your OS keychain)",
    confidence: Confidence::High,
};

/// Advice for one file when an agent has two client surfaces with different
/// secret syntax. Claude Code (the `claude` row's default) expands `${VAR}`
/// in `~/.claude.json`; Claude Desktop's `claude_desktop_config.json` does
/// not, so it gets its own advice. Match the file name, not the directory:
/// the three platforms put the same name in different roots.
fn source_advice(agent: &str, file: &str) -> Option<&'static SecretAdvice> {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    if agent == "claude" && name == "claude_desktop_config.json" {
        Some(&CLAUDE_DESKTOP_ADVICE)
    } else {
        None
    }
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
            // gptme reads `[env]` values as env fallbacks; it does not expand
            // a `${VAR}` reference written in the file.
            reference: "",
            store: "~/.config/gptme/credentials.toml (written by gptme /account setup) or your environment",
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
    (
        "cody",
        SecretAdvice {
            reference: "${VAR}",
            store: "your environment",
            confidence: Confidence::High,
        },
    ),
    (
        "t3code",
        SecretAdvice {
            reference: "${NAME}",
            store: "the T3 Code secret store",
            confidence: Confidence::High,
        },
    ),
    // FreeMilk keeps MCP sign-in tokens and API keys in the macOS Keychain
    // (IntegrationSecretStore); the integrations file holds no reference syntax
    // of its own, so a literal in it belongs in the Integrations tab instead.
    (
        "freemilk",
        SecretAdvice {
            reference: "",
            store: "FreeMilk's Integrations tab (kept in the macOS Keychain)",
            confidence: Confidence::High,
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
    match agent.and_then(|id| source_advice(id, file).or_else(|| secret_advice(id))) {
        Some(advice)
            if advice.confidence == Confidence::High && !advice.reference.is_empty() =>
        {
            text.push_str(&format!(
                " Replace the value in {file} with {} and set the variable in your environment (or {}).",
                advice.reference, advice.store
            ));
        }
        Some(advice) if advice.confidence == Confidence::High => {
            text.push_str(&format!(
                " Remove the value from {file} and keep the key in {} instead.",
                advice.store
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
            if let Some(value_rest) = value_trimmed.strip_prefix('"')
                && let Some(value_end) = value_rest.find('"')
            {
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

/// A token value that can be written into an HTTP header (or a curl config
/// line) as one line: no CR/LF that would end it and start another.
pub(crate) fn header_value_ok(value: &str) -> bool {
    !value.contains('\r') && !value.contains('\n')
}

/// The credential-bearing parts of a URL, replaced: userinfo in the authority
/// (`scheme://user:token@host`), credential-shaped query values, and the path
/// of a capability URL, whose path is the credential. A URL with none of these
/// is returned unchanged, and an `@` in the path is left alone.
pub fn redact_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let mut clean = match rest[..authority_end].rfind('@') {
        Some(at) if at > 0 => format!("{scheme}://{REDACTED}{}", &rest[at..]),
        _ => url.to_string(),
    };
    // A signed URL carries its grant in the query. The one query rule keeps the
    // parameter names and replaces credential-shaped values.
    if clean.contains('?') {
        clean = redact_query_pairs(&clean);
    }
    // A capability URL's path is the credential, and its query is part of the
    // same grant: keep the host readable so the service is identifiable, hide
    // the rest of the tail.
    for (needle, _) in CAPABILITY_HOSTS {
        if let Some(at) = clean.find(needle) {
            let start = at + needle.len();
            let end = clean[start..]
                .find(['#', ' ', '"'])
                .map(|offset| start + offset)
                .unwrap_or(clean.len());
            if end > start {
                clean.replace_range(start..end, REDACTED);
            }
            break;
        }
    }
    clean
}

/// Every URL on the line, with its credential-bearing parts replaced. The
/// spans are found by scheme so a credential inside prose or JSON is covered.
fn redact_urls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        // The scheme starts after the last character that cannot be part of
        // one, so the span covers `postgres` in `"url":"postgres://…`. The
        // walk advances by the character's byte length: a multi-byte character
        // before the scheme must not be cut in half.
        let scheme_start = rest[..at]
            .char_indices()
            .rev()
            .find(|&(_, ch)| !(ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.')))
            .map(|(index, ch)| index + ch.len_utf8())
            .unwrap_or(0);
        // The URL ends at the first delimiter that cannot be inside one: a
        // quote, a bracket, a comma or whitespace.
        let end = rest[at + 3..]
            .find(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | ',' | '}' | ']' | ')'))
            .map(|offset| at + 3 + offset)
            .unwrap_or(rest.len());
        out.push_str(&rest[..scheme_start]);
        out.push_str(&redact_url(&rest[scheme_start..end]));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn redact_line(line: &str) -> String {
    let line = redact_json_pairs(line);
    let line = redact_query_pairs(&line);
    let line = redact_urls(&line);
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

    // 2. A credential by shape anywhere on the line. Every occurrence is
    //    considered: a decoy earlier in the line must not hide a later token.
    let mut out = line.to_string();
    for scheme in ["Bearer ", "Basic "] {
        let mut search = 0;
        while let Some(offset) = out[search..].find(scheme) {
            let index = search + offset;
            let start = index + scheme.len();
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',' || c == '}')
                .map(|offset| start + offset)
                .unwrap_or(out.len());
            if end > start {
                out.replace_range(start..end, REDACTED);
                search = start + REDACTED.len();
            } else {
                search = start;
            }
        }
    }
    for prefix in SECRET_PREFIXES.iter().filter(|p| !p.ends_with(' ')) {
        let mut search = 0;
        while let Some(offset) = out[search..].find(prefix) {
            let index = search + offset;
            // A prefix only counts at the start of a value. Without this, a path
            // containing "sk-" inside a word lost its tail to redaction.
            let starts_value = index == 0
                || matches!(
                    out[..index].chars().next_back(),
                    Some(' ' | '"' | '\'' | '=' | ':' | '(' | '[' | '/' | ',')
                );
            if !starts_value {
                search = index + prefix.len();
                continue;
            }
            let end = out[index..]
                .find(|c: char| {
                    c.is_whitespace() || c == '"' || c == '\'' || c == ',' || c == '}' || c == ']'
                })
                .map(|offset| index + offset)
                .unwrap_or(out.len());
            // Keep the prefix when it is part of the visible key so the redaction
            // still reads as a credential; drop the tail entirely.
            out.replace_range(index + prefix.len()..end, REDACTED);
            search = index + prefix.len() + REDACTED.len();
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

    /// A URL credential is a credential in prose and JSON too, not only in the
    /// dedicated `url` column.
    #[test]
    fn url_userinfo_is_redacted_in_a_snippet() {
        let out = redact_text(r#"{"url":"postgres://user:hunter2@db.example/app"}"#);
        assert!(!out.contains("hunter2"), "{out}");
        assert!(out.contains(REDACTED), "{out}");
    }

    /// The host stays so the service is identifiable; the path is the secret.
    #[test]
    fn a_capability_url_hides_its_path() {
        let out = redact_text("https://hooks.slack.com/services/T0/B0/xyz");
        assert!(!out.contains("xyz"), "{out}");
        assert!(out.contains("hooks.slack.com/services/"), "{out}");
    }

    #[test]
    fn a_benign_url_is_unchanged() {
        let url = "https://example.com/a?mode=fast";
        assert_eq!(redact_text(url), url);
    }

    /// The backwards walk for a scheme stops on a character boundary: a URL
    /// right after a multi-byte character must not panic on a mid-char slice.
    #[test]
    fn a_url_after_a_multibyte_character_is_redacted() {
        let out = redact_text("⟨x⟩https://user:hunter2@host/app");
        assert!(!out.contains("hunter2"), "{out}");
        assert!(out.contains("https://"), "{out}");
    }

    #[test]
    fn a_url_credential_is_a_plaintext_secret() {
        assert!(!find_plaintext("DATABASE_URL=postgres://user:hunter2@db.example/app").is_empty());
    }

    #[test]
    fn prefix_only_matches_at_a_value_start() {
        let line = "path = \"/Users/me/task-skill/thing\"";
        assert_eq!(redact_text(line), line);
        let token = "Authorization: Bearer sk-ant-1234567890abcdef";
        assert!(!redact_text(token).contains("1234567890abcdef"));
        assert!(redact_text(token).contains(REDACTED));
    }

    /// Every occurrence on a line, not only the first: a second token is still
    /// a token.
    #[test]
    fn two_tokens_on_one_line_are_both_redacted() {
        let raw = r#"args: ["sk-first0000", "sk-second0000"]"#;
        let out = redact_text(raw);
        assert!(!out.contains("sk-first0000"), "{out}");
        assert!(!out.contains("sk-second0000"), "{out}");
        assert_eq!(out.matches(REDACTED).count(), 2, "{out}");
    }

    /// An in-word `sk-` decoy before the real token must not stop the scan.
    #[test]
    fn an_in_word_decoy_does_not_hide_a_later_token() {
        let raw = "/Users/me/task-skill/x sk-live-abcdef";
        let out = redact_text(raw);
        assert!(out.contains("/Users/me/task-skill/x"), "{out}");
        assert!(!out.contains("sk-live-abcdef"), "{out}");
    }

    /// Detection sees the later token too, not only the decoy.
    #[test]
    fn shape_detection_sees_a_second_token() {
        let hits = find_plaintext("env: /Users/me/task-skill/x sk-live-abcdef");
        assert!(!hits.is_empty(), "the real token after the decoy is found");
    }

    /// A webhook path is the credential even when the key name says nothing.
    #[test]
    fn capability_urls_are_detected() {
        let hits = find_plaintext("webhook: https://hooks.slack.com/services/T000/B000/xxxx");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "slack webhook");
        assert!(find_plaintext("see: https://example.com/services/x").is_empty());
        assert!(find_plaintext("bot: https://api.telegram.org/bot123:abc").len() == 1);
    }

    /// A bare `key` carries no qualifier, so only an opaque value counts.
    #[test]
    fn a_bare_key_is_a_credential_only_for_an_opaque_value() {
        assert!(is_secret("key", "AbC123dEf456gHi789jKl012"));
        assert!(!is_secret("key", "draft"));
        assert!(!is_secret("key", "/Users/me/project2/x"));
    }

    /// The text redactor still treats a path segment as redactable, while the
    /// detector refuses it: the two sets differ on purpose.
    #[test]
    fn a_path_segment_is_redacted_as_text_but_not_detected() {
        let raw = "~/models/sk-abc123/weights";
        let out = redact_text(raw);
        assert!(out.contains("~/models/"), "{out}");
        assert!(!out.contains("abc123"), "{out}");
        assert!(find_plaintext(raw).is_empty());
    }

    /// One URL redactor: authority userinfo and credential query values, with
    /// an `@` in a path left alone.
    #[test]
    fn a_url_keeps_its_shape_and_loses_its_grant() {
        let out = redact_url("https://user:pass@example.com/mcp?api_key=opaque&mode=fast");
        assert!(out.starts_with("https://"), "{out}");
        assert!(!out.contains("user:pass"), "{out}");
        assert!(!out.contains("opaque"), "{out}");
        assert!(out.contains("mode=fast"), "{out}");
        assert_eq!(
            redact_url("https://example.com/a@b"),
            "https://example.com/a@b"
        );
    }

    #[test]
    fn a_token_with_a_line_break_is_refused() {
        assert!(header_value_ok("plain-token-123"));
        assert!(!header_value_ok("token\r\nX-Injected: 1"));
        assert!(!header_value_ok("token\nX-Injected: 1"));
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

    /// A documentation URL with placeholder userinfo is not a credential.
    /// `<username>:<token>@github.com` was reported from a real SKILL.md.
    #[test]
    fn a_url_with_placeholder_userinfo_is_not_a_credential() {
        for text in [
            "git remote set-url origin https://<username>:<token>@github.com/<owner>/<repo>.git",
            "DATABASE_URL=postgres://<user>:<password>@db.example/app",
            "postgres://${USER}:${PASS}@db.example/app",
            "remote: https://user:<token>@github.com/org/repo.git",
            "remote: https://your-user:your-token@github.com/org/repo.git",
        ] {
            assert!(
                find_plaintext(text).is_empty(),
                "{text} -> {:?}",
                find_plaintext(text)
            );
        }
    }

    /// A literal userinfo on the same URL shape stays a credential.
    #[test]
    fn a_url_with_literal_userinfo_is_still_a_credential() {
        for text in [
            "git remote set-url origin https://user:hunter2@github.com/org/repo.git",
            "DATABASE_URL=postgres://user:hunter2@db.example/app",
        ] {
            assert!(
                !find_plaintext(text).is_empty(),
                "{text} should be a credential"
            );
        }
    }

    /// A sed expression that matches a URL is a pattern, not a credential.
    #[test]
    fn a_url_pattern_in_a_shell_expression_is_not_a_credential() {
        for text in [
            "grep \"github.com\" ~/.git-credentials | sed 's|https://[^:]*:\\([^@]*\\)@.*|\\1|'",
            "GITHUB_TOKEN=$(sed 's|https://[^:]*:\\([^@]*\\)@.*|\\1|')",
        ] {
            assert!(
                find_plaintext(text).is_empty(),
                "{text} -> {:?}",
                find_plaintext(text)
            );
        }
    }

    /// A query parameter that is an environment reference is not a credential.
    #[test]
    fn a_placeholder_query_parameter_is_not_a_credential() {
        for text in [
            "curl \"https://tenor.googleapis.com/v2/search?q=x&key=${TENOR_API_KEY}\"",
            "https://example.com/api?token=<token>",
        ] {
            assert!(
                find_plaintext(text).is_empty(),
                "{text} -> {:?}",
                find_plaintext(text)
            );
        }
        assert!(!find_plaintext("https://example.com/api?key=abc123opaque").is_empty());
    }

    /// A literal credential in an IPv6 URL and a one-letter user are still
    /// credentials: the pattern and placeholder guards must not hide them.
    #[test]
    fn a_literal_ipv6_and_short_userinfo_are_still_credentials() {
        for text in [
            "postgres://user:hunter2@[::1]:5432/db",
            "postgres://u:hunter2@db.example/app",
        ] {
            assert!(
                !find_plaintext(text).is_empty(),
                "{text} should be a credential"
            );
        }
    }

    /// A heading or sentence that starts with a scheme word is prose, not an
    /// authorization header.
    #[test]
    fn a_prose_line_that_starts_with_a_scheme_word_is_not_a_credential() {
        for text in [
            "### Basic Generation",
            "# Basic spectrogram",
            "### Basic Authentication",
            "Use Basic authentication for this endpoint.",
        ] {
            assert!(
                find_plaintext(text).is_empty(),
                "{text} -> {:?}",
                find_plaintext(text)
            );
        }
    }

    /// An auth scheme wraps a real credential as often as a placeholder: the
    /// value after the scheme decides, not the scheme itself.
    #[test]
    fn an_auth_scheme_credential_is_detected_but_a_placeholder_is_not() {
        for text in [
            "Authorization: Bearer abc123DEF456ghi789",
            "Authorization: Basic dXNlcjpwYXNz",
        ] {
            assert!(!find_plaintext(text).is_empty(), "{text}");
        }
        for text in [
            "Authorization: Bearer <token>",
            "Authorization: Bearer ${TOKEN}",
            "Authorization: Basic ${USER_PASS}",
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
    fn cody_advice_uses_an_environment_reference() {
        let advice = secret_advice("cody").expect("cody advice");
        assert!(matches!(advice.confidence, Confidence::High));
        assert_eq!(advice.reference, "${VAR}");
        let remediation = secret_remediation(Some("cody"), "~/.sourcegraph/cody_settings.json");
        assert!(remediation.contains("${VAR}"), "{remediation}");
    }

    #[test]
    fn t3code_advice_uses_an_environment_reference() {
        let advice = secret_advice("t3code").expect("t3code advice");
        assert!(matches!(advice.confidence, Confidence::High));
        assert_eq!(advice.reference, "${NAME}");
        let remediation = secret_remediation(Some("t3code"), "~/.t3/userdata/settings.json");
        assert!(remediation.contains("${NAME}"), "{remediation}");
    }

    #[test]
    fn freemilk_advice_points_at_the_integrations_tab() {
        let advice = secret_advice("freemilk").expect("freemilk advice");
        assert!(matches!(advice.confidence, Confidence::High));
        assert_eq!(advice.reference, "");
        assert!(advice.store.contains("Keychain"), "{}", advice.store);
        let remediation = secret_remediation(Some("freemilk"), "~/.freemilk.json");
        assert!(!remediation.contains("${"), "{remediation}");
        assert!(remediation.contains("Integrations tab"), "{remediation}");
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

    #[test]
    fn claude_desktop_advice_does_not_recommend_var_expansion() {
        for file in [
            "~/Library/Application Support/Claude/claude_desktop_config.json",
            "~/.config/Claude/claude_desktop_config.json",
            "~\\AppData\\Roaming\\Claude\\claude_desktop_config.json",
        ] {
            let remediation = secret_remediation(Some("claude"), file);
            assert!(remediation.starts_with("Rotate this credential first"));
            assert!(!remediation.contains("${"), "{file}: {remediation}");
            assert!(remediation.contains("Desktop Extension"), "{remediation}");
            assert!(remediation.contains("OS keychain"), "{remediation}");
        }

        let code = secret_remediation(Some("claude"), "~/.claude.json");
        assert!(
            code.contains("${VAR}"),
            "Claude Code keeps its reference: {code}"
        );
    }
}
