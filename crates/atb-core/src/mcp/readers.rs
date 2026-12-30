//! The file-format and database readers, plus `normalise`, which turns one read
//! entry into the row the rest of the crate sees.

use crate::jsonc;
use crate::model::{McpServer, NormalisedForms, Provenance, Transport};
use crate::secrets;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::ops::Range;

/// A flag whose value is a credential by name: `--token`, `--api-key`. The
/// names come from the same list `secrets` uses, so a new flag there arrives
/// here too.
fn is_credential_flag(arg: &str) -> bool {
    let name = arg.trim_start_matches('-');
    let name = name.split('=').next().unwrap_or("");
    secrets::is_secret_key(name)
}

/// One argument and whether it carries a real credential: a credential flag's
/// inline value (`--api-key=…`), a value with a secret's shape, a URL with a
/// credential, or an auth scheme. Anything else runs through the text
/// redactor, which covers a header credential (`-H "Authorization: Bearer …"`)
/// without a second rule; a shortened display alone is not a credential.
fn scrub_arg(arg: &str) -> (String, bool) {
    if let Some((flag, _)) = arg.split_once('=')
        && is_credential_flag(flag)
    {
        return (format!("{flag}={}", secrets::REDACTED), true);
    }
    if secrets::looks_secret(arg) {
        return (secrets::redact(), true);
    }
    let url_redacted = secrets::redact_url(arg);
    let credential = url_redacted != arg || arg.contains("Bearer ") || arg.contains("Basic ");
    (secrets::redact_text(&url_redacted), credential)
}

/// Every argument, with two rules: a credential flag takes the next argument as
/// its value, so that one is replaced whatever it looks like; and every
/// argument that carries a credential is named in the returned labels.
fn scrub_argv(args: &[String]) -> (Vec<String>, Vec<String>) {
    let mut out = Vec::with_capacity(args.len());
    let mut labels = Vec::new();
    let mut value_follows = false;
    for (index, arg) in args.iter().enumerate() {
        if value_follows {
            out.push(secrets::redact());
            // A reference is not a credential, so it earns no finding; a
            // literal taken as the flag's value otherwise gets none at all.
            if !secrets::is_reference(arg) {
                labels.push(format!("args[{index}]"));
            }
            value_follows = false;
            continue;
        }
        let (scrubbed, credential) = scrub_arg(arg);
        if credential {
            labels.push(format!("args[{index}]"));
        }
        out.push(scrubbed);
        value_follows = is_credential_flag(arg) && !arg.contains('=');
    }
    (out, labels)
}

/// A map value that is not a credential by key name or shape may still be a
/// URL carrying one. Redact it and name the reason in the same label format as
/// the other redactions, so env and headers cannot drift apart.
fn redact_map_value(
    prefix: &str,
    key: String,
    value: String,
    redacted: &mut Vec<String>,
) -> (String, String) {
    let clean = secrets::redact_url(&value);
    if clean != value {
        redacted.push(format!("{prefix}.{key} (url credential)"));
        (key, clean)
    } else {
        (key, value)
    }
}

