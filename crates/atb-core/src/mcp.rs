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

        let probe_at = out.probes.len();
        out.probes.push(Probe {
            path: display.clone(),
            label: source.label.to_string(),
            result: ProbeResult::Found,
            detail: None,
        });

        let parsed = match source.format {
            McpFormat::Json | McpFormat::Jsonc => read_json(&raw, source.key),
            McpFormat::Toml => read_toml(&raw, source.key),
            McpFormat::Yaml => read_yaml(&raw, source.key),
            McpFormat::YamlList => read_yaml_list(&raw, source.key),
        };

        match parsed {
            Ok(read) => {
                // A key that is there but shaped differently is unknown, not
                // empty: saying nothing would report a broken file as a clean
                // one with no servers.
                if !read.unrecognised.is_empty() {
                    let (result, detail, finding) = unrecognised_shape(
                        &display,
                        source.label,
                        &read.unrecognised,
                        !read.rows.is_empty(),
                    );
                    out.probes[probe_at].result = result;
                    out.probes[probe_at].detail = Some(detail);
                    out.findings
                        .push(finding.about(source.owners.iter().copied()));
                }
                publish(
                    &mut out,
                    read.rows,
                    source.owners,
                    registry::shared_readers(source.path.raw),
                    &display,
                    &raw,
                    Some((source.format, source.key)),
                )
            }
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
                publish(&mut out, servers, source.owners, &[], &display, "", None);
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

/// What a source whose key exists in another shape reports. The probe is
/// unreadable only when no rows could be read at all; a file that yielded some
/// servers keeps `found` and names the parts it could not read.
fn unrecognised_shape(
    display: &str,
    label: &str,
    notes: &[String],
    read_any: bool,
) -> (ProbeResult, String, Finding) {
    let detail = notes.join("; ");
    let probe = if read_any {
        ProbeResult::Found
    } else {
        ProbeResult::Unreadable
    };
    let consequence = if read_any {
        "The entries named are unknown; the rest were read."
    } else {
        "Its servers are unknown, not zero."
    };
    let finding = Finding::new(
        FindingKind::ConfigUnrecognised,
        format!("{label} config sets its servers in a shape Agent Toolbox cannot read"),
        format!("{display}: {detail}. {consequence}"),
        Provenance::new(display.to_string(), None),
        Some("Rewrite the entry in the shape its vendor documents, or remove the section.".into()),
    );
    (probe, detail, finding)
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
    // Rows are scrubbed when they are built; this is defence in depth for any
    // field a future reader adds without that treatment.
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
    out.into_iter()
        .map(|delta| secrets::redact_text(&delta))
        .collect()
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

/// The userinfo part of a URL is a credential in plain sight
/// (`mongodb://user:token@host`). Replaced rather than parsed: a URL with no
/// userinfo is returned unchanged, and only the authority is examined, so an
/// `@` in a path is left alone.
fn scrub_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let Some(at) = rest[..authority_end].rfind('@') else {
        return url.to_string();
    };
    if at == 0 {
        return url.to_string();
    }
    format!("{scheme}://{}{}", secrets::REDACTED, &rest[at..])
}

/// A flag whose value is a credential by name: `--token`, `--api-key`. The
/// names come from the same list `secrets` uses, so a new flag there arrives
/// here too.
fn is_credential_flag(arg: &str) -> bool {
    let name = arg.trim_start_matches('-');
    let name = name.split('=').next().unwrap_or("");
    secrets::is_secret_key(name)
}

/// One argument: a credential flag's inline value (`--api-key=…`), a value with
/// a secret's shape, or a URL with userinfo. Anything else is returned as it is.
fn scrub_arg(arg: &str) -> String {
    if let Some((flag, _)) = arg.split_once('=') {
        if is_credential_flag(flag) {
            return format!("{flag}={}", secrets::REDACTED);
        }
    }
    if secrets::looks_secret(arg) {
        return secrets::redact();
    }
    scrub_url(arg)
}

/// Every argument, with one rule: a credential flag takes the next argument as
/// its value, so that one is replaced whatever it looks like.
fn scrub_argv(args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut value_follows = false;
    for arg in args {
        if value_follows {
            out.push(secrets::redact());
            value_follows = false;
            continue;
        }
        out.push(scrub_arg(arg));
        value_follows = is_credential_flag(arg) && !arg.contains('=');
    }
    out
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
    // The source's format and its key, or `None` for an application database:
    // the app owns that write, so the row is neither a config file nor writable
    // here. A bare map and a dotted key are read, but no writer can plan their
    // toggle, so those rows report themselves as read-only too.
    file: Option<(McpFormat, &str)>,
) {
    let read_only = file.is_none();
    let writable = file.is_some_and(|(format, key)| format.writable_under(key));
    for (name, entry) in parsed {
        let mut base = normalise(&name, entry, owners, readers, display, raw);
        base.read_only = read_only;
        base.writable = writable && !read_only;
        // A shared row is another agent's declaration; only its owner can
        // plan the edit, so the reader's copy is not writable either.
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
            row.writable = false;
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

/// A dotted key whose first segment exists but is not a mapping cannot be
/// followed: the servers are hidden behind a shape this reader does not accept,
/// which is unknown rather than absent.
fn key_parent_present(value: &serde_json::Value, key: &str) -> bool {
    match key.split_once('.') {
        Some((head, _)) => value.get(head).is_some(),
        None => false,
    }
}

/// Look a key up flat first, then as a dotted path, so sources that nest their
/// servers (`"mcp": {"servers": …}`) read the same as flat ones.
fn json_key<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    if let Some(found) = value.get(key) {
        return Some(found);
    }
    // A miss and a hop through a non-object both read as absent here;
    // `key_parent_present` reports the wrong shape separately.
    jsonc::dotted_get(value, key).ok().flatten()
}

/// One declared file's read: the rows it yields and the parts whose shape this
/// reader does not accept. An absent key is a legitimate empty file; a key that
/// is present but shaped differently is not, and must not look like one.
#[derive(Default)]
struct Read {
    rows: Vec<(String, Entry)>,
    unrecognised: Vec<String>,
}

impl Read {
    fn absent() -> Self {
        Self::default()
    }

    fn wrong(what: String) -> Self {
        Self {
            rows: Vec::new(),
            unrecognised: vec![what],
        }
    }
}

/// `env`, `environment` and Goose's `envs` all hold the same map. A key that is
/// present with another shape (`envs: [A=1]`) means the variables are unknown,
/// not absent. Only the first spelling the entry uses is checked.
fn note_env_shape(read: &mut Read, name: &str, value: &serde_json::Value, keys: &[&str]) {
    let Some(obj) = value.as_object() else {
        return;
    };
    for key in keys {
        if let Some(found) = obj.get(*key) {
            if !found.is_object() {
                read.unrecognised
                    .push(format!("`{name}`: `{key}` is present but not a mapping"));
            }
            return;
        }
    }
}

/// A key that is there but empty in a vendor's own way — `mcpServers:` in YAML,
/// `"mcpServers": null`, Vibe's `mcp_servers = []` — means no servers. The same
/// key holding data in another shape is unknown.
fn empty_shape(value: &serde_json::Value) -> bool {
    value.is_null()
        || value.as_array().is_some_and(|a| a.is_empty())
        || value.as_object().is_some_and(|o| o.is_empty())
}

fn note_toml_env_shape(read: &mut Read, name: &str, table: &dyn toml_edit::TableLike) {
    if let Some(env) = table.get("env") {
        if env.as_table_like().is_none() {
            read.unrecognised
                .push(format!("`{name}`: `env` is present but not a table"));
        }
    }
}

fn read_json(raw: &str, key: &str) -> Result<Read, String> {
    let value = jsonc::parse_jsonc(raw)?;
    // An empty key means the file is the server map itself (AiderDesk), so the
    // root object is read instead of a member of it.
    let found = if key.is_empty() {
        Some(&value)
    } else {
        json_key(&value, key)
    };
    let Some(found) = found else {
        if key_parent_present(&value, key) {
            return Ok(Read::wrong(format!(
                "`{key}` is present but its parent is not a mapping"
            )));
        }
        return Ok(Read::absent());
    };
    let Some(map) = found.as_object() else {
        if empty_shape(found) {
            return Ok(Read::absent());
        }
        let where_ = if key.is_empty() {
            "the file".to_string()
        } else {
            format!("`{key}`")
        };
        return Ok(Read::wrong(format!(
            "{where_} is present but not a mapping of servers"
        )));
    };
    let mut read = Read::default();
    for (name, entry) in map {
        if !entry.is_object() {
            read.unrecognised
                .push(format!("`{name}` is not a mapping of server settings"));
            continue;
        }
        read.rows.push((name.clone(), entry_from_json(entry)));
        note_env_shape(&mut read, name, entry, &["env", "environment", "envs"]);
    }
    Ok(read)
}

/// YAML is parsed into `serde_json::Value` so every reader shares one entry
/// normaliser. Goose keeps built-in and platform extensions in the same
/// `extensions` map as MCP servers; those types are not MCP and carry neither a
/// command nor an endpoint, so they are skipped rather than shown as empty
/// servers.
fn read_yaml(raw: &str, key: &str) -> Result<Read, String> {
    let value: serde_json::Value = serde_yaml_ng::from_str(raw).map_err(|e| e.to_string())?;
    let Some(found) = json_key(&value, key) else {
        if key_parent_present(&value, key) {
            return Ok(Read::wrong(format!(
                "`{key}` is present but its parent is not a mapping"
            )));
        }
        return Ok(Read::absent());
    };
    let Some(map) = found.as_object() else {
        if empty_shape(found) {
            return Ok(Read::absent());
        }
        return Ok(Read::wrong(format!(
            "`{key}` is present but not a mapping of servers"
        )));
    };
    let mut read = Read::default();
    for (name, entry) in map {
        let kind = entry.get("type").and_then(|v| v.as_str());
        if matches!(
            kind,
            Some("builtin" | "platform" | "frontend" | "inline_python")
        ) {
            continue;
        }
        if !entry.is_object() {
            read.unrecognised
                .push(format!("`{name}` is not a mapping of server settings"));
            continue;
        }
        read.rows.push((name.clone(), entry_from_json(entry)));
        note_env_shape(&mut read, name, entry, &["env", "environment", "envs"]);
    }
    Ok(read)
}

/// Some vendors declare servers as a sequence whose entries name themselves
/// (Continue's `config.yaml`); the name is the entry's `name` field.
fn read_yaml_list(raw: &str, key: &str) -> Result<Read, String> {
    let value: serde_json::Value = serde_yaml_ng::from_str(raw).map_err(|e| e.to_string())?;
    let Some(found) = json_key(&value, key) else {
        if key_parent_present(&value, key) {
            return Ok(Read::wrong(format!(
                "`{key}` is present but its parent is not a mapping"
            )));
        }
        return Ok(Read::absent());
    };
    let Some(items) = found.as_array() else {
        if empty_shape(found) {
            return Ok(Read::absent());
        }
        return Ok(Read::wrong(format!(
            "`{key}` is present but not a list of servers"
        )));
    };
    let mut read = Read::default();
    for item in items {
        let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
            read.unrecognised
                .push(format!("an entry in `{key}` has no `name`"));
            continue;
        };
        read.rows.push((name.to_string(), entry_from_json(item)));
        note_env_shape(&mut read, name, item, &["env", "environment", "envs"]);
    }
    Ok(read)
}

/// Look a key up flat first, then as a dotted path, so gptme's
/// `[[mcp.servers]]` tables read the same as a top-level table.
fn toml_item<'a>(doc: &'a toml_edit::Table, key: &str) -> Option<&'a toml_edit::Item> {
    if let Some(found) = doc.get(key) {
        return Some(found);
    }
    let mut parts = key.split('.');
    let mut item = doc.get(parts.next()?)?;
    for part in parts {
        item = item.as_table_like()?.get(part)?;
    }
    Some(item)
}

