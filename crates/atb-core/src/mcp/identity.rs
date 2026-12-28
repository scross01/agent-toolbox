//! Server identity: the key the MCP matrix groups rows by, plus a compact
//! redaction-safe label that tells two same-named servers apart.
//!
//! A declared name is a label each agent chooses, not an identity. A remote
//! server is identified by its normalised endpoint, a stdio server by its
//! launcher package or script, and only a SHA-256 prefix of that input is
//! serialised. A URL query, userinfo or credential therefore never reaches the
//! model, and two aliases of one server merge into one row.

use crate::model::Transport;
use crate::secrets;
use sha2::{Digest, Sha256};

pub(super) struct ServerIdentity {
    pub id: String,
    pub subtitle: String,
}

/// First 32 hex characters (128 bits) of the digest.
fn hash(prefix: &str, input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let hex: String = digest
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{prefix}:{hex}")
}

/// Compute one declaration's identity and its UI-safe disambiguator from the
/// same parsed shape, so the two can never disagree. The raw `command`, `args`
/// and `url` are still unredacted here: the subtitle is redacted before it is
/// returned, and the id is only a hash.
pub(super) fn describe(
    transport: Transport,
    command: Option<&str>,
    args: &[String],
    url: Option<&str>,
    name: &str,
    source_display: &str,
) -> ServerIdentity {
    let lower_name = name.to_lowercase();
    if transport == Transport::InProcess {
        let id = hash(
            "in-process",
            &format!("in-process\0{source_display}\0{lower_name}"),
        );
        return ServerIdentity {
            id,
            subtitle: "in-process".to_string(),
        };
    }
    if let Some(url) = url {
        return match normalize_url(url) {
            Some(normalized) => ServerIdentity {
                id: hash("remote", &format!("remote\0{normalized}")),
                subtitle: remote_subtitle(url),
            },
            None => ServerIdentity {
                id: hash("remote-raw", &format!("remote-raw\0{}", url.trim())),
                subtitle: "remote".to_string(),
            },
        };
    }
    if let Some(command) = command {
        return stdio_identity(command, args);
    }
    ServerIdentity {
        id: hash(
            "loose",
            &format!(
                "loose\0{}\0{source_display}\0{lower_name}",
                transport.label()
            ),
        ),
        subtitle: transport.label().to_string(),
    }
}

/// Scheme, host, non-default port and exact path: lowercased scheme and host,
/// userinfo, query, fragment, default port and trailing slash dropped. The path
/// keeps every segment, including a version segment like `/v2/mcp`. An env
/// template has no normalised form.
fn normalize_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let (scheme, rest) = raw.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let hostport = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = match hostport.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (hostport, None),
    };
    if host.is_empty() || host.contains('{') {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let default_port = matches!(
        (scheme.as_str(), port),
        ("https", Some("443")) | ("http", Some("80"))
    );
    let authority = match (port, default_port) {
        (Some(port), false) => format!("{host}:{port}"),
        _ => host,
    };
    let mut path = &rest[authority_end..];
    if let Some(cut) = path.find(['?', '#']) {
        path = &path[..cut];
    }
    if path.contains('{') {
        return None;
    }
    let path = path.trim_end_matches('/');
    Some(format!("{scheme}://{authority}{path}"))
}

/// Host and path of the redacted URL: no scheme, no userinfo, no query. A
/// capability host keeps its path hidden by `redact_url`, and the result always
/// passes through the text redactor.
fn remote_subtitle(raw: &str) -> String {
    let redacted = secrets::redact_url(raw.trim());
    let rest = redacted
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(&redacted);
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let mut path = &rest[authority_end..];
    if let Some(cut) = path.find(['?', '#']) {
        path = &path[..cut];
    }
    let label = secrets::redact_text(&format!("{host}{}", path.trim_end_matches('/')));
    let label = label.trim();
    if label.is_empty() {
        "remote".to_string()
    } else {
        label.to_string()
    }
}

const INTERPRETERS: &[&str] = &[
    "node", "nodejs", "bun", "deno", "python", "python3", "ruby", "java",
];

const LAUNCHER_VALUE_FLAGS: &[&str] = &["--cache", "--registry", "--userconfig", "--node-options"];

