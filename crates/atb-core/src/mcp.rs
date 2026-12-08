//! MCP configuration readers.
//!
//! Each vendor keeps servers in its own shape. Everything is normalised into
//! `McpServer`, provenance is preserved, and secret-looking values are replaced
//! before the server leaves this module.

use crate::jsonc;
use crate::model::{Finding, FindingKind, McpServer, Probe, ProbeResult, Provenance, Transport};
use crate::registry::{self, McpFormat};
use crate::secrets;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

pub struct McpReadout {
    pub servers: Vec<McpServer>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
}

pub fn read_all() -> McpReadout {
    let mut out = McpReadout {
        servers: Vec::new(),
        findings: Vec::new(),
        probes: Vec::new(),
    };

    for source in registry::MCP_SOURCES
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        let display = crate::paths::display(&path);

        if !crate::paths::exists(&path) {
            out.probes.push(Probe {
                path: display,
                label: source.label.to_string(),
                result: ProbeResult::Absent,
                detail: None,
            });
            continue;
        }

        let raw = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                out.probes.push(Probe {
                    path: display.clone(),
                    label: source.label.to_string(),
                    result: ProbeResult::Unreadable,
                    detail: Some(err.to_string()),
                });
                out.findings.push(
                    Finding::new(
                        FindingKind::ConfigUnreadable,
                        format!("{} config cannot be read", source.label),
                        format!("{}: {err}", display),
                        Provenance::new(display.clone(), None),
                        None,
                    )
                    .about(source.owners.iter().copied()),
                );
                continue;
            }
        };

        out.probes.push(Probe {
            path: display.clone(),
            label: source.label.to_string(),
            result: ProbeResult::Found,
            detail: None,
        });

        let parsed = match source.format {
            McpFormat::Json | McpFormat::Jsonc => read_json(&raw, source.key),
            McpFormat::Toml => read_toml(&raw, source.key),
        };

        match parsed {
            Ok(servers) => publish(
                &mut out,
                servers,
                source.owners,
                registry::shared_readers(source.path.raw),
                &display,
                &raw,
                false,
            ),
            Err(detail) => {
                out.findings.push(
                    Finding::new(
                        FindingKind::ConfigUnparseable,
                        format!("{} config does not parse", source.label),
                        format!("{display}: {detail}. Its servers are unknown, not zero."),
                        Provenance::new(display.clone(), None),
                        None,
                    )
                    .about(source.owners.iter().copied()),
                );
            }
        }
    }

    // Applications that store their servers in a database rather than a file.
    for source in registry::MCP_DB_SOURCES
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        let display = crate::paths::display(&path);

        if !crate::paths::exists(&path) {
            out.probes.push(Probe {
                path: display,
                label: source.label.to_string(),
                result: ProbeResult::Absent,
                detail: Some(format!("`{}` table in the app database", source.table)),
            });
            continue;
        }

        match read_db(&path, source.table) {
            Ok(servers) => {
                out.probes.push(Probe {
                    path: display.clone(),
                    label: source.label.to_string(),
                    result: ProbeResult::Found,
                    detail: Some(format!("`{}` table in the app database", source.table)),
                });
                publish(&mut out, servers, source.owners, &[], &display, "", true);
            }
            Err(detail) => {
                out.probes.push(Probe {
                    path: display.clone(),
                    label: source.label.to_string(),
                    result: ProbeResult::Unreadable,
                    detail: Some(detail.clone()),
                });
                out.findings.push(
                    Finding::new(
                        FindingKind::ConfigUnreadable,
                        format!("{} database cannot be read", source.label),
                        format!("{display}: {detail}. Its servers are unknown, not zero."),
                        Provenance::new(display.clone(), None),
                        None,
                    )
                    .about(source.owners.iter().copied()),
                );
            }
        }
    }

    detect_divergence(&mut out.findings, &out.servers);
    out.servers
        .sort_by(|a, b| a.name.cmp(&b.name).then(a.agent.cmp(&b.agent)));
    out
}