fn read_toml(raw: &str, key: &str) -> Result<Read, String> {
    // `ImDocument` keeps each table's span, which is what gives a row its own
    // line. A `DocumentMut` would be despanned and fall back to a text search.
    let doc: toml_edit::ImDocument<&str> =
        toml_edit::ImDocument::parse(raw).map_err(|e: toml_edit::TomlError| e.to_string())?;
    let Some(item) = toml_item(&doc, key) else {
        return Ok(Read::absent());
    };

    // Mistral Vibe writes `[[mcp_servers]]`: one table per server, each naming
    // itself with `name`. Codex-style `[mcp_servers.<name>]` tables stay a map.
    if let Some(tables) = item.as_array_of_tables() {
        let mut read = Read::default();
        for table in tables.iter() {
            let Some(name) = table.get("name").and_then(|i| i.as_str()) else {
                read.unrecognised
                    .push(format!("an entry in `{key}` has no `name`"));
                continue;
            };
            note_toml_env_shape(&mut read, name, table);
            let mut entry = entry_from_toml_table(table);
            entry.span = table.span().map(|span| span.start);
            read.rows.push((name.to_string(), entry));
        }
        return Ok(read);
    }

    // Vibe's empty state is `mcp_servers = []`. An inline array can also carry
    // whole entries, which are the same server written on one line.
    if let Some(array) = item.as_array() {
        let mut read = Read::default();
        for value in array.iter() {
            let Some(table) = value.as_inline_table() else {
                read.unrecognised
                    .push(format!("an entry in `{key}` is not a table"));
                continue;
            };
            let Some(name) = table.get("name").and_then(|v| v.as_str()) else {
                read.unrecognised
                    .push(format!("an entry in `{key}` has no `name`"));
                continue;
            };
            note_toml_env_shape(&mut read, name, table);
            let mut entry = entry_from_toml_table(table);
            entry.span = table.span().map(|span| span.start);
            read.rows.push((name.to_string(), entry));
        }
        return Ok(read);
    }

    let Some(table) = item.as_table_like() else {
        return Ok(Read::wrong(format!(
            "`{key}` is present but not a table of servers"
        )));
    };
    let mut read = Read::default();
    for (name, item) in table.iter() {
        let Some(table) = item.as_table_like() else {
            read.unrecognised
                .push(format!("`{name}` is not a table of server settings"));
            continue;
        };
        note_toml_env_shape(&mut read, name, table);
        let span = item
            .as_table()
            .and_then(|table| table.span())
            .or_else(|| item.as_inline_table().and_then(|table| table.span()));
        let mut entry = entry_from_toml_table(table);
        entry.span = span.map(|span| span.start);
        read.rows.push((name.to_string(), entry));
    }
    Ok(read)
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
    /// Where this entry starts in the source text, when the format reports it.
    /// JSON and YAML are parsed into values that carry no position, so their
    /// rows fall back to the text search in `normalise`.
    span: Option<usize>,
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
        // Gemini CLI spells the endpoint `httpUrl`; Goose uses `uri`. Goose
        // also spells the command `cmd` and the environment `envs`, the only
        // vendor that does.
        e.url = ["url", "httpUrl", "serverUrl", "uri"]
            .iter()
            .find_map(|key| obj.get(*key).and_then(|v| v.as_str()))
            .map(str::to_string);
        e.command = match obj.get("command").or_else(|| obj.get("cmd")) {
            Some(serde_json::Value::String(s)) => Some(s.clone()),
            Some(serde_json::Value::Array(items)) => {
                let mut it = items.iter();
                let cmd = it.next().and_then(|v| v.as_str()).map(str::to_string);
                e.args = it.filter_map(|v| v.as_str().map(str::to_string)).collect();
                cmd
            }
            _ => None,
        };
        // A command array may carry leading arguments; `args` adds to them, it
        // does not replace them, or the reported launch command is not the one
        // the vendor runs.
        if let Some(args) = obj.get("args").and_then(|v| v.as_array()) {
            e.args
                .extend(args.iter().filter_map(|v| v.as_str().map(str::to_string)));
        }
        // `env` is the common spelling; OpenCode and the configs derived from it
        // (Kilo, MiMoCode) call the same map `environment`. Reading only `env`
        // showed those servers without the variables that hold their credentials.
        if let Some(env) = ["env", "environment", "envs"]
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
                // Goose spells the streaming HTTP type with an underscore.
                "remote" | "http" | "streamable-http" | "streamable_http" => Some(Transport::Http),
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

fn entry_from_toml_table(t: &dyn toml_edit::TableLike) -> Entry {
    let mut e = Entry::new();
    e.url = t.get("url").and_then(|i| i.as_str()).map(str::to_string);
    // Vibe also accepts a one-element array here, like the JSON sources.
    e.command = match t.get("command") {
        Some(item) => match item.as_str() {
            Some(command) => Some(command.to_string()),
            None => item.as_array().and_then(|arr| {
                let mut it = arr.iter();
                let command = it.next().and_then(|v| v.as_str()).map(str::to_string);
                e.args = it.filter_map(|v| v.as_str().map(str::to_string)).collect();
                command
            }),
        },
        None => None,
    };
    // As in the JSON reader: an `args` key adds to a command array's tail.
    if let Some(arr) = t.get("args").and_then(|i| i.as_array()) {
        e.args
            .extend(arr.iter().filter_map(|v| v.as_str().map(str::to_string)));
    }
    if let Some(env) = t.get("env").and_then(|i| i.as_table_like()) {
        for (k, v) in env.iter() {
            e.env
                .insert(k.to_string(), v.as_str().unwrap_or_default().to_string());
        }
    }
    // Codex spells them `http_headers`; Vibe accepts `headers` at the top level
    // as legacy static auth, or nested under `[mcp_servers.auth]`.
    for headers in [
        t.get("http_headers"),
        t.get("headers"),
        t.get("auth")
            .and_then(|i| i.as_table_like())
            .and_then(|auth| auth.get("headers")),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(headers) = headers.as_table_like() {
            for (k, v) in headers.iter() {
                e.headers
                    .insert(k.to_string(), v.as_str().unwrap_or_default().to_string());
            }
        }
    }
    if let Some(b) = t.get("enabled").and_then(|i| i.as_bool()) {
        e.enabled = b;
    }
    // Vibe switches a server off with `disabled`; the default is on.
    if t.get("disabled").and_then(|i| i.as_bool()).unwrap_or(false) {
        e.enabled = false;
    }
    if let Some(kind) = t.get("transport").and_then(|i| i.as_str()) {
        e.transport = match kind {
            "sse" => Some(Transport::Sse),
            "http" | "streamable-http" | "streamable_http" => Some(Transport::Http),
            "stdio" | "local" => Some(Transport::Stdio),
            _ => None,
        };
    }
    if e.transport.is_none() && e.url.is_some() {
        e.transport = Some(Transport::Http);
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

    // The reader's own span when it has one, so a name mentioned earlier in the
    // file (a description, another table) cannot point the line at the wrong
    // entry. Otherwise the quote-insensitive text search below it.
    // Quote-insensitive: JSON keys are quoted, TOML tables are not.
    let offset = entry
        .span
        .filter(|start| *start <= raw.len())
        .or_else(|| raw.find(&format!("\"{name}\"")))
        .or_else(|| raw.find(&format!(".{name}\"]")))
        .or_else(|| raw.find(name));

    // The display model is what the UI, `--json` and exports render, so a
    // credential-shaped command, argument or URL is replaced here, once.
    let command = entry.command.map(|command| {
        if secrets::looks_secret(&command) {
            secrets::redact()
        } else {
            command
        }
    });
    let args = scrub_argv(&entry.args);
    let url = entry.url.map(|url| scrub_url(&url));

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
        command,
        args,
        env,
        url,
        headers,
        enabled: entry.enabled,
        read_only: false,
        // Stamped by `publish`, which knows the source format.
        writable: false,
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

    fn read_one_json(raw: &str) -> McpReadout {
        let mut out = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
        };
        publish(
            &mut out,
            read_json(raw, "mcpServers").unwrap().rows,
            &["x"],
            &[],
            "~/.x.json",
            raw,
            Some((McpFormat::Json, "mcpServers")),
        );
        out
    }

    #[test]
    fn a_url_with_userinfo_is_redacted_in_the_row() {
        let raw = r#"{"mcpServers":{"db":{"url":"mongodb://user:s3cret-token@host/db"}}}"#;
        let out = read_one_json(raw);
        let url = out.servers[0].url.as_deref().unwrap();
        assert!(!url.contains("s3cret-token"), "{url}");
        assert!(!url.contains("user:"), "{url}");
        assert!(url.contains(secrets::REDACTED), "{url}");
        assert!(url.ends_with("@host/db"), "{url}");
    }

    #[test]
    fn a_credential_flag_argument_is_redacted_and_the_rest_is_kept() {
        let raw = r#"{"mcpServers":{"s":{"command":"run","args":["--token","abc123secret","--mode","fast"]}}}"#;
        let out = read_one_json(raw);
        assert_eq!(
            out.servers[0].args.join(" "),
            format!("--token {} --mode fast", secrets::REDACTED)
        );

        let inline = r#"{"mcpServers":{"s":{"command":"run","args":["--api-key=abc123secret"]}}}"#;
        let out = read_one_json(inline);
        assert_eq!(
            out.servers[0].args.join(" "),
            format!("--api-key={}", secrets::REDACTED)
        );
    }

    #[test]
    fn benign_urls_and_arguments_pass_through_unchanged() {
        let raw = r#"{"mcpServers":{"s":{"url":"https://example.com/mcp","command":"npx","args":["-y","@upstash/context7-mcp"]}}}"#;
        let out = read_one_json(raw);
        assert_eq!(
            out.servers[0].url.as_deref(),
            Some("https://example.com/mcp")
        );
        assert_eq!(out.servers[0].args.join(" "), "-y @upstash/context7-mcp");
    }

    #[test]
    fn a_divergent_finding_does_not_carry_a_credential() {
        let first = read_one_json(
            r#"{"mcpServers":{"s":{"command":"run","args":["--token","abc123secret","--mode","fast"]}}}"#,
        );
        let second = read_one_json(
            r#"{"mcpServers":{"s":{"command":"run","args":["--token","othersecret99","--mode","slow"]}}}"#,
        );
        let mut servers = first.servers.clone();
        let mut other = second.servers[0].clone();
        other.agent = "y".into();
        servers.push(other);

        let mut findings = Vec::new();
        detect_divergence(&mut findings, &servers);
        assert_eq!(findings.len(), 1, "the rows still differ in --mode");
        let detail = &findings[0].detail;
        assert!(!detail.contains("abc123secret"), "{detail}");
        assert!(!detail.contains("othersecret99"), "{detail}");
        assert!(
            detail.contains("fast") && detail.contains("slow"),
            "{detail}"
        );
    }

    /// A name mentioned earlier in the file must not move the reported line: the
    /// TOML reader hands over the entry's own span.
    #[test]
    fn a_servers_line_is_its_own_not_an_earlier_mention() {
        let raw = "[mcp_servers.other]\ndescription = \"context7\"\n\n[mcp_servers.context7]\nurl = \"https://mcp.context7.com/mcp\"\n";
        let mut out = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
        };
        publish(
            &mut out,
            read_toml(raw, "mcp_servers").unwrap().rows,
            &["codex"],
            &[],
            "~/.codex/config.toml",
            raw,
            Some((McpFormat::Toml, "mcp_servers")),
        );
        let row = out
            .servers
            .iter()
            .find(|server| server.name == "context7")
            .expect("the context7 row");
        assert_eq!(row.source.line, Some(4), "{:?}", row.source);
    }

    #[test]
    fn toml_servers_are_read() {
        let raw = "[mcp_servers.context7]\nurl = \"https://mcp.context7.com/mcp\"\n\n[mcp_servers.context7.http_headers]\nAuthorization = \"Bearer ctx7sk-secret-value-123\"\n";
        let servers = read_toml(raw, "mcp_servers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(
            servers[0].1.url.as_deref(),
            Some("https://mcp.context7.com/mcp")
        );
    }

    /// Mistral Vibe writes one `[[mcp_servers]]` table per server, names it
    /// with `name`, switches it with `disabled`, and nests static auth in an
    /// `[mcp_servers.auth]` table.
    #[test]
    fn vibe_array_of_tables_is_read() {
        let raw = r#"
[[mcp_servers]]
name = "fetch_server"
transport = "stdio"
command = "uvx"
args = ["mcp-server-fetch"]
env = { "DEBUG" = "1" }

[[mcp_servers]]
name = "my_http_server"
transport = "http"
url = "localhost:8000"

[mcp_servers.auth]
type = "static"
headers = { "Authorization" = "Bearer plain-secret-value" }
api_key_env = "MY_API_KEY_ENV_VAR"

[[mcp_servers]]
name = "off_server"
transport = "stdio"
command = ["docker", "mcp"]
args = ["gateway", "run"]
disabled = true
"#;
        let servers = read_toml(raw, "mcp_servers").unwrap().rows;
        assert_eq!(servers.len(), 3);

        assert_eq!(servers[0].0, "fetch_server");
        assert_eq!(servers[0].1.command.as_deref(), Some("uvx"));
        assert_eq!(servers[0].1.args, vec!["mcp-server-fetch"]);
        assert_eq!(servers[0].1.env.get("DEBUG").map(String::as_str), Some("1"));
        assert_eq!(servers[0].1.transport, Some(Transport::Stdio));

        assert_eq!(servers[1].0, "my_http_server");
        assert_eq!(servers[1].1.transport, Some(Transport::Http));
        assert_eq!(
            servers[1]
                .1
                .headers
                .get("Authorization")
                .map(String::as_str),
            Some("Bearer plain-secret-value")
        );

        assert_eq!(servers[2].0, "off_server");
        // A command array's tail is kept and `args` follows it: Vibe runs
        // `docker mcp gateway run`, so that is what the row must report.
        assert_eq!(servers[2].1.command.as_deref(), Some("docker"));
        assert_eq!(servers[2].1.args, vec!["mcp", "gateway", "run"]);
        assert!(!servers[2].1.enabled);
    }

    /// Grok Build keeps hooks and compatibility flags in the same TOML file as
    /// its `[mcp_servers.<name>]` tables; only the tables are servers, and its
    /// command and args are read like Codex's.
    #[test]
    fn grok_toml_servers_are_read_beside_its_other_settings() {
        let raw = "[compat.claude]\nhooks = false\n\n[mcp_servers.playwright]\ncommand = \"npx\"\nargs = [\"@playwright/mcp@latest\"]\n";
        let servers = read_toml(raw, "mcp_servers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "playwright");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
        assert_eq!(servers[0].1.args, vec!["@playwright/mcp@latest"]);
        assert!(servers[0].1.enabled);
    }

    /// AiderDesk writes the server map as the whole file, with no wrapper key.
    #[test]
    fn a_bare_server_map_is_read_from_the_root() {
        let raw = r#"{"context7":{"command":"npx","args":["-y","@upstash/context7-mcp"]}}"#;
        let servers = read_json(raw, "").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "context7");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
        assert_eq!(servers[0].1.args, vec!["-y", "@upstash/context7-mcp"]);
    }

    /// gptme nests its table array under `[mcp]`, so the declared key is a path.
    #[test]
    fn gptme_nested_toml_servers_are_read() {
        let raw = "[mcp]\nenabled = true\n\n[[mcp.servers]]\nname = \"time\"\ncommand = \"uvx\"\nargs = [\"mcp-server-time\"]\n";
        let servers = read_toml(raw, "mcp.servers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "time");
        assert_eq!(servers[0].1.command.as_deref(), Some("uvx"));
        assert_eq!(servers[0].1.args, vec!["mcp-server-time"]);
    }

    /// OpenClaw nests its servers one level down under `mcp`.
    #[test]
    fn openclaw_nested_key_is_read() {
        let raw = r#"{"mcp":{"servers":{"files":{"command":"npx","args":["server-files"]}}}}"#;
        let servers = read_json(raw, "mcp.servers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "files");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
    }

    /// MiniMax Code keeps a `mcpServers` map in its data directory.
    #[test]
    fn minimax_json_servers_are_read() {
        let raw = r#"{"mcpServers":{"agentmail":{"command":"npx","args":["-y","agentmail-mcp"],"env":{"API_KEY":"plain-secret-value"}}}}"#;
        let servers = read_json(raw, "mcpServers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "agentmail");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
        assert_eq!(
            servers[0].1.env.get("API_KEY").map(String::as_str),
            Some("plain-secret-value")
        );
    }

    #[test]
    fn gemini_http_url_reads_as_http() {
        let raw = r#"{"mcpServers":{"context7":{"httpUrl":"https://mcp.context7.com/mcp"}}}"#;
        let servers = read_json(raw, "mcpServers").unwrap().rows;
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
        let servers = read_json(raw, "mcp").unwrap().rows;
        let entry = &servers[0].1;
        assert_eq!(entry.command.as_deref(), Some("npx"));
        assert_eq!(entry.transport, Some(Transport::Stdio));
        assert_eq!(
            entry.env.get("API_KEY").map(String::as_str),
            Some("plain-secret-value")
        );
    }

    /// Goose's YAML keeps built-in and platform extensions beside MCP servers;
    /// only the MCP types are servers, and its fields are `cmd`/`envs`/`uri`.
    #[test]
    fn goose_yaml_servers_are_read_and_non_mcp_extensions_skipped() {
        let raw = "extensions:\n  developer:\n    type: builtin\n    name: developer\n    enabled: true\n  filesystem:\n    type: stdio\n    name: filesystem\n    enabled: false\n    cmd: npx\n    args: [\"-y\", \"@modelcontextprotocol/server-filesystem\", \"/tmp\"]\n    envs:\n      GITHUB_TOKEN: plain-secret-value\n  remote-tools:\n    type: streamable_http\n    name: remote-tools\n    uri: https://example.com/mcp\n    headers:\n      Authorization: Bearer abc\n";
        let servers = read_yaml(raw, "extensions").unwrap().rows;
        assert_eq!(servers.len(), 2, "built-in extensions are not MCP servers");

        let filesystem = &servers
            .iter()
            .find(|(name, _)| name == "filesystem")
            .expect("the stdio extension")
            .1;
        assert_eq!(filesystem.command.as_deref(), Some("npx"));
        assert_eq!(filesystem.args.len(), 3);
        assert_eq!(
            filesystem.env.get("GITHUB_TOKEN").map(String::as_str),
            Some("plain-secret-value")
        );
        assert!(!filesystem.enabled);

        let remote = &servers
            .iter()
            .find(|(name, _)| name == "remote-tools")
            .expect("the remote extension")
            .1;
        assert_eq!(remote.url.as_deref(), Some("https://example.com/mcp"));
        assert_eq!(remote.transport, Some(Transport::Http));
        assert_eq!(
            remote.headers.get("Authorization").map(String::as_str),
            Some("Bearer abc")
        );
    }

    /// Continue's `config.yaml` is a sequence, and each entry names itself.
    #[test]
    fn continue_yaml_sequence_is_read_by_name() {
        let raw = "name: my-config\nversion: 0.0.1\nmcpServers:\n  - name: context7\n    type: stdio\n    command: npx\n    args: [\"-y\", \"@upstash/context7-mcp\"]\n    env:\n      API_KEY: plain-secret-value\n  - name: remote\n    type: streamable-http\n    url: https://example.com/mcp\n";
        let servers = read_yaml_list(raw, "mcpServers").unwrap().rows;
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[0].0, "context7");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
        assert_eq!(
            servers[0].1.env.get("API_KEY").map(String::as_str),
            Some("plain-secret-value")
        );
        assert_eq!(servers[1].0, "remote");
        assert_eq!(servers[1].1.transport, Some(Transport::Http));
    }

    /// Hermes uses the common field names inside a YAML mapping.
    #[test]
    fn hermes_yaml_servers_are_read() {
        let raw = "mcp_servers:\n  time:\n    command: uvx\n    args: [mcp-server-time]\n    env:\n      TZ: UTC\n";
        let servers = read_yaml(raw, "mcp_servers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].1.command.as_deref(), Some("uvx"));
        assert_eq!(servers[0].1.env.get("TZ").map(String::as_str), Some("UTC"));
    }

    /// The row's writability is the declared format's, and a database row is
    /// never writable even if a future format is.
    #[test]
    fn publish_stamps_writability_from_the_source() {
        let parsed = read_yaml(
            "extensions:\n  fs:\n    type: stdio\n    cmd: npx\n",
            "extensions",
        )
        .expect("valid YAML")
        .rows;
        let mut out = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
        };
        publish(
            &mut out,
            parsed,
            &["goose"],
            &[],
            "~/.config/goose/config.yaml",
            "",
            Some((McpFormat::Yaml, "extensions")),
        );
        assert!(!out.servers[0].writable, "a YAML row is not editable here");

        // A dotted key is read, but no writer follows the path.
        let mut nested = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
        };
        publish(
            &mut nested,
            vec![("x".into(), Entry::new())],
            &["openclaw"],
            &[],
            "~/.openclaw/openclaw.json",
            "",
            Some((McpFormat::Jsonc, "mcp.servers")),
        );
        assert!(!nested.servers[0].writable, "a dotted key is not editable");

        let mut database = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
        };
        publish(
            &mut database,
            vec![("x".into(), Entry::new())],
            &["zed"],
            &[],
            "~/Zed/db",
            "",
            None,
        );
        assert!(database.servers[0].read_only);
        assert!(!database.servers[0].writable);
    }

    /// A key that exists in a shape the reader does not accept is unknown, not
    /// empty: Continue's `mcpServers` written as a mapping instead of a list.
    #[test]
    fn continue_map_is_unknown_rather_than_empty() {
        let read =
            read_yaml_list("mcpServers:\n  fetch:\n    command: npx\n", "mcpServers").unwrap();
        assert!(read.rows.is_empty());
        assert_eq!(read.unrecognised.len(), 1);
        assert!(
            read.unrecognised[0].contains("`mcpServers`"),
            "{:?}",
            read.unrecognised
        );
    }

    /// Goose accepts `envs`; a file that writes it as a list has unknown
    /// variables, so the row stays and the silence does not.
    #[test]
    fn goose_env_list_is_reported_unknown() {
        let raw = "extensions:\n  fs:\n    type: stdio\n    cmd: npx\n    envs:\n      - A=1\n";
        let read = read_yaml(raw, "extensions").unwrap();
        assert_eq!(read.rows.len(), 1);
        assert_eq!(read.rows[0].1.command.as_deref(), Some("npx"));
        assert!(read.rows[0].1.env.is_empty());
        assert!(
            read.unrecognised[0].contains("`envs`"),
            "{:?}",
            read.unrecognised
        );
    }

    /// ZCode stores `mcp.servers`: a file that writes `mcp` as a scalar hides
    /// the servers behind a shape the reader cannot follow.
    #[test]
    fn nested_key_with_a_scalar_parent_is_unknown() {
        let read = read_json(r#"{"mcp": "on"}"#, "mcp.servers").unwrap();
        assert!(read.rows.is_empty());
        assert!(
            read.unrecognised[0].contains("`mcp.servers`"),
            "{:?}",
            read.unrecognised
        );
    }

    /// A key that is there but empty in the vendor's own way means no servers:
    /// Vibe writes `mcp_servers = []` when nothing is configured.
    #[test]
    fn an_empty_key_is_an_empty_file() {
        let toml = read_toml("mcp_servers = []\n", "mcp_servers").unwrap();
        assert!(toml.rows.is_empty() && toml.unrecognised.is_empty());

        let yaml = read_yaml("mcpServers:\n", "mcpServers").unwrap();
        assert!(yaml.rows.is_empty() && yaml.unrecognised.is_empty());

        let list = read_yaml_list("mcpServers:\n", "mcpServers").unwrap();
        assert!(list.rows.is_empty() && list.unrecognised.is_empty());

        let json = read_json(r#"{"mcpServers": null}"#, "mcpServers").unwrap();
        assert!(json.rows.is_empty() && json.unrecognised.is_empty());
    }

    /// `mcp_servers = "oops"` is a key of the wrong type, not an empty file.
    #[test]
    fn toml_key_of_wrong_shape_is_unknown() {
        let read = read_toml("mcp_servers = \"oops\"\n", "mcp_servers").unwrap();
        assert!(read.rows.is_empty());
        assert!(
            read.unrecognised[0].contains("not a table of servers"),
            "{:?}",
            read.unrecognised
        );
    }

    /// Nothing read means the source is unknown; some rows read means the probe
    /// stays `found` and names the part it could not read.
    #[test]
    fn an_unrecognised_shape_is_unknown_not_empty() {
        use crate::model::Severity;
        let notes = vec!["`mcpServers` is present but not a list of servers".to_string()];
        let (probe, detail, finding) =
            unrecognised_shape("~/.continue/config.yaml", "Continue", &notes, false);
        assert_eq!(probe, ProbeResult::Unreadable);
        assert_eq!(detail, notes[0]);
        assert_eq!(finding.kind, FindingKind::ConfigUnrecognised);
        assert_eq!(finding.severity, Severity::Blocker);
        assert!(finding.detail.contains("unknown, not zero"));

        let (probe, _, finding) =
            unrecognised_shape("~/.config/goose/config.yaml", "Goose", &notes, true);
        assert_eq!(probe, ProbeResult::Found);
        assert!(finding.detail.contains("rest were read"));
    }

    #[test]
    fn yaml_that_does_not_parse_is_an_error() {
        assert!(read_yaml("extensions: [", "extensions").is_err());
    }

    /// A command array is not always one element: providers accept a command
    /// with leading arguments, and `args` follows them. Replacing the tail
    /// reported a launch command the vendor never runs.
    #[test]
    fn command_array_tail_is_kept_when_args_are_present() {
        let raw =
            r#"{"mcpServers":{"demo":{"command":["docker","mcp"],"args":["gateway","run"]}}}"#;
        let servers = read_json(raw, "mcpServers").unwrap().rows;
        let entry = &servers[0].1;
        assert_eq!(entry.command.as_deref(), Some("docker"));
        assert_eq!(entry.args, vec!["mcp", "gateway", "run"]);
    }

    #[test]
    fn json_array_command_is_split() {
        let raw = r#"{"mcp":{"demo":{"command":["npx","-y","pkg"],"enabled":false}}}"#;
        let servers = read_json(raw, "mcp").unwrap().rows;
        let entry = &servers[0].1;
        assert_eq!(entry.command.as_deref(), Some("npx"));
        assert_eq!(entry.args, vec!["-y", "pkg"]);
        assert!(!entry.enabled);
    }
}