fn stdio_identity(command: &str, args: &[String]) -> ServerIdentity {
    let base = basename(command);
    let lower = base.to_ascii_lowercase();
    let launcher = match lower.as_str() {
        "npx" | "bunx" | "uvx" => Some(0),
        "pnpm" | "yarn" => args
            .first()
            .filter(|arg| matches!(arg.as_str(), "dlx" | "exec"))
            .map(|_| 1),
        "pipx" | "uv" | "deno" => args.first().filter(|arg| arg.as_str() == "run").map(|_| 1),
        _ => None,
    };
    if let Some(start) = launcher {
        return launcher_identity(&base, &args[start..]);
    }
    if INTERPRETERS.contains(&lower.as_str())
        && let Some(script) = interpreter_script(args)
    {
        return ServerIdentity {
            id: hash("stdio", &format!("stdio\0interpreter\0{base}\0{script}")),
            subtitle: redact_subtitle(&format!("{base} {script}")),
        };
    }
    ServerIdentity {
        id: hash("stdio", &format!("stdio\0command\0{base}")),
        subtitle: redact_subtitle(&base),
    }
}

/// `npx`, `uvx`, `pnpm dlx`, `uv run` …: the package or script argument names
/// the server, while launcher flags and a version suffix do not. With
/// `-p`/`--package`, the first positional executable is part of the identity.
fn launcher_identity(base: &str, args: &[String]) -> ServerIdentity {
    let mut package: Option<String> = None;
    let mut positional: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        let token = args[index].as_str();
        if token == "--" {
            positional = args.get(index + 1).cloned();
            break;
        }
        if token == "-p" || token == "--package" {
            if let Some(value) = args.get(index + 1) {
                package = Some(value.clone());
            }
            index += 2;
            continue;
        }
        if let Some(value) = token.strip_prefix("--package=") {
            package = Some(value.to_string());
            index += 1;
            continue;
        }
        if LAUNCHER_VALUE_FLAGS.contains(&token) {
            index += 2;
            continue;
        }
        if token.starts_with('-') {
            index += 1;
            continue;
        }
        positional = Some(token.to_string());
        break;
    }
    let (package, script) = match (package, positional) {
        (Some(package), script) => (
            Some(normalize_package(&package)),
            script.map(|value| normalize_package(&value)),
        ),
        (None, Some(package)) => (Some(normalize_package(&package)), None),
        (None, None) => (None, None),
    };
    let Some(package) = package else {
        return ServerIdentity {
            id: hash("stdio", &format!("stdio\0command\0{base}")),
            subtitle: redact_subtitle(base),
        };
    };
    let id = match &script {
        Some(script) => hash(
            "stdio",
            &format!("stdio\0launcher\0{base}\0{package}\0{script}"),
        ),
        None => hash("stdio", &format!("stdio\0launcher\0{base}\0{package}")),
    };
    let mut label = format!("{base} {package}");
    if let Some(script) = &script {
        label.push(' ');
        label.push_str(script);
    }
    ServerIdentity {
        id,
        subtitle: redact_subtitle(&label),
    }
}

/// `pkg@latest` and `pkg@1.2.3` both become `pkg`; `@scope/name@1.0` keeps
/// `@scope/name`.
fn normalize_package(value: &str) -> String {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix('@') {
        match rest.find('@') {
            Some(at) => format!("@{}", &rest[..at]),
            None => value.to_string(),
        }
    } else {
        match value.find('@') {
            Some(at) => value[..at].to_string(),
            None => value.to_string(),
        }
    }
}

/// `node`, `python`, `java` …: `-m`/`--module` names the module, `-c`/`-e`
/// runs inline code with no script, and the first remaining non-flag token is
/// the script or jar. None means the command falls back to its basename.
fn interpreter_script(args: &[String]) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        let token = args[index].as_str();
        if token == "-m" || token == "--module" {
            return args.get(index + 1).cloned();
        }
        if token == "-c" || token == "-e" || token == "--eval" {
            return None;
        }
        if token.starts_with('-') {
            index += 1;
            continue;
        }
        return Some(token.to_string());
    }
    None
}

fn basename(command: &str) -> String {
    let command = command.trim();
    let base = command.rsplit(['/', '\\']).next().unwrap_or(command);
    let lower = base.to_ascii_lowercase();
    for extension in [".exe", ".cmd", ".bat"] {
        if lower.ends_with(extension) && base.len() > extension.len() {
            return base[..base.len() - extension.len()].to_string();
        }
    }
    base.to_string()
}