fn detect_divergence(findings: &mut Vec<Finding>, servers: &[McpServer]) {
    let mut by_name: BTreeMap<&str, Vec<&McpServer>> = BTreeMap::new();
    for s in servers {
        by_name.entry(s.name.as_str()).or_default().push(s);
    }
    for (name, group) in by_name {
        if group.len() < 2 {
            continue;
        }
        let deltas = value_deltas(&group);
        if deltas.is_empty() {
            continue;
        }
        // One agent can declare the same server twice (two client files); name
        // it once in the finding.
        let mut agents: Vec<&str> = Vec::new();
        for server in &group {
            if !agents.contains(&server.agent.as_str()) {
                agents.push(server.agent.as_str());
            }
        }
        findings.push(
            Finding::new(
                FindingKind::McpDivergent,
                format!("{name} is defined differently across agents"),
                format!(
                    "Defined by {}; differs in {}.",
                    agents.join(", "),
                    deltas.join("; ")
                ),
                group[0].source.clone(),
                None,
            )
            .about(agents.iter().copied()),
        );
    }
}

/// Compare declarations of one server by their normalised config values. Every
/// agent writes a different format on disk, so the file (or its text) is never
/// part of this: only transport, command, args, URL, env and headers count.
fn value_deltas(group: &[&McpServer]) -> Vec<String> {
    let mut out = Vec::new();
    push_scalar(
        &mut out,
        "transport",
        group
            .iter()
            .map(|s| transport_word(s.transport).to_string()),
    );
    push_scalar(
        &mut out,
        "command",
        group.iter().map(|s| s.command.clone().unwrap_or_default()),
    );
    push_scalar(&mut out, "args", group.iter().map(|s| s.args.join(" ")));
    push_scalar(
        &mut out,
        "url",
        group.iter().map(|s| s.url.clone().unwrap_or_default()),
    );
    for (label, pick) in [
        ("env", env_of as fn(&McpServer) -> BTreeMap<String, String>),
        (
            "headers",
            headers_of as fn(&McpServer) -> BTreeMap<String, String>,
        ),
    ] {
        let keys: BTreeSet<String> = group.iter().flat_map(|s| pick(s).into_keys()).collect();
        let differing: Vec<String> = keys
            .into_iter()
            .filter(|key| {
                group
                    .iter()
                    .map(|s| pick(s).get(key).cloned())
                    .collect::<BTreeSet<_>>()
                    .len()
                    > 1
            })
            .collect();
        if !differing.is_empty() {
            out.push(format!("{label} ({})", differing.join(", ")));
        }
    }
    out
}

fn env_of(server: &McpServer) -> BTreeMap<String, String> {
    server.env.clone()
}

fn headers_of(server: &McpServer) -> BTreeMap<String, String> {
    server.headers.clone()
}

fn push_scalar(out: &mut Vec<String>, label: &str, values: impl IntoIterator<Item = String>) {
    let distinct: BTreeSet<String> = values.into_iter().collect();
    if distinct.len() > 1 {
        let shown: Vec<String> = distinct.iter().take(2).map(|v| brief(v)).collect();
        out.push(format!("{label} ({})", shown.join(" vs ")));
    }
}

/// Keep a value readable inside one finding line.
fn brief(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return "(none)".to_string();
    }
    if value.chars().count() > 44 {
        format!("{}…", value.chars().take(43).collect::<String>())
    } else {
        value.to_string()
    }
}

fn transport_word(transport: Transport) -> &'static str {
    match transport {
        Transport::Stdio => "stdio",
        Transport::Http => "http",
        Transport::Sse => "sse",
        Transport::InProcess => "in-process",
    }
}

fn secret_finding(server: &McpServer, display: &str, _raw: &str) -> Option<Finding> {
    if server.redacted.is_empty() {
        return None;
    }
    // Reuse the provenance the server already carries; a second naive lookup
    // produced wrong line numbers for TOML, where keys are unquoted.
    Some(
        Finding::new(
            FindingKind::SecretInPlaintext,
            format!("{} holds a plaintext credential", server.name),
            format!(
                "{} in {}. The value is redacted everywhere Agent Toolbox reports it.",
                server.redacted.join(", "),
                display
            ),
            server.source.clone(),
            None,
        )
        .about([server.agent.clone()]),
    )
}