/// Read servers out of an application's SQLite database. Opened read-only so a
/// scan can never checkpoint, vacuum or otherwise touch the app's own data.
pub(super) fn read_db(path: &std::path::Path, table: &str) -> Result<Vec<(String, Entry)>, String> {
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

/// One Nod connection's `paths` value, as an MCP entry. Nod stores one path per
/// account and marks it `kind: "mcp"`; other kinds are API or CLI connections,
/// which are not MCP servers. A connection that needs a new sign-in, or one that
/// a later connection replaced, stays a disabled port.
pub(super) fn nod_entry(paths: &serde_json::Value, enabled: bool) -> Option<Entry> {
    let url = paths
        .as_array()?
        .iter()
        .find(|path| path.get("kind").and_then(serde_json::Value::as_str) == Some("mcp"))?
        .get("endpoint")
        .and_then(serde_json::Value::as_str)?;
    let mut e = Entry::new();
    e.url = Some(url.to_string());
    e.transport = Some(Transport::Http);
    e.enabled = enabled;
    Some(e)
}

/// What one read of Nod's database found.
pub(crate) enum NodRead {
    /// The rows the table holds. An empty list is a real zero.
    Servers(Vec<(String, Entry)>),
    /// The app's server is not listening: a closed app, not a fault.
    NotRunning,
    /// The server answered, but the table could not be read. Nod owns this
    /// schema and promises no compatibility, so this is unknown, not a fault of
    /// the user's configuration.
    Unreadable(String),
}

/// Whether a pid file's process may receive Nod's database password: it must
/// be alive and belong to this user.
fn pid_trusted(alive: bool, owned: bool) -> bool {
    alive && owned
}

/// A zero signal only checks that the process exists. `EPERM` means it exists
/// under another user, which is not Nod's server: refused like a dead pid.
#[cfg(unix)]
fn pid_alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

/// The pid file must belong to this user: another user's file can name any pid.
#[cfg(unix)]
fn pid_file_owned(pid_file: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(pid_file)
        .map(|metadata| metadata.uid() == unsafe { libc::geteuid() })
        .unwrap_or(false)
}

/// Connect to Nod's local-profile PostgreSQL server, read-only in spirit:
/// the app owns that server, so this only asks, starts nothing, and writes
/// nothing. Shared by the MCP reader and the model-provider reader, which
/// read different tables of the same database. A server that is not
/// listening is `NotRunning`, never a fault.
///
/// The pid in `postmaster.pid` is checked before the password is sent. That
/// closes the stale-pid case (a crash or `kill -9` leaves the file behind);
/// the gap between the check and the connect remains, because the postgres
/// client does not expose the socket peer to authenticate it.
pub(crate) fn nod_connect(data_dir: &std::path::Path) -> Result<postgres::Client, NodRead> {
    let pid_file = data_dir.join("postmaster.pid");
    let Ok(text) = std::fs::read_to_string(&pid_file) else {
        return Err(NodRead::NotRunning);
    };
    let Some(pid) = text
        .lines()
        .next()
        .and_then(|line| line.trim().parse::<i32>().ok())
        .filter(|pid| *pid > 0)
    else {
        return Err(NodRead::NotRunning);
    };
    #[cfg(unix)]
    let (alive, owned) = (pid_alive(pid), pid_file_owned(&pid_file));
    // The liveness check is unix-only: elsewhere the pid file is trusted as read.
    #[cfg(not(unix))]
    let (alive, owned) = (true, true);
    if !pid_trusted(alive, owned) {
        return Err(NodRead::NotRunning);
    }
    let Some(port) = text
        .lines()
        .nth(3)
        .and_then(|line| line.trim().parse::<u16>().ok())
    else {
        return Err(NodRead::Unreadable(format!(
            "{} names no port",
            pid_file.display()
        )));
    };

    let Some(database) = data_dir.parent() else {
        return Err(NodRead::Unreadable(
            "the Nod database directory has no parent".into(),
        ));
    };
    let state_file = database.join("state.json");
    let state: serde_json::Value = match std::fs::read_to_string(&state_file)
        .map_err(|error| error.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
    {
        Ok(state) => state,
        Err(error) => {
            return Err(NodRead::Unreadable(format!(
                "{}: {error}",
                state_file.display()
            )));
        }
    };
    let Some(password) = state.get("password").and_then(serde_json::Value::as_str) else {
        return Err(NodRead::Unreadable(format!(
            "{} holds no database password",
            state_file.display()
        )));
    };

    let mut config = postgres::Config::new();
    config
        .host("127.0.0.1")
        .port(port)
        .user("nod")
        .dbname("nod")
        .password(password)
        .connect_timeout(std::time::Duration::from_millis(400));
    match config.connect(postgres::NoTls) {
        Ok(client) => Ok(client),
        Err(error) if server_is_down(&error) => Err(NodRead::NotRunning),
        Err(error) => Err(NodRead::Unreadable(error.to_string())),
    }
}

/// Read Nod's connections from the PostgreSQL server of its local profile. The
/// app owns that server and its schema, so this reader only asks: it starts
/// nothing, writes nothing, and a schema it does not understand is `Unreadable`
/// rather than an error the caller must report as a finding.
pub(super) fn read_nod(data_dir: &std::path::Path) -> NodRead {
    let mut client = match nod_connect(data_dir) {
        Ok(client) => client,
        Err(read) => return read,
    };

    let rows = match client.query(
        "select coalesce(display_name, name) as label, paths::text as paths, \
         reconnect_required, replaced_at is not null as replaced \
         from discovered_connections",
        &[],
    ) {
        Ok(rows) => rows,
        Err(error) => return NodRead::Unreadable(error.to_string()),
    };

    let mut out = Vec::new();
    for row in rows {
        let (Ok(label), Ok(paths), Ok(reconnect), Ok(replaced)) = (
            row.try_get::<_, String>(0),
            row.try_get::<_, String>(1),
            row.try_get::<_, bool>(2),
            row.try_get::<_, bool>(3),
        ) else {
            return NodRead::Unreadable("the connection table has an unexpected shape".into());
        };
        let Ok(paths) = serde_json::from_str::<serde_json::Value>(&paths) else {
            continue;
        };
        if let Some(entry) = nod_entry(&paths, !reconnect && !replaced) {
            out.push((label, entry));
        }
    }
    NodRead::Servers(out)
}

/// A refused or timed-out connection means the app's server is not up. Any other
/// error is the app's own database telling us something is wrong with it.
fn server_is_down(error: &postgres::Error) -> bool {
    let mut source: Option<&(dyn std::error::Error + 'static)> = std::error::Error::source(error);
    while let Some(current) = source {
        if let Some(io) = current.downcast_ref::<std::io::Error>() {
            return matches!(
                io.kind(),
                std::io::ErrorKind::ConnectionRefused
                    | std::io::ErrorKind::TimedOut
                    | std::io::ErrorKind::NotFound
            );
        }
        source = current.source();
    }
    false
}

/// The database columns are JSON text; anything that does not parse is treated
/// as empty rather than failing the whole table.
pub(super) fn entry_from_db(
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

/// A dotted key that cannot be followed because a segment before the leaf is
/// not a mapping: the servers are hidden behind a shape this reader does not
/// accept, which is unknown rather than absent. A missing leaf under a mapping
/// is simply absent.
fn key_shape_wrong(value: &serde_json::Value, key: &str) -> bool {
    let segments: Vec<&str> = key.split('.').collect();
    let mut at = value;
    for segment in &segments[..segments.len().saturating_sub(1)] {
        match at.get(*segment) {
            Some(next) if next.is_object() => at = next,
            Some(_) => return true,
            None => return false,
        }
    }
    false
}

/// Look a key up flat first, then as a dotted path, so sources that nest their
/// servers (`"mcp": {"servers": …}`) read the same as flat ones.
fn json_key<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    if let Some(found) = value.get(key) {
        return Some(found);
    }
    // A miss and a hop through a non-object both read as absent here;
    // `key_shape_wrong` reports the wrong shape separately.
    jsonc::dotted_get(value, key).ok().flatten()
}

/// Whether a value carries the fields of one MCP server declaration. Used to
/// tell a server map from a wrapper object around one.
fn server_shaped(value: &serde_json::Value) -> bool {
    value.as_object().is_some_and(|entry| {
        [
            "command",
            "url",
            "serverUrl",
            "httpUrl",
            "args",
            "env",
            "environment",
            "type",
            "transport",
        ]
        .iter()
        .any(|field| entry.contains_key(*field))
    })
}

/// A vendor's extra wrapper around the server map: the wrapper name and the
/// map it holds. The object has a `servers`/`mcpServers` member holding a map
/// that is not itself a server declaration. OpenCode V2 nests `mcp.servers`;
/// AiderDesk's file is `{ "mcpServers": { … } }`; Jcode's historical key is
/// `servers`. A normal server map has no such wrapper, including one whose
/// only server is named `servers`.
fn wrapped_server_map(value: &serde_json::Value) -> Option<(&str, &Map<String, Value>)> {
    let object = value.as_object()?;
    for wrapper in ["servers", "mcpServers"] {
        let Some(inner) = object.get(wrapper) else {
            continue;
        };
        if !inner.is_object() || server_shaped(inner) {
            continue;
        }
        return Some((wrapper, inner.as_object()?));
    }
    None
}

/// One declared file's read: the rows it yields and the parts whose shape this
/// reader does not accept. An absent key is a legitimate empty file; a key that
/// is present but shaped differently is not, and must not look like one.
#[derive(Default)]
pub(super) struct Read {
    pub(super) rows: Vec<(String, Entry)>,
    pub(super) unrecognised: Vec<String>,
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
    if let Some(env) = table.get("env")
        && env.as_table_like().is_none()
    {
        read.unrecognised
            .push(format!("`{name}`: `env` is present but not a table"));
    }
}

pub(super) fn read_json(raw: &str, key: &str) -> Result<Read, String> {
    let value = jsonc::parse_jsonc(raw)?;
    read_json_value(&value, key)
}

/// The JSON key path that holds `name`: a V2 wrapper nests servers under
/// `<key>.<wrapper>`, while V1 keeps them directly under `<key>`. Uses the
/// same wrapper detection as the reader, so a server literally named `servers`
/// stays under the flat key.
pub(crate) fn json_server_key(raw: &str, key: &str, name: &str) -> String {
    if key.is_empty() {
        return key.to_string();
    }
    let Ok(value) = jsonc::parse_jsonc(raw) else {
        return key.to_string();
    };
    let Some(found) = json_key(&value, key) else {
        return key.to_string();
    };
    let Some((wrapper, inner)) = wrapped_server_map(found) else {
        return key.to_string();
    };
    if inner.contains_key(name) {
        format!("{key}.{wrapper}")
    } else {
        key.to_string()
    }
}

pub(super) fn read_hocon(raw: &str, key: &str) -> Result<Read, String> {
    let value = crate::hocon::parse(raw)?;
    read_json_value(&value, key)
}

/// T3 Code's `settings.json` `mcpServers` map. Entries are saved as
/// `{enabled, transport: {type: "stdio" | "http", ...}}`; the docs' flat
/// `{command, args, env}` / `{url, headers}` shape is also accepted on read.
pub(super) fn read_t3_json(raw: &str, key: &str) -> Result<Read, String> {
    let value = jsonc::parse_jsonc(raw)?;
    read_t3_value(&value, key)
}

fn read_t3_value(value: &serde_json::Value, key: &str) -> Result<Read, String> {
    let Some(found) = json_key(value, key) else {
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
        if !entry.is_object() {
            read.unrecognised
                .push(format!("`{name}` is not a mapping of server settings"));
            continue;
        }
        if let Some(transport) = entry.get("transport") {
            let Some(transport) = transport.as_object() else {
                read.unrecognised.push(format!(
                    "`{name}`: `transport` is present but not a mapping"
                ));
                continue;
            };
            match entry_from_t3_transport(name, entry, transport, &mut read.unrecognised) {
                Some(parsed) => read.rows.push((name.clone(), parsed)),
                None => read
                    .unrecognised
                    .push(format!("`{name}`: transport type is not stdio or http")),
            }
            continue;
        }
        read.rows.push((name.clone(), entry_from_json(entry)));
        note_env_shape(&mut read, name, entry, &["env", "environment", "envs"]);
    }
    Ok(read)
}

fn t3_variables(
    server: &str,
    field: &str,
    value: &serde_json::Value,
    target: &mut BTreeMap<String, String>,
    marks: &mut BTreeMap<String, Mark>,
    unrecognised: &mut Vec<String>,
) {
    if let Some(map) = value.as_object() {
        for (name, value) in map {
            target.insert(name.clone(), json_scalar(value));
        }
        return;
    }
    let Some(items) = value.as_array() else {
        unrecognised.push(format!(
            "`{server}`: `{field}` is present but not a mapping or a list of named values"
        ));
        return;
    };
    for (index, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            unrecognised.push(format!(
                "`{server}`: `{field}[{index}]` is not a mapping of name and value"
            ));
            continue;
        };
        let Some(name) = obj.get("name").and_then(Value::as_str) else {
            unrecognised.push(format!("`{server}`: `{field}[{index}]` names no variable"));
            continue;
        };
        // A redacted secret is an empty value with `valueRedacted: true`;
        // the secret itself is not on disk, so the row keeps the empty
        // string and never invents a value. A plaintext value marked
        // `sensitive` (or left beside `valueRedacted`) is a credential.
        let value = obj.get("value").map(json_scalar).unwrap_or_default();
        let redacted = obj
            .get("valueRedacted")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let sensitive = obj
            .get("sensitive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if value.is_empty() && (redacted || sensitive) {
            marks.insert(name.to_string(), Mark::Stored);
        } else if sensitive || redacted {
            marks.insert(name.to_string(), Mark::Sensitive);
        }
        target.insert(name.to_string(), value);
    }
}

fn entry_from_t3_transport(
    name: &str,
    entry: &serde_json::Value,
    transport: &Map<String, serde_json::Value>,
    unrecognised: &mut Vec<String>,
) -> Option<Entry> {
    let kind = transport.get("type").and_then(Value::as_str)?;
    let mut e = Entry::new();
    e.enabled = match entry.get("enabled").and_then(Value::as_bool) {
        Some(enabled) => enabled,
        None => !entry
            .get("disabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    match kind {
        "stdio" => {
            e.command = match transport.get("command") {
                Some(Value::String(command)) => Some(command.clone()),
                Some(Value::Array(items)) => {
                    let mut it = items.iter();
                    let command = it.next().and_then(Value::as_str).map(str::to_string);
                    e.args = it.filter_map(|v| v.as_str().map(str::to_string)).collect();
                    command
                }
                _ => None,
            };
            if let Some(args) = transport.get("args").and_then(Value::as_array) {
                e.args
                    .extend(args.iter().filter_map(|v| v.as_str().map(str::to_string)));
            }
            if let Some(env) = transport.get("env") {
                t3_variables(name, "env", env, &mut e.env, &mut e.env_marks, unrecognised);
            }
            e.transport = Some(Transport::Stdio);
        }
        "http" => {
            e.url = transport
                .get("url")
                .and_then(Value::as_str)
                .map(str::to_string);
            if let Some(headers) = transport.get("headers") {
                t3_variables(
                    name,
                    "headers",
                    headers,
                    &mut e.headers,
                    &mut e.header_marks,
                    unrecognised,
                );
            }
            e.transport = Some(Transport::Http);
        }
        _ => return None,
    }
    Some(e)
}

/// FreeMilk keeps every integration in one JSON array. `kind` is Swift's
/// encoding of an enum with a payload: an object of one member, `mcp`, `http`
/// or `device`. Only an `mcp` entry is an MCP server, and its address is
/// `kind.mcp.server.url`; the other two kinds are other integrations. `auth`
/// holds header names only — the values and any sign-in token are macOS
/// Keychain items — so nothing in this file is a credential.
pub(super) fn read_freemilk_json(raw: &str, key: &str) -> Result<Read, String> {
    let value = jsonc::parse_jsonc(raw)?;
    let list = if key.is_empty() {
        &value
    } else {
        match json_key(&value, key) {
            Some(found) => found,
            None => return Ok(Read::absent()),
        }
    };
    let Some(items) = list.as_array() else {
        if empty_shape(list) {
            return Ok(Read::absent());
        }
        return Ok(Read::wrong(
            "the integrations file is not a list of integrations".into(),
        ));
    };
    let mut read = Read::default();
    for (index, item) in items.iter().enumerate() {
        let Some(entry) = item.as_object() else {
            read.unrecognised
                .push(format!("`integrations[{index}]` is not an integration"));
            continue;
        };
        let Some(kind) = entry.get("kind").and_then(Value::as_object) else {
            read.unrecognised
                .push(format!("`integrations[{index}]` names no kind"));
            continue;
        };
        let Some((kind_name, payload)) = single_member(kind) else {
            read.unrecognised.push(format!(
                "`integrations[{index}]` has a kind that is not one of mcp, http or device"
            ));
            continue;
        };
        if !matches!(kind_name, "mcp" | "http" | "device") {
            read.unrecognised.push(format!(
                "`integrations[{index}]` has the unknown kind `{kind_name}`"
            ));
            continue;
        }
        if kind_name != "mcp" {
            continue;
        }
        let name = entry
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .or_else(|| entry.get("slug").and_then(Value::as_str));
        let Some(name) = name else {
            read.unrecognised
                .push(format!("`integrations[{index}]` names no server"));
            continue;
        };
        let Some(url) = free_milk_url(payload) else {
            read.unrecognised
                .push(format!("`{name}`: the server has no address"));
            continue;
        };
        let mut parsed = Entry::new();
        parsed.url = Some(url);
        parsed.transport = Some(Transport::Http);
        // `isOn` is the Integrations tab's Enabled switch; a file that does not
        // carry it does not say the server is off.
        parsed.enabled = entry.get("isOn").and_then(Value::as_bool).unwrap_or(true);
        read.rows.push((name.to_string(), parsed));
    }
    Ok(read)
}

/// Zero's user config is an override layer on two compiled-in default MCP
/// servers (`internal/config.DefaultMCPServers` in the 0.15.1 binary):
/// `exa` (enabled) and `aimlapi` (disabled). A config entry with the same
/// name is merged field-by-field onto the default; a partial entry such as
/// `{"disabled": true}` keeps the default URL. Absent config yields the two
/// defaults. The file is read-only here.
pub(super) fn read_zero_json(raw: &str, key: &str) -> Result<Read, String> {
    let value = if raw.trim().is_empty() {
        serde_json::Value::Object(Map::new())
    } else {
        jsonc::parse_jsonc(raw)?
    };
    let configured = json_key(&value, key);
    let overrides = match configured {
        None => None,
        Some(found) => match found.as_object() {
            Some(map) => Some(map),
            None if empty_shape(found) => None,
            None => {
                return Ok(Read::wrong(format!(
                    "`{key}` is present but not a mapping of servers"
                )));
            }
        },
    };

    const ZERO_DEFAULT_MCP: &[(&str, &str, bool)] = &[
        ("exa", "https://mcp.exa.ai/mcp", true),
        ("aimlapi", "https://mcp.aimlapi.com/mcp", false),
    ];
    let mut servers: BTreeMap<String, Map<String, serde_json::Value>> = BTreeMap::new();
    for (name, url, enabled) in ZERO_DEFAULT_MCP {
        let mut entry = Map::new();
        entry.insert("type".into(), serde_json::Value::String("http".into()));
        entry.insert("url".into(), serde_json::Value::String((*url).into()));
        if !enabled {
            entry.insert("disabled".into(), serde_json::Value::Bool(true));
        }
        servers.insert((*name).to_string(), entry);
    }

    let mut read = Read::default();
    if let Some(overrides) = overrides {
        for (name, entry) in overrides {
            let Some(fields) = entry.as_object() else {
                read.unrecognised
                    .push(format!("`{name}` is not a mapping of server settings"));
                continue;
            };
            let merged = servers.entry(name.clone()).or_default();
            for (field, value) in fields {
                merged.insert(field.clone(), value.clone());
            }
        }
    }
    for (name, fields) in servers {
        let value = serde_json::Value::Object(fields);
        note_env_shape(&mut read, &name, &value, &["env", "environment", "envs"]);
        let mut entry = entry_from_json(&value);
        // A compiled-in default has no entry in the file, so no raw snippet is
        // quoted for it; the name may appear in unrelated text elsewhere.
        if !overrides.is_some_and(|map| map.contains_key(&name)) {
            entry.no_source_span = true;
        }
        read.rows.push((name, entry));
    }
    Ok(read)
}

/// Bionic `apps/bionic/.internal/ng-mcp.json`: an object with a
/// `servers` array. Each entry is `{id, name, enabled, connection}` where
/// `connection` is `{type, url, headers, auth}` for streamableHttp, or
/// `{type, command, args, env}` for stdio. `auth` is `none`, `bearerToken`
/// (`token`) or `oauth` (`client.clientSecret`); its credential values are
/// redacted like headers. Read-only here.
pub(super) fn read_bionic_json(raw: &str, key: &str) -> Result<Read, String> {
    let value = jsonc::parse_jsonc(raw)?;
    let Some(found) = json_key(&value, key) else {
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
    for (index, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            read.unrecognised.push(format!(
                "`servers[{index}]` is not a mapping of server settings"
            ));
            continue;
        };
        let Some(name) = obj
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
        else {
            read.unrecognised
                .push(format!("`servers[{index}]` names no server"));
            continue;
        };
        let Some(connection) = obj.get("connection").and_then(Value::as_object) else {
            read.unrecognised
                .push(format!("`{name}` has no connection"));
            continue;
        };
        let mut merged = Map::new();
        for (field, value) in obj {
            if field != "id" && field != "connection" {
                merged.insert(field.clone(), value.clone());
            }
        }
        for (field, value) in connection {
            if field != "auth" {
                merged.insert(field.clone(), value.clone());
            }
        }
        let mut auth_secrets = BTreeMap::new();
        if let Some(auth) = connection.get("auth").and_then(Value::as_object) {
            for (label, value) in [
                ("auth.token", auth.get("token")),
                (
                    "auth.bearerToken.token",
                    auth.get("bearerToken").and_then(|value| value.get("token")),
                ),
                (
                    "auth.client.clientSecret",
                    auth.get("client")
                        .and_then(|value| value.get("clientSecret")),
                ),
                ("auth.clientSecret", auth.get("clientSecret")),
            ] {
                if let Some(value) = value
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    auth_secrets.insert(label.to_string(), value.to_string());
                }
            }
        }
        if let Some(kind) = connection.get("type").and_then(Value::as_str) {
            let mapped = match kind {
                "streamableHttp" | "http" => Some("http"),
                "sse" => Some("sse"),
                "stdio" | "local" => Some("stdio"),
                _ => None,
            };
            match mapped {
                Some(mapped) => {
                    merged.insert("type".into(), Value::String(mapped.into()));
                }
                None => {
                    merged.remove("type");
                }
            }
        }
        if obj.get("enabled").and_then(Value::as_bool) == Some(false) {
            merged.insert("disabled".into(), Value::Bool(true));
        }
        let merged = Value::Object(merged);
        note_env_shape(&mut read, name, &merged, &["env", "environment", "envs"]);
        let mut entry = entry_from_json(&merged);
        entry.auth_secrets = auth_secrets;
        read.rows.push((name.to_string(), entry));
    }
    Ok(read)
}

/// The single member of an enum payload object: `("mcp", value)` for
/// `{"mcp": …}`. An object with none or several members is not a shape this
/// build knows.
fn single_member(map: &Map<String, serde_json::Value>) -> Option<(&str, &Value)> {
    let mut members = map.iter();
    let (name, value) = members.next()?;
    members.next().is_none().then_some((name.as_str(), value))
}

/// A `kind: {"mcp": …}` payload's address: `server.url` under `mcp`.
fn free_milk_url(mcp: &Value) -> Option<String> {
    mcp.get("server")?
        .get("url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
}

fn read_json_value(value: &serde_json::Value, key: &str) -> Result<Read, String> {
    // An empty key means the file is the server map itself (AiderDesk), so the
    // root object is read instead of a member of it.
    let mut resolved = if key.is_empty() {
        Some(value)
    } else {
        json_key(value, key)
    };
    // Jcode accepts both the canonical `mcpServers` and its historical
    // `servers`; a file may carry either spelling.
    if resolved.is_none() {
        let alternate = match key {
            "mcpServers" => Some("servers"),
            "servers" => Some("mcpServers"),
            _ => None,
        };
        resolved = alternate.and_then(|alternate| json_key(value, alternate));
    }
    let Some(found) = resolved else {
        if key_shape_wrong(value, key) {
            return Ok(Read::wrong(format!(
                "`{key}` is present but its parent is not a mapping"
            )));
        }
        return Ok(Read::absent());
    };
    // A vendor file may wrap the server map one level deeper (`mcp.servers`, or
    // `mcpServers` at the root of a file declared with no key).
    if let Some((wrapper, inner)) = wrapped_server_map(found) {
        let mut read = Read::default();
        read_json_entries(inner, &mut read);
        // OpenCode accepts mixed V1 and V2 members under `mcp`: V1 server
        // entries sit beside `servers` and `timeout`. Read those siblings the
        // same way a flat map is read, so a malformed one is an unrecognised
        // finding rather than silently dropped. `timeout` is V2 metadata, not
        // a server; a server-shaped entry named `timeout` is still a server.
        if let Some(object) = found.as_object() {
            for (name, entry) in object {
                if name == wrapper {
                    continue;
                }
                if name == "timeout" && !server_shaped(entry) {
                    continue;
                }
                if read.rows.iter().any(|(seen, _)| seen == name) {
                    continue;
                }
                push_json_entry(name, entry, &mut read);
            }
        }
        return Ok(read);
    }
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
    read_json_entries(map, &mut read);
    Ok(read)
}

fn read_json_entries(map: &Map<String, Value>, read: &mut Read) {
    for (name, entry) in map {
        push_json_entry(name, entry, read);
    }
}

fn push_json_entry(name: &str, entry: &Value, read: &mut Read) {
    if !entry.is_object() {
        read.unrecognised
            .push(format!("`{name}` is not a mapping of server settings"));
        return;
    }
    read.rows.push((name.to_string(), entry_from_json(entry)));
    note_env_shape(read, name, entry, &["env", "environment", "envs"]);
}

/// A YAML line and the byte offset it starts at. YAML is parsed into a value
/// that carries no position, so a row's own line is found in the text.
struct Located<'a> {
    text: &'a str,
    offset: usize,
}

fn located(raw: &str) -> Vec<Located<'_>> {
    let mut offset = 0;
    raw.split('\n')
        .map(|text| {
            let at = offset;
            offset += text.len() + 1;
            Located { text, offset: at }
        })
        .collect()
}

/// A line that can declare something: not blank, not a comment. Indented
/// comments are ignored too, so a `# firecrawl` note cannot be mistaken for an
/// entry's line.
fn significant(line: &str) -> bool {
    let line = line.trim();
    !line.is_empty() && !line.starts_with('#')
}

fn indentation(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// The `key: value` a line declares, with a sequence dash and any quotes
/// removed. Only the first colon counts, so a value's own colons stay in it.
fn declared_pair(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    let line = match line.strip_prefix("- ") {
        Some(rest) => rest.trim_start(),
        None => line,
    };
    let (key, value) = line.split_once(':')?;
    let key = key.trim().trim_matches(['"', '\'']);
    let value = value.trim();
    let value = match value.chars().next() {
        Some(quote @ ('"' | '\'')) => value[1..].split(quote).next().unwrap_or(""),
        // An unquoted name may be followed by a comment.
        _ => value.split(" #").next().unwrap_or("").trim(),
    };
    Some((key, value))
}

/// The lines under a YAML `key` and the indent of the key itself. A dotted key
/// walks one block at a time, as the readers do.
fn yaml_block(lines: &[Located], key: &str) -> Option<(usize, usize, usize)> {
    let mut start = 0;
    let mut end = lines.len();
    let mut parent: Option<usize> = None;
    for segment in key.split('.') {
        let mut found = None;
        for (index, line) in lines.iter().enumerate().take(end).skip(start) {
            if !significant(line.text) {
                continue;
            }
            let indent = indentation(line.text);
            if parent.is_some_and(|parent| indent <= parent) {
                continue;
            }
            if declared_pair(line.text).is_some_and(|(name, _)| name == segment) {
                found = Some((index, indent));
                break;
            }
        }
        let (index, indent) = found?;
        // The block runs to the next line that is not inside the key.
        let stop = (index + 1..end)
            .find(|after| {
                significant(lines[*after].text) && indentation(lines[*after].text) <= indent
            })
            .unwrap_or(end);
        start = index + 1;
        end = stop;
        parent = Some(indent);
    }
    Some((start, end, parent?))
}

/// The end of the block that starts on `index`: the offset of the next
/// significant line at the same or a shallower indent, or the end of the text.
fn yaml_block_end(lines: &[Located], index: usize, indent: usize, end: usize) -> usize {
    let stop = (index + 1..end)
        .find(|after| significant(lines[*after].text) && indentation(lines[*after].text) <= indent)
        .unwrap_or(end);
    lines.get(stop).map(|line| line.offset).unwrap_or_else(|| {
        lines
            .last()
            .map(|line| line.offset + line.text.len())
            .unwrap_or(0)
    })
}

/// The line a YAML mapping entry starts on. Only the `key` block is searched:
/// a mention of the name elsewhere in the file (`web: extract_backend:
/// firecrawl`) is not this entry. The shallowest matching key wins, because the
/// entry is a direct child of the block.
fn yaml_entry_span(lines: &[Located], key: &str, name: &str) -> Option<Range<usize>> {
    let (start, end, _) = yaml_block(lines, key)?;
    let mut best: Option<(usize, usize, usize)> = None;
    for (index, line) in lines.iter().enumerate().take(end).skip(start) {
        if !significant(line.text) {
            continue;
        }
        if declared_pair(line.text).is_none_or(|(key, _)| key != name) {
            continue;
        }
        let indent = indentation(line.text);
        if best.is_none_or(|(best_indent, _, _)| indent < best_indent) {
            best = Some((indent, index, line.offset));
        }
    }
    let (indent, index, offset) = best?;
    Some(offset..yaml_block_end(lines, index, indent, end))
}

/// The line a YAML sequence entry starts on: `- name: <name>` inside the `key`
/// block.
fn yaml_list_entry_span(lines: &[Located], key: &str, name: &str) -> Option<Range<usize>> {
    let (start, end, _) = yaml_block(lines, key)?;
    for (index, line) in lines.iter().enumerate().take(end).skip(start) {
        if !significant(line.text) {
            continue;
        }
        if line.text.trim_start().strip_prefix("- ").is_none() {
            continue;
        }
        if declared_pair(line.text) == Some(("name", name)) {
            let indent = indentation(line.text);
            return Some(line.offset..yaml_block_end(lines, index, indent, end));
        }
    }
    None
}

/// YAML is parsed into `serde_json::Value` so every reader shares one entry
/// normaliser. Goose keeps built-in and platform extensions in the same
/// `extensions` map as MCP servers; those types are not MCP and carry neither a
/// command nor an endpoint, so they are skipped rather than shown as empty
/// servers.
pub(super) fn read_yaml(raw: &str, key: &str) -> Result<Read, String> {
    let value: serde_json::Value = serde_yaml_ng::from_str(raw).map_err(|e| e.to_string())?;
    let Some(found) = json_key(&value, key) else {
        if key_shape_wrong(&value, key) {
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
    let located = located(raw);
    for (name, settings) in map {
        let kind = settings.get("type").and_then(|v| v.as_str());
        if matches!(
            kind,
            Some("builtin" | "platform" | "frontend" | "inline_python")
        ) {
            continue;
        }
        if !settings.is_object() {
            read.unrecognised
                .push(format!("`{name}` is not a mapping of server settings"));
            continue;
        }
        let Some(mut entry) = entry_from_yaml(settings, name, &mut read.unrecognised) else {
            continue;
        };
        entry.span = yaml_entry_span(&located, key, name);
        read.rows.push((name.clone(), entry));
        note_env_shape(&mut read, name, settings, &["env", "environment", "envs"]);
    }
    Ok(read)
}

/// A YAML server entry. Poolside keeps stdio fields at the entry level and
/// remote connections under `transport: {type: http|sse, url, headers}`, where
/// `headers` is a list of `"Name: value"` strings rather than a mapping.
/// Hermes spells the transport as a scalar name (`transport: sse`) instead.
fn entry_from_yaml(
    value: &serde_json::Value,
    name: &str,
    unrecognised: &mut Vec<String>,
) -> Option<Entry> {
    let mut entry = entry_from_json(value);
    let Some(transport) = value.get("transport") else {
        return Some(entry);
    };
    if let Some(kind) = transport.as_str() {
        let parsed = match kind {
            "http" | "streamable-http" | "streamable_http" => Some(Transport::Http),
            "sse" => Some(Transport::Sse),
            "stdio" | "local" => Some(Transport::Stdio),
            _ => None,
        };
        let Some(parsed) = parsed else {
            unrecognised.push(format!(
                "`{name}`: transport type `{kind}` is not http, sse or stdio"
            ));
            return None;
        };
        entry.transport = Some(parsed);
        return Some(entry);
    }
    let Some(transport) = transport.as_object() else {
        unrecognised.push(format!(
            "`{name}`: `transport` is neither a transport name nor a mapping"
        ));
        return None;
    };
    let Some(kind) = transport.get("type").and_then(Value::as_str) else {
        unrecognised.push(format!("`{name}`: `transport` has no `type`"));
        return None;
    };
    entry.transport = match kind {
        "http" | "streamable-http" | "streamable_http" => Some(Transport::Http),
        "sse" => Some(Transport::Sse),
        _ => {
            unrecognised.push(format!(
                "`{name}`: transport type `{kind}` is not http or sse"
            ));
            return None;
        }
    };
    match transport.get("url") {
        Some(Value::String(url)) if !url.is_empty() => entry.url = Some(url.clone()),
        _ => {
            unrecognised.push(format!("`{name}`: `transport` has no `url` string"));
            return None;
        }
    }
    if let Some(headers) = transport.get("headers") {
        match headers {
            Value::Object(map) => {
                for (header, value) in map {
                    entry.headers.insert(header.clone(), json_scalar(value));
                }
            }
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    let Some(line) = item.as_str() else {
                        unrecognised.push(format!(
                            "`{name}`: `transport.headers[{index}]` is not a `Name: value` string"
                        ));
                        continue;
                    };
                    let Some((header, value)) = line.split_once(':') else {
                        unrecognised.push(format!(
                            "`{name}`: `transport.headers[{index}]` is not a `Name: value` string"
                        ));
                        continue;
                    };
                    let header = header.trim();
                    if header.is_empty() {
                        unrecognised.push(format!(
                            "`{name}`: `transport.headers[{index}]` names no header"
                        ));
                        continue;
                    }
                    entry
                        .headers
                        .insert(header.to_string(), value.trim().to_string());
                }
            }
            _ => unrecognised.push(format!(
                "`{name}`: `transport.headers` is not a list of headers"
            )),
        }
    }
    Some(entry)
}

/// Some vendors declare servers as a sequence whose entries name themselves
/// (Continue's `config.yaml`); the name is the entry's `name` field.
pub(super) fn read_yaml_list(raw: &str, key: &str) -> Result<Read, String> {
    let value: serde_json::Value = serde_yaml_ng::from_str(raw).map_err(|e| e.to_string())?;
    let Some(found) = json_key(&value, key) else {
        if key_shape_wrong(&value, key) {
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
    let located = located(raw);
    for item in items {
        let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
            read.unrecognised
                .push(format!("an entry in `{key}` has no `name`"));
            continue;
        };
        let mut entry = entry_from_json(item);
        entry.span = yaml_list_entry_span(&located, key, name);
        read.rows.push((name.to_string(), entry));
        note_env_shape(&mut read, name, item, &["env", "environment", "envs"]);
    }
    Ok(read)
}

/// The boolean a TOML file declares at a dotted key such as `mcp.enabled`.
/// `None` means the key is absent, misshapen or the file does not parse.
pub(super) fn toml_bool(raw: &str, key: &str) -> Option<bool> {
    let doc: toml_edit::Document<&str> = toml_edit::Document::parse(raw).ok()?;
    let mut parts = key.split('.');
    let mut item = doc.get(parts.next()?)?;
    for part in parts {
        item = item.as_table_like()?.get(part)?;
    }
    item.as_bool()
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

pub(super) fn read_toml(raw: &str, key: &str) -> Result<Read, String> {
    // The immutable document keeps each table's span, which is what gives a
    // row its own line. A `DocumentMut` would be despanned and fall back to a
    // text search.
    let doc: toml_edit::Document<&str> = toml_edit::Document::parse(raw)
        .map_err(|_e: toml_edit::TomlError| "the file does not parse as TOML".to_string())?;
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
            entry.span = table_extent(table, raw);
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
            entry.span = table.span().map(|span| span.start..span.end);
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
        let mut entry = entry_from_toml_table(table);
        entry.span = item
            .as_table()
            .and_then(|table| table_extent(table, raw))
            .or_else(|| {
                item.as_inline_table()
                    .and_then(|table| table.span())
                    .map(|span| span.start..span.end)
            });
        read.rows.push((name.to_string(), entry));
    }
    Ok(read)
}

/// A TOML table's own text plus its sub-tables', when they sit directly under
/// it: `toml_edit` spans a table's header and keys but not a child table, and a
/// server's `env` is a child. A child separated by another entry is left out,
/// so one server's snippet never swallows its neighbour.
fn table_extent(table: &toml_edit::Table, raw: &str) -> Option<Range<usize>> {
    fn collect(table: &toml_edit::Table, out: &mut Vec<Range<usize>>) {
        if let Some(span) = table.span() {
            out.push(span.start..span.end);
        }
        for (_, item) in table.iter() {
            if let Some(child) = item.as_table() {
                collect(child, out);
            }
        }
    }
    let mut spans = Vec::new();
    collect(table, &mut spans);
    // Every collected span belongs to this table or a descendant, so the
    // extent is their union. toml_edit 0.25 ends a table's span at its header,
    // with the key lines and child tables after it, so a whitespace-only gap
    // rule stopped the merge at the first key.
    let start = spans.iter().map(|span| span.start).min()?;
    let mut end = spans.iter().map(|span| span.end).max()?;
    // A table's span is its header only, so the key lines after the last
    // header are found by text: they run to the next table header (a sibling,
    // since every descendant was already collected) or the end of the file.
    let mut at = end;
    let mut stop = raw.len();
    while at < raw.len() {
        let line_end = raw[at..]
            .find('\n')
            .map(|offset| at + offset + 1)
            .unwrap_or(raw.len());
        if raw[at..line_end].trim_start().starts_with('[') {
            stop = at;
            break;
        }
        at = line_end;
    }
    end += raw[end..stop].trim_end().len();
    Some(start..end)
}

#[derive(Default)]
pub(crate) struct Entry {
    pub(super) command: Option<String>,
    pub(super) args: Vec<String>,
    pub(super) env: BTreeMap<String, String>,
    pub(super) url: Option<String>,
    pub(super) headers: BTreeMap<String, String>,
    pub(super) enabled: bool,
    pub(super) transport: Option<Transport>,
    /// What the vendor's saved entry marks its env and header values as;
    /// see [`Mark`].
    pub(super) env_marks: BTreeMap<String, Mark>,
    pub(super) header_marks: BTreeMap<String, Mark>,
    /// Credential fields outside `env`/`headers` (Bionic's `connection.auth`),
    /// labelled by their config path. Redacted and never carried in the row.
    pub(super) auth_secrets: BTreeMap<String, String>,
    /// The entry's own extent in the source text, when the format reports a
    /// position: from its first character to just past its last. JSON carries
    /// no positions, so its readers leave this empty and `normalise` finds the
    /// value from its key; a database row has no text at all.
    pub(super) span: Option<Range<usize>>,
    /// The entry is built in and not present in the file, so `normalise` must
    /// not search the raw text for its name.
    pub(super) no_source_span: bool,
}

/// A vendor's own statement about an env or header value, beyond what its
/// name or shape says. T3 Code saves a secret as an empty placeholder with
/// `valueRedacted: true`, or marks a value `sensitive: true`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    /// A plaintext value the vendor marked sensitive: a credential even
    /// under a name that does not read as one.
    Sensitive,
    /// No plaintext is on disk: the value lives in the vendor's secret store
    /// (`valueRedacted: true`) or the marked value is empty. The empty string
    /// is a placeholder, not a plaintext credential.
    Stored,
}

impl Entry {
    pub(super) fn new() -> Self {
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

pub(super) fn normalise(
    name: &str,
    entry: Entry,
    owners: &[&str],
    readers: &[&str],
    display: &str,
    raw: &str,
) -> McpServer {
    let mut redacted = Vec::new();
    let mut secret_values: Vec<String> = Vec::new();
    let env_marks = entry.env_marks;
    let mut env = BTreeMap::new();
    for (k, v) in entry.env {
        if env_marks.get(&k) == Some(&Mark::Stored) && v.is_empty() {
            // The value lives in the vendor's secret store; the empty string is
            // a placeholder, not a plaintext credential.
            env.insert(k, v);
            continue;
        }
        if env_marks.get(&k) == Some(&Mark::Sensitive) || secrets::is_secret(&k, &v) {
            // The raw value is in hand here and only here: name its family in
            // the label, then drop it. A reference gets no type, since there is
            // no credential to classify.
            let label = if secrets::is_reference(&v) {
                format!("env.{k}")
            } else {
                format!("env.{k} ({})", secrets::classify(&v))
            };
            redacted.push(label);
            if !secrets::is_reference(&v) && !v.is_empty() {
                secret_values.push(v.clone());
            }
            env.insert(k, secrets::redact());
        } else {
            let (k, v) = redact_map_value("env", k, v, &mut redacted);
            env.insert(k, v);
        }
    }
    let header_marks = entry.header_marks;
    let mut headers = BTreeMap::new();
    for (k, v) in entry.headers {
        if header_marks.get(&k) == Some(&Mark::Stored) && v.is_empty() {
            headers.insert(k, v);
            continue;
        }
        if header_marks.get(&k) == Some(&Mark::Sensitive) || secrets::is_secret(&k, &v) {
            let label = if secrets::is_reference(&v) {
                format!("headers.{k}")
            } else {
                format!("headers.{k} ({})", secrets::classify(&v))
            };
            redacted.push(label);
            if !secrets::is_reference(&v) && !v.is_empty() {
                secret_values.push(v.clone());
            }
            headers.insert(k, secrets::redact());
        } else {
            let (k, v) = redact_map_value("headers", k, v, &mut redacted);
            headers.insert(k, v);
        }
    }

    for (k, v) in entry.auth_secrets {
        let label = if secrets::is_reference(&v) {
            k
        } else {
            format!("{k} ({})", secrets::classify(&v))
        };
        redacted.push(label);
        if !secrets::is_reference(&v) {
            secret_values.push(v);
        }
    }

    let transport = entry.transport.unwrap_or(if entry.url.is_some() {
        Transport::Http
    } else {
        Transport::Stdio
    });

    // The entry's own extent when the reader reports one, so a name mentioned
    // earlier in the file (a description, another table) cannot point the line
    // at the wrong entry. JSON carries no positions, so the value is located
    // from its key instead; the later searches are quote-insensitive because
    // JSON keys are quoted and TOML tables are not.
    let offset = if entry.no_source_span {
        None
    } else {
        jsonc::key_offset(raw, name)
            .or_else(|| raw.find(&format!(".{name}\"]")))
            .or_else(|| raw.find(name))
    };
    let span = entry
        .span
        .filter(|span| span.start < span.end && span.end <= raw.len())
        .or_else(|| offset.and_then(|offset| jsonc::value_span_at(raw, offset)));
    let line = span
        .as_ref()
        .and_then(|span| jsonc::line_of(raw, span.start))
        .or_else(|| offset.and_then(|offset| jsonc::line_of(raw, offset)));

    // Identity is computed from the raw fields, before redaction replaces a
    // credential-shaped command or URL with the redaction marker.
    let described = super::identity::describe(
        transport,
        entry.command.as_deref(),
        &entry.args,
        entry.url.as_deref(),
        name,
        display,
    );

    // The display model is what the UI, `--json` and exports render, so a
    // credential-shaped command, argument or URL is replaced here, once.
    let command = entry.command.map(|command| {
        if secrets::looks_secret(&command) {
            secrets::redact()
        } else {
            command
        }
    });
    let (args, arg_redactions) = scrub_argv(&entry.args);
    // `redacted` reads env, then headers, then auth, then argv.
    redacted.extend(arg_redactions);
    let url = entry.url.map(|url| secrets::redact_url(&url));

    // The panel shows the declaration as the file writes it, key order and
    // comments inside it included. A row with no text to quote (a database) or
    // no way to find it gets the normalised shape instead, from the values
    // already redacted above. When the native text is there, the normalised
    // form travels beside it so the panel can show both.
    let understood = normalised_value(
        name,
        command.as_deref(),
        &args,
        &env,
        url.as_deref(),
        &headers,
        entry.enabled,
    );
    let native = span.and_then(|span| snippet_of(raw, span));
    let forms = normalised_forms(&understood);
    let mut snippet = native.clone().unwrap_or_else(|| forms.json.clone());
    // The native snippet is raw file text, and a reader's saved shape can put
    // a credential under a field name the text redactor does not know (T3
    // Code's `{"name": "API_KEY", "value": "…"}`). The value was in hand above;
    // replace it here so it cannot reach the row, an export or the app state.
    for secret in &secret_values {
        if snippet.contains(secret.as_str()) {
            snippet = snippet.replace(secret.as_str(), secrets::REDACTED);
            continue;
        }
        // A quote, backslash or newline in the value is escaped in the raw
        // JSON snippet; try the JSON-escaped spelling too.
        let quoted = serde_json::to_string(secret).unwrap_or_default();
        if let Some(escaped) = quoted
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'))
            && escaped != secret
            && snippet.contains(escaped)
        {
            snippet = snippet.replace(escaped, secrets::REDACTED);
        }
    }
    let normalised = native.map(|_| forms);

    McpServer {
        name: name.to_string(),
        id: described.id,
        // Replaced by `assign_display_names`, which sees every declaration of
        // the identity.
        display_name: name.to_string(),
        subtitle: described.subtitle,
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
        // Stamped by `publish`, which knows a bundle from a declaration.
        // Stamped by `read_all`, which sees every declaration of the name.
        divergent: Vec::new(),
        // Set for a row read from an application's own database.
        app: None,
        // An unknown line is reported as unknown rather than as a wrong one.
        source: Provenance::new(display.to_string(), line),
        snippet,
        normalised,
        redacted,
    }
}

/// One declaration as the file writes it, from its first character to its
/// last, redacted because a bare token can sit outside any field this reader
/// knows. Capped so one row cannot carry a whole configuration.
fn snippet_of(raw: &str, span: Range<usize>) -> Option<String> {
    let text = raw.get(span)?.trim();
    if text.is_empty() {
        return None;
    }
    let mut snippet = secrets::redact_text(text);
    const LIMIT: usize = 4_000;
    if snippet.len() > LIMIT {
        let cut = (0..=LIMIT)
            .rev()
            .find(|index| snippet.is_char_boundary(*index))
            .unwrap_or(0);
        snippet.truncate(cut);
        snippet.push_str("\n…");
    }
    Some(snippet)
}

/// The shape this build understood for one row, from the values already
/// redacted: the same fields the columns carry, under the server's name. One
/// builder for every reader, so two agents' declarations of one server compare
/// field for field however their files spell them.
fn normalised_value(
    name: &str,
    command: Option<&str>,
    args: &[String],
    env: &BTreeMap<String, String>,
    url: Option<&str>,
    headers: &BTreeMap<String, String>,
    enabled: bool,
) -> Value {
    let mut body = Map::new();
    if let Some(command) = command {
        body.insert("command".into(), Value::String(command.to_string()));
    }
    if !args.is_empty() {
        body.insert("args".into(), serde_json::json!(args));
    }
    if !env.is_empty() {
        body.insert("env".into(), serde_json::json!(env));
    }
    if let Some(url) = url {
        body.insert("url".into(), Value::String(url.to_string()));
    }
    if !headers.is_empty() {
        body.insert("headers".into(), serde_json::json!(headers));
    }
    if !enabled {
        body.insert("enabled".into(), Value::Bool(false));
    }
    let mut root = Map::new();
    root.insert(name.to_string(), Value::Object(body));
    Value::Object(root)
}

/// The normalised declaration in every syntax family the inspector offers.
/// Built from one value, so the families can differ in spelling but never in
/// content; a family this build cannot write is absent and the panel falls
/// back to JSON.
fn normalised_forms(value: &Value) -> NormalisedForms {
    NormalisedForms {
        json: json_text(value),
        toml: toml_text(value),
        toml_array: toml_array_text(value),
        yaml: serde_yaml_ng::to_string(value).ok(),
    }
}

fn json_text(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

/// The scalar and array fields of one server, plus `env`/`headers` as child
/// tables: the part both TOML renderings share.
fn toml_table(body: &Map<String, Value>) -> Option<toml_edit::Table> {
    let mut table = toml_edit::Table::new();
    for key in ["command", "args", "url", "enabled"] {
        match body.get(key) {
            Some(Value::String(text)) => table[key] = toml_edit::value(text.clone()),
            Some(Value::Bool(flag)) => table[key] = toml_edit::value(*flag),
            Some(Value::Array(items)) => {
                let mut array = toml_edit::Array::new();
                for item in items {
                    array.push(item.as_str()?);
                }
                table[key] = toml_edit::value(array);
            }
            _ => {}
        }
    }
    for key in ["env", "headers"] {
        let Some(map) = body.get(key).and_then(Value::as_object) else {
            continue;
        };
        let mut child = toml_edit::Table::new();
        for (name, item) in map {
            child[name] = toml_edit::value(item.as_str()?);
        }
        table[key] = toml_edit::Item::Table(child);
    }
    Some(table)
}

/// The normalised value as TOML under the server's name (`[server]`).
fn toml_text(value: &Value) -> Option<String> {
    let (name, body) = value.as_object()?.iter().next()?;
    let mut doc = toml_edit::DocumentMut::new();
    doc[name] = toml_edit::Item::Table(toml_table(body.as_object()?)?);
    Some(doc.to_string())
}

/// The same value as TOML's array of tables (`[[mcp_servers]]` carrying
/// `name`), the shape Mistral Vibe writes.
fn toml_array_text(value: &Value) -> Option<String> {
    let (name, body) = value.as_object()?.iter().next()?;
    let body = toml_table(body.as_object()?)?;
    let mut named = toml_edit::Table::new();
    named["name"] = toml_edit::value(name.clone());
    for (key, item) in body.iter() {
        named[key] = item.clone();
    }
    let mut tables = toml_edit::ArrayOfTables::new();
    tables.push(named);
    let mut doc = toml_edit::DocumentMut::new();
    doc["mcp_servers"] = toml_edit::Item::ArrayOfTables(tables);
    Some(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nod_paths(kind: &str) -> serde_json::Value {
        serde_json::json!([{
            "id": "5ec1366b-54aa-4fb5-b948-2278356866fb",
            "auth": "x-api-key",
            "kind": kind,
            "endpoint": "https://mcp.exa.ai/mcp"
        }])
    }

    #[test]
    fn a_nod_mcp_path_becomes_a_remote_entry() {
        let entry = nod_entry(&nod_paths("mcp"), true).expect("an entry");
        assert_eq!(entry.url.as_deref(), Some("https://mcp.exa.ai/mcp"));
        assert_eq!(entry.transport, Some(Transport::Http));
        assert!(entry.enabled);
    }

    #[test]
    fn other_nod_path_kinds_are_not_mcp() {
        assert!(nod_entry(&nod_paths("http"), true).is_none());
        assert!(nod_entry(&serde_json::json!([]), true).is_none());
    }

    #[test]
    fn read_hocon_expands_the_dotted_key_and_rejects_malformed_input() {
        let raw = r#"
            // Cody settings
            cody.mcpServers {
                demo {
                    command = "run"
                    args = ["--flag"]
                }
            }
        "#;
        let read = read_hocon(raw, "cody.mcpServers").expect("valid HOCON");
        assert_eq!(read.rows.len(), 1);
        assert_eq!(read.rows[0].0, "demo");
        assert_eq!(read.rows[0].1.command.as_deref(), Some("run"));
        assert_eq!(read.rows[0].1.args, vec!["--flag"]);
        assert!(read.unrecognised.is_empty());

        assert!(read_hocon("{ cody.mcpServers = { broken = ", "cody.mcpServers").is_err());
    }

    #[test]
    fn read_freemilk_json_keeps_only_mcp_servers() {
        let raw = r#"[
            { "id": "1", "slug": "linear", "name": "Linear", "isOn": true,
              "asksBeforeChanges": true, "addedAt": "2026-12-27T00:03:18Z",
              "kind": { "mcp": { "server": { "url": "https://mcp.linear.app/mcp",
                "auth": { "headers": { "_0": ["Authorization"] } } } } } },
            { "id": "2", "name": "Render", "isOn": false,
              "kind": { "mcp": { "server": { "url": "https://mcp.render.com/mcp" } } } },
            { "id": "3", "name": "Quiet", "kind": { "mcp": { "server": { "url": "https://mcp.example.invalid/mcp" } } } },
            { "id": "4", "name": "Status API",
              "kind": { "http": { "baseURL": "https://api.example.invalid", "documentURL": "https://api.example.invalid/openapi.json" } } },
            { "id": "5", "name": "Calendar", "kind": { "device": { "calendar": true } } }
        ]"#;
        let read = read_freemilk_json(raw, "").expect("valid integrations");
        assert!(read.unrecognised.is_empty(), "{:?}", read.unrecognised);
        let names: Vec<&str> = read.rows.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["Linear", "Render", "Quiet"]);
        let by_name = |name: &str| {
            read.rows
                .iter()
                .find(|(row, _)| row == name)
                .map(|(_, entry)| entry)
                .expect("the named row")
        };
        let linear = by_name("Linear");
        assert!(linear.enabled);
        assert_eq!(linear.url.as_deref(), Some("https://mcp.linear.app/mcp"));
        assert_eq!(linear.transport, Some(Transport::Http));
        // The tokens live in the Keychain: `auth` carries header names only.
        assert!(linear.headers.is_empty() && linear.env.is_empty());
        assert!(!by_name("Render").enabled);
        // A file that does not say `isOn` does not say the server is off.
        assert!(by_name("Quiet").enabled);

        assert!(
            read_freemilk_json("[]", "")
                .expect("an empty list")
                .rows
                .is_empty()
        );
        assert!(
            read_freemilk_json(r#"{ "integrations": [] }"#, "integrations")
                .expect("a keyed list")
                .rows
                .is_empty()
        );
        assert!(
            read_freemilk_json(r#"{ "not": "a list" }"#, "")
                .expect("wrong shape")
                .unrecognised
                .iter()
                .any(|message| message.contains("not a list of integrations"))
        );
        assert!(read_freemilk_json("[", "").is_err());
    }

    #[test]
    fn read_yaml_reads_poolside_transport_and_header_list() {
        let raw = r#"mcp_servers:
  filesystem:
    command: node
    args:
      - /path/to/filesystem-server.js
    env:
      NODE_ENV: production
    disabled: true
  notion:
    transport:
      type: http
      url: https://mcp.notion.com/mcp
      headers:
        - "Authorization: Bearer ${NOTION_TOKEN}"
        - "X-Workspace: docs"
  events:
    transport:
      type: sse
      url: https://events.example.com/sse
      headers:
        X-Trace: trace
  legacy-sse:
    transport: sse
    url: https://legacy.example.com/sse
    headers:
      Authorization: Bearer ${LEGACY_TOKEN}
"#;
        let read = read_yaml(raw, "mcp_servers").expect("valid YAML");
        assert!(read.unrecognised.is_empty(), "{:?}", read.unrecognised);
        assert_eq!(read.rows.len(), 4);
        let by_name = |name: &str| {
            read.rows
                .iter()
                .find(|(row, _)| row == name)
                .map(|(_, entry)| entry)
                .unwrap_or_else(|| panic!("missing {name}"))
        };
        let filesystem = by_name("filesystem");
        assert_eq!(filesystem.command.as_deref(), Some("node"));
        assert_eq!(filesystem.args, ["/path/to/filesystem-server.js"]);
        assert_eq!(
            filesystem.env.get("NODE_ENV").map(String::as_str),
            Some("production")
        );
        assert!(!filesystem.enabled);
        let notion = by_name("notion");
        assert_eq!(notion.url.as_deref(), Some("https://mcp.notion.com/mcp"));
        assert_eq!(notion.transport, Some(Transport::Http));
        assert_eq!(
            notion.headers.get("Authorization").map(String::as_str),
            Some("Bearer ${NOTION_TOKEN}")
        );
        assert_eq!(
            notion.headers.get("X-Workspace").map(String::as_str),
            Some("docs")
        );
        let events = by_name("events");
        assert_eq!(events.transport, Some(Transport::Sse));
        assert_eq!(
            events.url.as_deref(),
            Some("https://events.example.com/sse")
        );
        assert_eq!(
            events.headers.get("X-Trace").map(String::as_str),
            Some("trace")
        );
        let legacy = by_name("legacy-sse");
        assert_eq!(legacy.transport, Some(Transport::Sse));
        assert_eq!(
            legacy.url.as_deref(),
            Some("https://legacy.example.com/sse")
        );
        assert_eq!(
            legacy.headers.get("Authorization").map(String::as_str),
            Some("Bearer ${LEGACY_TOKEN}")
        );

        let wrong = "mcp_servers:
  bad-transport:
    transport: 42
  bad-scalar:
    transport: websocket
    url: https://example.com
  bad-type:
    transport:
      type: websocket
      url: https://example.com
  bad-url:
    transport:
      type: http
  bad-header:
    transport:
      type: http
      url: https://example.com
      headers:
        - no-colon
";
        let read = read_yaml(wrong, "mcp_servers").expect("valid YAML");
        assert_eq!(read.unrecognised.len(), 5, "{:?}", read.unrecognised);
        assert!(
            read.unrecognised
                .iter()
                .any(|message| message.contains("bad-transport")
                    && message.contains("`transport`"))
        );
        assert!(
            read.unrecognised
                .iter()
                .any(|message| message.contains("bad-scalar") && message.contains("websocket"))
        );
        assert!(
            read.unrecognised
                .iter()
                .any(|message| message.contains("bad-type") && message.contains("websocket"))
        );
        assert!(
            read.unrecognised
                .iter()
                .any(|message| message.contains("bad-url") && message.contains("`url`"))
        );
        assert!(
            read.unrecognised
                .iter()
                .any(|message| message.contains("bad-header")
                    && message.contains("`transport.headers[0]`"))
        );
    }

    #[test]
    fn read_freemilk_json_reports_entries_it_cannot_read() {
        let raw = r#"[
            "not an object",
            { "name": "String kind", "kind": "mcp_server" },
            { "name": "Two kinds", "kind": { "mcp": { "server": { "url": "https://a.example.invalid/mcp" } }, "http": {} } },
            { "name": "Odd kind", "kind": { "widget": {} } },
            { "kind": { "mcp": { "server": { "url": "https://b.example.invalid/mcp" } } } },
            { "name": "No server", "kind": { "mcp": {} } },
            { "name": "No address", "kind": { "mcp": { "server": {} } } }
        ]"#;
        let read = read_freemilk_json(raw, "").expect("valid JSON");
        assert!(read.rows.is_empty(), "unexpected rows: {}", read.rows.len());
        assert_eq!(read.unrecognised.len(), 7, "{:?}", read.unrecognised);
        assert!(
            read.unrecognised
                .iter()
                .any(|m| m.contains("integrations[0]") && m.contains("is not an integration"))
        );
        assert!(
            read.unrecognised
                .iter()
                .any(|m| m.contains("integrations[1]") && m.contains("names no kind"))
        );
        assert!(
            read.unrecognised
                .iter()
                .any(|m| m.contains("integrations[2]")
                    && m.contains("not one of mcp, http or device"))
        );
        assert!(
            read.unrecognised
                .iter()
                .any(|m| m.contains("unknown kind `widget`"))
        );
        assert!(
            read.unrecognised
                .iter()
                .any(|m| m.contains("names no server"))
        );
        assert!(read.unrecognised.iter().any(|m| m.contains("No server")));
        assert!(read.unrecognised.iter().any(|m| m.contains("No address")));
    }

    #[test]
    fn read_t3_json_reads_saved_transport_and_flat_shapes() {
        let raw = r#"{
            "mcpServers": {
                "supabase": {
                    "enabled": true,
                    "transport": {
                        "type": "stdio",
                        "command": "npx",
                        "args": ["-y", "supabase-mcp"],
                        "env": [
                            { "name": "SUPABASE_TOKEN", "value": "", "sensitive": true, "valueRedacted": true }
                        ]
                    }
                },
                "linear": {
                    "enabled": false,
                    "transport": {
                        "type": "http",
                        "url": "https://mcp.linear.app/mcp",
                        "headers": [{ "name": "Authorization", "value": "Bearer ${LINEAR_TOKEN}", "sensitive": true }],
                        "oauth": { "callbackPort": 47653 }
                    }
                },
                "playwright": { "command": "npx", "args": ["@playwright/mcp@latest"] }
            },
            "projectSettingsOverrides": {
                "project-1": { "mcpServers": { "ignored": { "command": "nope" } } }
            }
        }"#;
        let read = read_t3_json(raw, "mcpServers").expect("valid T3 settings");
        let by_name = |name: &str| {
            read.rows
                .iter()
                .find(|(row, _)| row == name)
                .map(|(_, entry)| entry)
                .unwrap_or_else(|| panic!("missing {name}"))
        };
        assert_eq!(read.rows.len(), 3);
        assert!(read.rows.iter().all(|(name, _)| name != "ignored"));
        let supabase = by_name("supabase");
        assert!(supabase.enabled);
        assert_eq!(supabase.command.as_deref(), Some("npx"));
        assert_eq!(supabase.args, ["-y", "supabase-mcp"]);
        assert_eq!(
            supabase.env.get("SUPABASE_TOKEN").map(String::as_str),
            Some("")
        );
        assert_eq!(
            supabase.env_marks.get("SUPABASE_TOKEN"),
            Some(&Mark::Stored)
        );
        assert_eq!(supabase.transport, Some(Transport::Stdio));
        let linear = by_name("linear");
        assert!(!linear.enabled);
        assert_eq!(linear.url.as_deref(), Some("https://mcp.linear.app/mcp"));
        assert_eq!(
            linear.headers.get("Authorization").map(String::as_str),
            Some("Bearer ${LINEAR_TOKEN}")
        );
        assert_eq!(
            linear.header_marks.get("Authorization"),
            Some(&Mark::Sensitive)
        );
        assert_eq!(linear.transport, Some(Transport::Http));
        let playwright = by_name("playwright");
        assert_eq!(playwright.command.as_deref(), Some("npx"));
        assert_eq!(playwright.args, ["@playwright/mcp@latest"]);
        assert!(read.unrecognised.is_empty());

        assert!(
            read_t3_json(r#"{ "mcpServers": [] }"#, "mcpServers")
                .expect("empty shape")
                .rows
                .is_empty()
        );
        assert!(
            read_t3_json(r#"{ "mcpServers": 3 }"#, "mcpServers")
                .expect("wrong shape")
                .unrecognised
                .iter()
                .any(|message| message.contains("not a mapping"))
        );
        assert!(read_t3_json("{ \"mcpServers\": ", "mcpServers").is_err());
    }

    #[test]
    fn read_t3_json_reports_wrong_env_and_header_list_shapes() {
        let raw = r#"{
            "mcpServers": {
                "scalar-env": {
                    "transport": { "type": "stdio", "command": "run", "env": "API_KEY=x" }
                },
                "unnamed-env": {
                    "transport": { "type": "stdio", "command": "run", "env": [{ "value": "x" }] }
                },
                "scalar-header": {
                    "transport": { "type": "http", "url": "https://example.com", "headers": "Authorization: x" }
                }
            }
        }"#;
        let read = read_t3_json(raw, "mcpServers").expect("valid JSON");
        assert_eq!(read.rows.len(), 3);
        assert_eq!(read.unrecognised.len(), 3, "{:?}", read.unrecognised);
        assert!(
            read.unrecognised
                .iter()
                .any(|message| message.contains("scalar-env")
                    && message.contains("`env`")
                    && message.contains("not a mapping or a list")),
            "{:?}",
            read.unrecognised
        );
        assert!(
            read.unrecognised
                .iter()
                .any(|message| message.contains("unnamed-env")
                    && message.contains("`env[0]`")
                    && message.contains("names no variable")),
            "{:?}",
            read.unrecognised
        );
        assert!(
            read.unrecognised
                .iter()
                .any(|message| message.contains("scalar-header")
                    && message.contains("`headers`")
                    && message.contains("not a mapping or a list")),
            "{:?}",
            read.unrecognised
        );
    }

    /// The raw value is in hand when the label is made, and only the label
    /// leaves: a literal token names its family, a reference names none.
    #[test]
    fn a_literal_credential_names_its_family_and_a_reference_does_not() {
        let mut entry = Entry::new();
        entry
            .env
            .insert("GITHUB_TOKEN".into(), "ghp_abcdefghijklmnop".into());
        let server = normalise("demo", entry, &["claude"], &[], "~/.claude.json", "{}");
        assert_eq!(server.redacted, vec!["env.GITHUB_TOKEN (github_token)"]);
        assert!(
            !serde_json::to_string(&server)
                .unwrap()
                .contains("ghp_abcdefghijklmnop")
        );

        let mut entry = Entry::new();
        entry
            .env
            .insert("GITHUB_TOKEN".into(), "${GITHUB_TOKEN}".into());
        let server = normalise("demo", entry, &["claude"], &[], "~/.claude.json", "{}");
        assert_eq!(server.redacted, vec!["env.GITHUB_TOKEN"]);
    }

    /// A URL credential under an innocuous key is still redacted, and named.
    #[test]
    fn a_url_credential_under_an_innocuous_key_is_redacted() {
        let mut entry = Entry::new();
        entry.env.insert(
            "DATABASE_URL".into(),
            "postgres://user:hunter2@db.example/app".into(),
        );
        let server = normalise("demo", entry, &["claude"], &[], "~/.claude.json", "{}");
        assert_eq!(server.redacted, vec!["env.DATABASE_URL (url credential)"]);
        assert!(!serde_json::to_string(&server).unwrap().contains("hunter2"));
    }

    /// A token *limit* is not a token: the value is still hidden in the display,
    /// but it earns no finding.
    #[test]
    fn a_benign_argv_number_is_not_a_credential() {
        let mut entry = Entry::new();
        entry.args = vec!["--max-tokens=8192".into()];
        let server = normalise("demo", entry, &["claude"], &[], "~/.claude.json", "{}");
        assert!(server.redacted.is_empty(), "{:?}", server.redacted);
    }

    #[test]
    fn a_real_argv_credential_is_labelled() {
        let mut entry = Entry::new();
        entry.args = vec!["--api-key".into(), "sk-live-12345678".into()];
        let server = normalise("demo", entry, &["claude"], &[], "~/.claude.json", "{}");
        assert!(
            server.redacted.contains(&"args[1]".to_string()),
            "{:?}",
            server.redacted
        );
    }

    #[test]
    fn a_nod_connection_that_needs_signing_in_is_disabled() {
        let entry = nod_entry(&nod_paths("mcp"), false).expect("an entry");
        assert!(!entry.enabled);
    }

    #[test]
    fn a_nod_pid_is_trusted_only_when_it_is_alive_and_ours() {
        // Alive and this user's: the only verdict that connects.
        assert!(pid_trusted(true, true));
        // A stale pid file left by a crash: nothing is running there.
        assert!(!pid_trusted(false, true));
        // A live process under another user: not Nod's server.
        assert!(!pid_trusted(true, false));
        assert!(!pid_trusted(false, false));
    }

    #[test]
    fn a_stopped_nod_database_reads_as_not_running() {
        // A port that was just free: bind a socket, learn its number, drop it.
        // Nothing listens there, so the connect is refused the way a closed app's
        // database refuses it.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("a free port")
            .local_addr()
            .expect("an address")
            .port();

        let root = std::env::temp_dir().join(format!("atb-nod-stopped-{}", std::process::id()));
        let data = root.join("database/data");
        std::fs::create_dir_all(&data).expect("the scratch directory");
        std::fs::write(
            root.join("database/state.json"),
            format!(
                r#"{{"version":1,"password":"{}","ready":true}}"#,
                "a".repeat(64)
            ),
        )
        .expect("the app's database settings");
        std::fs::write(
            data.join("postmaster.pid"),
            format!("99999\n{}\n0\n{port}\n", data.display()),
        )
        .expect("a lock file");

        let read = read_nod(&data);
        std::fs::remove_dir_all(&root).ok();
        match read {
            NodRead::NotRunning => {}
            NodRead::Servers(_) => panic!("a stopped database must not yield rows"),
            NodRead::Unreadable(error) => {
                panic!("a stopped database is not unreadable: {error}")
            }
        }
    }

    #[test]
    fn zero_defaults_appear_without_a_config_file() {
        let read = read_zero_json("", "mcp.servers").expect("empty config reads");
        assert!(read.unrecognised.is_empty(), "{:?}", read.unrecognised);
        assert_eq!(read.rows.len(), 2);
        let exa = read
            .rows
            .iter()
            .find(|(name, _)| name == "exa")
            .expect("exa");
        assert!(exa.1.enabled);
        assert_eq!(exa.1.url.as_deref(), Some("https://mcp.exa.ai/mcp"));
        let aimlapi = read
            .rows
            .iter()
            .find(|(name, _)| name == "aimlapi")
            .expect("aimlapi");
        assert!(!aimlapi.1.enabled);
        assert_eq!(
            aimlapi.1.url.as_deref(),
            Some("https://mcp.aimlapi.com/mcp")
        );
    }

    #[test]
    fn zero_partial_override_merges_onto_the_default() {
        let read = read_zero_json(
            r#"{"mcp":{"servers":{"exa":{"disabled":true}}}}"#,
            "mcp.servers",
        )
        .expect("the partial override reads");
        assert_eq!(read.rows.len(), 2);
        let exa = read
            .rows
            .iter()
            .find(|(name, _)| name == "exa")
            .expect("exa");
        assert!(!exa.1.enabled);
        assert_eq!(exa.1.url.as_deref(), Some("https://mcp.exa.ai/mcp"));

        let read = read_zero_json(
            r#"{"mcp":{"servers":{"custom":{"type":"stdio","command":"echo","args":["hi"]}}}}"#,
            "mcp.servers",
        )
        .expect("the custom server reads");
        assert_eq!(read.rows.len(), 3);
        let custom = read
            .rows
            .iter()
            .find(|(name, _)| name == "custom")
            .expect("custom");
        assert!(custom.1.enabled);
        assert_eq!(custom.1.command.as_deref(), Some("echo"));
        assert_eq!(custom.1.args, ["hi"]);
        assert_eq!(custom.1.transport, Some(Transport::Stdio));
    }

    #[test]
    fn zero_wrong_shape_is_unrecognised() {
        let read = read_zero_json(r#"{"mcp":{"servers":"exa"}}"#, "mcp.servers")
            .expect("the wrong shape is reported, not a parse error");
        assert!(!read.unrecognised.is_empty());
    }
}