fn redact_subtitle(text: &str) -> String {
    let redacted = secrets::redact_text(text);
    let trimmed = redacted.trim();
    if trimmed.is_empty() {
        "stdio".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn remote(url: &str) -> ServerIdentity {
        describe(Transport::Http, None, &[], Some(url), "s", "~/.mcp.json")
    }

    fn stdio(command: &str, args: &[&str]) -> ServerIdentity {
        describe(
            Transport::Stdio,
            Some(command),
            &owned(args),
            None,
            "s",
            "~/.mcp.json",
        )
    }

    #[test]
    fn one_url_with_different_spellings_is_one_remote_identity() {
        let base = remote("https://mcp.example.com/mcp");
        for spelling in [
            "HTTPS://MCP.EXAMPLE.COM/mcp",
            "https://mcp.example.com:443/mcp",
            "https://mcp.example.com/mcp/",
            "https://mcp.example.com/mcp?mode=fast",
            "https://mcp.example.com/mcp#section",
            "https://user:pass@mcp.example.com/mcp",
            "  https://mcp.example.com/mcp  ",
        ] {
            assert_eq!(remote(spelling).id, base.id, "{spelling}");
        }
        assert_eq!(base.subtitle, "mcp.example.com/mcp");
        let sse = describe(
            Transport::Sse,
            None,
            &[],
            Some("https://mcp.example.com/mcp"),
            "s",
            "~/.mcp.json",
        );
        assert_eq!(sse.id, base.id);
    }

    #[test]
    fn the_path_is_part_of_the_remote_identity() {
        assert_ne!(
            remote("https://mcp.example.com/v2/mcp").id,
            remote("https://mcp.example.com/mcp").id
        );
        assert!(
            remote("https://mcp.example.com/v2/mcp")
                .subtitle
                .ends_with("/v2/mcp")
        );
        assert_eq!(
            remote("https://mcp.example.com/mcp?tenant=alpha").id,
            remote("https://mcp.example.com/mcp").id
        );
    }

    #[test]
    fn the_identity_and_subtitle_never_carry_a_secret() {
        let http = remote("https://user:pass-secret@example.com/mcp?token=querysecret123");
        assert!(!http.id.contains("querysecret123"));
        assert!(!http.id.contains("pass-secret"));
        assert_eq!(http.subtitle, "example.com/mcp");
        assert!(!http.subtitle.contains("querysecret123"));
        assert!(!http.subtitle.contains("pass-secret"));

        let capability = remote("https://discord.com/api/webhooks/123/secret-token");
        assert!(!capability.id.contains("secret-token"));
        assert!(!capability.subtitle.contains("secret-token"));
        assert!(!capability.subtitle.contains("/123/"));
        assert!(capability.subtitle.starts_with("discord.com/api/webhooks/"));

        let script = stdio("node", &["/app/sk-fixture-token-99887766"]);
        assert!(!script.id.contains("sk-fixture-token-99887766"));
        assert!(!script.subtitle.contains("sk-fixture-token-99887766"));
        assert!(script.subtitle.contains("redacted"), "{}", script.subtitle);
    }

    #[test]
    fn an_unparseable_url_falls_back_to_the_raw_trimmed_value() {
        let identity = remote("  not a url  ");
        assert!(identity.id.starts_with("remote-raw:"));
        assert_eq!(identity.subtitle, "remote");
        assert_eq!(identity.id, remote("not a url").id);
        let template = remote("https://${HOST}/mcp");
        assert!(template.id.starts_with("remote-raw:"));
        assert_eq!(template.subtitle, "remote");
    }

    #[test]
    fn npx_package_versions_and_flags_are_one_identity() {
        let base = stdio("npx", &["-y", "@upstash/context7-mcp"]);
        assert_eq!(base.subtitle, "npx @upstash/context7-mcp");
        for args in [
            &["@upstash/context7-mcp@latest"][..],
            &["@upstash/context7-mcp@1.2.0"][..],
            &["--yes", "@upstash/context7-mcp"][..],
            &["--", "@upstash/context7-mcp"][..],
        ] {
            assert_eq!(stdio("npx", args).id, base.id, "{args:?}");
        }
        assert_ne!(
            stdio("npx", &["-y", "@modelcontextprotocol/server-brave-search"]).id,
            base.id
        );
    }

    #[test]
    fn package_flag_keeps_the_executable_in_the_identity() {
        let first = stdio("npx", &["-y", "-p", "@scope/pkg", "some-bin"]);
        let long = stdio("npx", &["--package=@scope/pkg", "some-bin"]);
        assert_eq!(first.id, long.id);
        assert_eq!(first.subtitle, "npx @scope/pkg some-bin");
        assert_ne!(
            stdio("npx", &["-y", "-p", "@scope/pkg", "other-bin"]).id,
            first.id
        );
        assert_ne!(
            stdio("npx", &["-y", "@scope/pkg"]).id,
            stdio("npx", &["-y", "-p", "@scope/pkg", "some-bin"]).id
        );
    }

    #[test]
    fn launchers_other_than_npx_use_their_package() {
        assert_ne!(
            stdio("uv", &["run", "mcp-server-fetch"]).id,
            stdio("uv", &["run", "other-server"]).id
        );
        assert_eq!(
            stdio("uv", &["run", "mcp-server-fetch"]).subtitle,
            "uv mcp-server-fetch"
        );
        assert_eq!(
            stdio("pnpm", &["dlx", "mcp-server-fetch"]).subtitle,
            "pnpm mcp-server-fetch"
        );
        assert_ne!(
            stdio("pnpm", &["dlx", "mcp-server-fetch"]).id,
            stdio("pnpm", &["dlx", "other-server"]).id
        );
        // Without its subcommand, pnpm is a generic command.
        let plain = stdio("pnpm", &["install"]);
        assert_eq!(plain.subtitle, "pnpm");
        assert_eq!(stdio("pnpm", &["exec", "pkg"]).subtitle, "pnpm pkg");
    }

    #[test]
    fn a_launcher_without_a_package_falls_back_to_its_basename() {
        let version = stdio("npx", &["--version"]);
        assert_eq!(version.subtitle, "npx");
        assert_eq!(
            version.id,
            describe(Transport::Stdio, Some("npx"), &[], None, "s", "~/.mcp.json").id
        );
    }

    #[test]
    fn a_command_path_or_extension_does_not_split_an_identity() {
        assert_eq!(
            stdio("/opt/homebrew/bin/npx", &["-y", "pkg"]).id,
            stdio("npx", &["-y", "pkg"]).id
        );
        assert_eq!(
            stdio("C:\\Tools\\npx.cmd", &["-y", "pkg"]).id,
            stdio("npx", &["-y", "pkg"]).id
        );
        assert_eq!(stdio("node.exe", &["server.js"]).subtitle, "node server.js");
    }

    #[test]
    fn interpreter_scripts_are_part_of_the_identity() {
        assert_ne!(
            stdio("node", &["/a/server.js", "--port", "1"]).id,
            stdio("node", &["/b/server.js"]).id
        );
        assert_eq!(
            stdio("node", &["/a/server.js", "--port", "1"]).id,
            stdio("node", &["/a/server.js", "--port", "2"]).id
        );
        assert_ne!(
            stdio("python", &["-m", "mcp_server_fetch"]).id,
            stdio("python", &["-m", "mcp_server_time"]).id
        );
        assert_eq!(
            stdio("python", &["-m", "mcp_server_fetch"]).subtitle,
            "python mcp_server_fetch"
        );
        let inline = stdio("node", &["-e", "inline code"]);
        assert_eq!(inline.subtitle, "node");
        assert_eq!(inline.id, stdio("node", &["-e", "other code"]).id);
        assert_eq!(inline.id, stdio("node", &[]).id);
        assert_eq!(
            stdio("java", &["-jar", "/opt/app.jar"]).subtitle,
            "java /opt/app.jar"
        );
    }

    #[test]
    fn generic_stdio_commands_ignore_their_args() {
        assert_eq!(
            stdio("run", &["--mode", "fast"]).id,
            stdio("run", &["--mode", "slow"]).id
        );
        assert_eq!(stdio("run", &["--mode", "fast"]).subtitle, "run");
        let with_key = stdio("node", &["/a/server.js", "--api-key=secret-value"]);
        let without = stdio("node", &["/a/server.js"]);
        assert_eq!(with_key.id, without.id);
        assert_eq!(with_key.subtitle, without.subtitle);
        let space_key = stdio("run", &["--api-key", "secret-value"]);
        let plain = stdio("run", &[]);
        assert_eq!(space_key.id, plain.id);
        assert_eq!(space_key.subtitle, plain.subtitle);
    }

    #[test]
    fn in_process_rows_keep_their_source_and_fold_the_name_case() {
        let first = describe(
            Transport::InProcess,
            None,
            &[],
            None,
            "Memory",
            "~/.cherry/data.db",
        );
        let same = describe(
            Transport::InProcess,
            None,
            &[],
            None,
            "memory",
            "~/.cherry/data.db",
        );
        let other = describe(
            Transport::InProcess,
            None,
            &[],
            None,
            "Memory",
            "~/.other/data.db",
        );
        assert_eq!(first.id, same.id);
        assert_ne!(first.id, other.id);
        assert_eq!(first.subtitle, "in-process");
    }

    #[test]
    fn no_source_no_command_and_no_url_is_a_loose_identity() {
        let identity = describe(Transport::Stdio, None, &[], None, "Thing", "~/.x");
        assert!(identity.id.starts_with("loose:"));
        assert_eq!(identity.subtitle, "stdio");
        let other = describe(Transport::Stdio, None, &[], None, "Thing", "~/.y");
        assert_ne!(identity.id, other.id);
    }
}