/// Turn one parsed server list into rows: a plaintext-secret finding, plus one
/// entry per agent that loads the source. A disabled server is a port state,
/// never a finding.
fn publish(
    out: &mut McpReadout,
    parsed: Vec<(String, Entry)>,
    owners: &[&str],
    readers: &[&str],
    display: &str,
    raw: &str,
    read_only: bool,
) {
    for (name, entry) in parsed {
        let mut base = normalise(&name, entry, owners, readers, display, raw);
        base.read_only = read_only;
        if let Some(finding) = secret_finding(&base, display, raw) {
            out.findings.push(finding);
        }
        // A disabled server is a deliberate setting, not a fault: it is shown
        // as a port state in the matrix and never raised as a finding.
        // One row per agent that actually loads the source: its owners first,
        // then the tools that only read it.
        let mut attributed: Vec<McpServer> = owners
            .iter()
            .map(|agent| {
                let mut row = base.clone();
                row.agent = agent.to_string();
                row.shared = false;
                row
            })
            .collect();
        attributed.extend(readers.iter().map(|agent| {
            let mut row = base.clone();
            row.agent = agent.to_string();
            row.shared = true;
            row
        }));
        if attributed.is_empty() {
            // A shared source nobody reads still exists on disk.
            attributed.push(base);
        }
        out.servers.extend(attributed);
    }
}

/// Read servers out of an application's SQLite database. Opened read-only so a
/// scan can never checkpoint, vacuum or otherwise touch the app's own data.
fn read_db(path: &std::path::Path, table: &str) -> Result<Vec<(String, Entry)>, String> {
    use rusqlite::{Connection, OpenFlags};
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())?;

    let sql =
        format!("select name, command, args, env, headers, base_url, type, is_active from {table}");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<i64>>(7)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for row in rows {
        let (name, command, args, env, headers, url, kind, active) =
            row.map_err(|e| e.to_string())?;
        out.push((
            name,
            entry_from_db(command, args, env, headers, url, kind, active),
        ));
    }
    Ok(out)
}

/// The database columns are JSON text; anything that does not parse is treated
/// as empty rather than failing the whole table.
fn entry_from_db(
    command: Option<String>,
    args: Option<String>,
    env: Option<String>,
    headers: Option<String>,
    url: Option<String>,
    kind: Option<String>,
    active: Option<i64>,
) -> Entry {
    let mut e = Entry::new();
    e.command = command.filter(|c| !c.trim().is_empty());
    e.url = url.filter(|u| !u.trim().is_empty());
    if let Some(args) = args.as_deref().and_then(json_array) {
        e.args = args;
    }
    if let Some(env) = env.as_deref().and_then(json_object) {
        e.env = env;
    }
    if let Some(headers) = headers.as_deref().and_then(json_object) {
        e.headers = headers;
    }
    e.enabled = active.unwrap_or(1) != 0;
    e.transport = match kind.as_deref() {
        Some("stdio") => Some(Transport::Stdio),
        Some("sse") => Some(Transport::Sse),
        Some("streamableHttp") | Some("http") => Some(Transport::Http),
        Some("inMemory") => Some(Transport::InProcess),
        _ => None,
    };
    e
}

fn json_array(text: &str) -> Option<Vec<String>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let items = value.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
    )
}

fn json_object(text: &str) -> Option<BTreeMap<String, String>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let items = value.as_object()?;
    Some(
        items
            .iter()
            .map(|(k, v)| (k.clone(), json_scalar(v)))
            .collect(),
    )
}

/// Look a key up flat first, then as a dotted path, so sources that nest their
/// servers (`"mcp": {"servers": …}`) read the same as flat ones.
fn json_key<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    if let Some(found) = value.get(key) {
        return Some(found);
    }
    let mut current = value;
    for part in key.split('.') {
        current = current.get(part)?;
    }
    Some(current)
}

fn read_json(raw: &str, key: &str) -> Result<Vec<(String, Entry)>, String> {
    let value = jsonc::parse_jsonc(raw)?;
    let Some(map) = json_key(&value, key).and_then(|v| v.as_object()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (name, entry) in map {
        out.push((name.clone(), entry_from_json(entry)));
    }
    Ok(out)
}

fn read_toml(raw: &str, key: &str) -> Result<Vec<(String, Entry)>, String> {
    let doc: toml_edit::DocumentMut = raw
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    let Some(table) = doc.get(key).and_then(|i| i.as_table_like()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (name, item) in table.iter() {
        out.push((name.to_string(), entry_from_toml(item)));
    }
    Ok(out)
}

#[derive(Default)]
struct Entry {
    command: Option<String>,
    args: Vec<String>,
    env: BTreeMap<String, String>,
    url: Option<String>,
    headers: BTreeMap<String, String>,
    enabled: bool,
    transport: Option<Transport>,
}

impl Entry {
    fn new() -> Self {
        Self {
            enabled: true,
            ..Default::default()
        }
    }
}

fn entry_from_json(value: &serde_json::Value) -> Entry {
    let mut e = Entry::new();
    if let Some(obj) = value.as_object() {
        // Gemini CLI spells the endpoint `httpUrl`; others use `url`.
        e.url = ["url", "httpUrl", "serverUrl"]
            .iter()
            .find_map(|key| obj.get(*key).and_then(|v| v.as_str()))
            .map(str::to_string);
        e.command = match obj.get("command") {
            Some(serde_json::Value::String(s)) => Some(s.clone()),
            Some(serde_json::Value::Array(items)) => {
                let mut it = items.iter();
                let cmd = it.next().and_then(|v| v.as_str()).map(str::to_string);
                e.args = it.filter_map(|v| v.as_str().map(str::to_string)).collect();
                cmd
            }
            _ => None,
        };
        if let Some(args) = obj.get("args").and_then(|v| v.as_array()) {
            e.args = args
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
        }
        // `env` is the common spelling; OpenCode and the configs derived from it
        // (Kilo, MiMoCode) call the same map `environment`. Reading only `env`
        // showed those servers without the variables that hold their credentials.
        if let Some(env) = ["env", "environment"]
            .iter()
            .find_map(|key| obj.get(*key).and_then(|v| v.as_object()))
        {
            for (k, v) in env {
                e.env.insert(k.clone(), json_scalar(v));
            }
        }
        if let Some(headers) = obj.get("headers").and_then(|v| v.as_object()) {
            for (k, v) in headers {
                e.headers.insert(k.clone(), json_scalar(v));
            }
        }
        e.enabled = match obj.get("enabled").and_then(|v| v.as_bool()) {
            Some(b) => b,
            None => !obj
                .get("disabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        };
        if let Some(kind) = obj.get("type").and_then(|v| v.as_str()) {
            e.transport = match kind {
                "sse" => Some(Transport::Sse),
                "remote" | "http" | "streamable-http" => Some(Transport::Http),
                "local" | "stdio" => Some(Transport::Stdio),
                _ => None,
            };
        }
        if e.url.is_some() && e.transport.is_none() {
            e.transport = Some(Transport::Http);
        }
    }
    e
}

fn json_scalar(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn entry_from_toml(item: &toml_edit::Item) -> Entry {
    let mut e = Entry::new();
    if let Some(t) = item.as_table_like() {
        e.url = t.get("url").and_then(|i| i.as_str()).map(str::to_string);
        e.command = t
            .get("command")
            .and_then(|i| i.as_str())
            .map(str::to_string);
        if let Some(arr) = t.get("args").and_then(|i| i.as_array()) {
            e.args = arr
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
        }
        if let Some(env) = t.get("env").and_then(|i| i.as_table_like()) {
            for (k, v) in env.iter() {
                e.env
                    .insert(k.to_string(), v.as_str().unwrap_or_default().to_string());
            }
        }
        if let Some(headers) = t.get("http_headers").and_then(|i| i.as_table_like()) {
            for (k, v) in headers.iter() {
                e.headers
                    .insert(k.to_string(), v.as_str().unwrap_or_default().to_string());
            }
        }
        if let Some(b) = t.get("enabled").and_then(|i| i.as_bool()) {
            e.enabled = b;
        }
        if t.get("url").is_some() {
            e.transport = Some(Transport::Http);
        }
    }
    e
}

fn normalise(
    name: &str,
    entry: Entry,
    owners: &[&str],
    readers: &[&str],
    display: &str,
    raw: &str,
) -> McpServer {
    let mut redacted = Vec::new();
    let mut env = BTreeMap::new();
    for (k, v) in entry.env {
        if secrets::is_secret(&k, &v) {
            redacted.push(format!("env.{k}"));
            env.insert(k, secrets::redact());
        } else {
            env.insert(k, v);
        }
    }
    let mut headers = BTreeMap::new();
    for (k, v) in entry.headers {
        if secrets::is_secret(&k, &v) {
            redacted.push(format!("headers.{k}"));
            headers.insert(k, secrets::redact());
        } else {
            headers.insert(k, v);
        }
    }

    let transport = entry.transport.unwrap_or(if entry.url.is_some() {
        Transport::Http
    } else {
        Transport::Stdio
    });

    // Quote-insensitive: JSON keys are quoted, TOML tables are not.
    let offset = raw
        .find(&format!("\"{name}\""))
        .or_else(|| raw.find(&format!(".{name}\"]")))
        .or_else(|| raw.find(name));

    McpServer {
        name: name.to_string(),
        agent: owners
            .first()
            .or_else(|| readers.first())
            .copied()
            .unwrap_or("unknown")
            .to_string(),
        shared: owners.is_empty(),
        transport,
        command: entry.command,
        args: entry.args,
        env,
        url: entry.url,
        headers,
        enabled: entry.enabled,
        read_only: false,
        // An unknown line is reported as unknown rather than as a wrong one.
        source: Provenance::new(
            display.to_string(),
            offset.and_then(|o| jsonc::line_of(raw, o)),
        ),
        redacted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_servers_are_read() {
        let raw = "[mcp_servers.context7]\nurl = \"https://mcp.context7.com/mcp\"\n\n[mcp_servers.context7.http_headers]\nAuthorization = \"Bearer ctx7sk-secret-value-123\"\n";
        let servers = read_toml(raw, "mcp_servers").unwrap();
        assert_eq!(servers.len(), 1);
        assert_eq!(
            servers[0].1.url.as_deref(),
            Some("https://mcp.context7.com/mcp")
        );
    }

    #[test]
    fn gemini_http_url_reads_as_http() {
        let raw = r#"{"mcpServers":{"context7":{"httpUrl":"https://mcp.context7.com/mcp"}}}"#;
        let servers = read_json(raw, "mcpServers").unwrap();
        assert_eq!(
            servers[0].1.url.as_deref(),
            Some("https://mcp.context7.com/mcp")
        );
        assert_eq!(servers[0].1.transport, Some(Transport::Http));
    }

    #[test]
    fn database_rows_keep_their_shape() {
        let entry = entry_from_db(
            Some("uvx".into()),
            Some(r#"["mcp-server-time"]"#.into()),
            Some(r#"{"TZ":"UTC"}"#.into()),
            None,
            None,
            Some("stdio".into()),
            Some(0),
        );
        assert_eq!(entry.args, vec!["mcp-server-time"]);
        assert_eq!(entry.env.get("TZ").map(String::as_str), Some("UTC"));
        assert!(!entry.enabled);
        assert_eq!(entry.transport, Some(Transport::Stdio));

        let in_memory = entry_from_db(
            None,
            None,
            None,
            None,
            None,
            Some("inMemory".into()),
            Some(1),
        );
        assert!(in_memory.enabled);
        assert_eq!(in_memory.transport, Some(Transport::InProcess));
    }

    /// MiMoCode documents its local servers with `environment`, and OpenCode and
    /// Kilo — whose config it shares — spell it the same way.
    #[test]
    fn opencode_style_environment_is_read() {
        let raw = r#"{"mcp":{"demo":{"type":"local","command":["npx","-y","pkg"],"environment":{"API_KEY":"plain-secret-value"}}}}"#;
        let servers = read_json(raw, "mcp").unwrap();
        let entry = &servers[0].1;
        assert_eq!(entry.command.as_deref(), Some("npx"));
        assert_eq!(entry.transport, Some(Transport::Stdio));
        assert_eq!(
            entry.env.get("API_KEY").map(String::as_str),
            Some("plain-secret-value")
        );
    }

    #[test]
    fn json_array_command_is_split() {
        let raw = r#"{"mcp":{"demo":{"command":["npx","-y","pkg"],"enabled":false}}}"#;
        let servers = read_json(raw, "mcp").unwrap();
        let entry = &servers[0].1;
        assert_eq!(entry.command.as_deref(), Some("npx"));
        assert_eq!(entry.args, vec!["-y", "pkg"]);
        assert!(!entry.enabled);
    }
}
