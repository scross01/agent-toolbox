//! Plugins and hooks: the two extension points an agent's own config declares.
//! Read-only. Every row carries provenance and redacted text only.

use crate::jsonc;
use crate::model::{Finding, FindingKind, Hook, Plugin, Probe, ProbeResult, Provenance};
use crate::registry::{self, HookFormat, PluginFormat};
use crate::secrets;
use serde_json::Value;
use std::fs;
use std::path::Path;

pub struct PluginReadout {
    pub plugins: Vec<Plugin>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
    /// Agents with at least one source that could not be read. Their count is
    /// unknown, not zero.
    pub unknown: Vec<String>,
}

impl PluginReadout {
    /// The count of plugins an agent declares or installs itself, or `None`
    /// when a source that could declare them could not be read.
    pub fn own_count(&self, agent: &str) -> Option<usize> {
        if self.unknown.iter().any(|id| id == agent) {
            return None;
        }
        Some(
            self.plugins
                .iter()
                .filter(|plugin| plugin.agent == agent)
                .count(),
        )
    }
}

/// Both extension-point readouts, so a scan can pass them as one value.
pub struct ExtensionReadout {
    pub plugins: PluginReadout,
    pub hooks: HookReadout,
}

pub struct HookReadout {
    pub hooks: Vec<Hook>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
    pub unknown: Vec<String>,
}

impl HookReadout {
    /// The count of hooks an agent declares itself, or `None` when a source
    /// that could declare them could not be read.
    pub fn own_count(&self, agent: &str) -> Option<usize> {
        if self.unknown.iter().any(|id| id == agent) {
            return None;
        }
        Some(self.hooks.iter().filter(|hook| hook.agent == agent).count())
    }
}

#[derive(Clone, Copy)]
enum Syntax {
    Json,
    Toml,
}

/// A document that does not parse. Deliberately carries no message: parser
/// errors quote the offending source line, which may hold a credential.
struct ParseError;

fn parse_document(raw: &str, syntax: Syntax) -> Result<Value, ParseError> {
    match syntax {
        Syntax::Json => jsonc::parse_jsonc(raw).map_err(|_| ParseError),
        Syntax::Toml => raw
            .parse::<toml_edit::DocumentMut>()
            .map(|doc| document_to_json(&doc))
            .map_err(|_| ParseError),
    }
}

fn document_to_json(doc: &toml_edit::DocumentMut) -> Value {
    table_to_json(doc.as_table())
}

fn table_to_json(table: &toml_edit::Table) -> Value {
    let mut map = serde_json::Map::new();
    for (key, item) in table.iter() {
        map.insert(key.to_string(), item_to_json(item));
    }
    Value::Object(map)
}

fn item_to_json(item: &toml_edit::Item) -> Value {
    use serde_json::Value;
    use toml_edit::Item;
    match item {
        Item::None => Value::Null,
        Item::Value(value) => value_to_json(value),
        Item::Table(table) => table_to_json(table),
        Item::ArrayOfTables(array) => Value::Array(array.iter().map(table_to_json).collect()),
    }
}

fn value_to_json(value: &toml_edit::Value) -> Value {
    use serde_json::Value;
    use toml_edit::Value as Toml;
    match value {
        Toml::String(s) => Value::String(s.value().clone()),
        Toml::Integer(i) => Value::from(*i.value()),
        Toml::Float(f) => Value::from(*f.value()),
        Toml::Boolean(b) => Value::Bool(*b.value()),
        Toml::Datetime(d) => Value::String(d.value().to_string()),
        Toml::Array(array) => Value::Array(array.iter().map(value_to_json).collect()),
        Toml::InlineTable(table) => {
            let mut map = serde_json::Map::new();
            for (key, value) in table.iter() {
                map.insert(key.to_string(), value_to_json(value));
            }
            Value::Object(map)
        }
    }
}

/// The document itself when no key is declared, else the first present key.
/// `dotted_get` walks `a.b.c`.
fn at_keys<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    if keys.is_empty() {
        return Some(value);
    }
    keys.iter()
        .find_map(|key| jsonc::dotted_get(value, key).ok().flatten())
}

/// `name@marketplace` -> (name, Some(marketplace)). A scoped package keeps its
/// leading `@`: `@acme/plugin` has no marketplace because the head is empty.
fn split_marketplace(key: &str) -> (String, Option<String>) {
    match key.rsplit_once('@') {
        Some((name, marketplace)) if !name.is_empty() && !marketplace.is_empty() => {
            (name.to_string(), Some(marketplace.to_string()))
        }
        _ => (key.to_string(), None),
    }
}

/// Identity of a plugin for dedupe: the package without its version, or a
/// local path's file name without its extension.
/// A local plugin spec rather than a package name: a path or a `file:` URL.
fn is_path_spec(spec: &str) -> bool {
    spec.starts_with("./")
        || spec.starts_with("../")
        || spec.starts_with('/')
        || spec.starts_with("file:")
}

fn plugin_key(spec: &str) -> String {
    let spec = spec.trim();
    if is_path_spec(spec) {
        let raw = spec.strip_prefix("file://").unwrap_or(spec);
        let path = std::path::Path::new(raw);
        return path
            .file_stem()
            .or_else(|| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| raw.to_string());
    }
    match spec.rsplit_once('@') {
        Some((head, _version)) if !head.is_empty() => head.to_string(),
        _ => spec.to_string(),
    }
}

/// Dedupe rows by the raw identity kept beside them (`plugin_key` of the
/// unredacted name), then drop the keys. Redaction can collapse two names to
/// the same display text, so identity is never the redacted name.
fn dedupe(rows: Vec<(String, Plugin)>) -> Vec<Plugin> {
    let mut out: Vec<Plugin> = Vec::new();
    let mut at: std::collections::BTreeMap<(String, String), usize> = Default::default();
    for (raw_key, row) in rows {
        let key = (row.agent.clone(), raw_key);
        match at.get(&key) {
            Some(&index) => {
                if out[index].enabled.is_none() {
                    out[index].enabled = row.enabled;
                }
            }
            None => {
                at.insert(key, out.len());
                out.push(row);
            }
        }
    }
    out.sort_by(|a, b| a.agent.cmp(&b.agent).then_with(|| a.name.cmp(&b.name)));
    out
}

/// `scheme://user:pass@host` -> `scheme://⟨redacted⟩@host`; the authority only,
/// so an `@` in a path is left alone.
fn redact_url_userinfo(word: &str) -> String {
    let Some((scheme, rest)) = word.split_once("://") else {
        return word.to_string();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    match rest[..authority_end].rfind('@') {
        Some(at) if at > 0 => format!("{scheme}://{}{}", secrets::REDACTED, &rest[at..]),
        _ => word.to_string(),
    }
}

/// Redact a free-form command. Coarse on purpose, and whitespace-preserving:
/// when nothing is redacted the text is returned byte-for-byte so a row is
/// never marked redacted for formatting.
fn redact_command(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut value_follows = false;
    for chunk in command.split_inclusive(char::is_whitespace) {
        let word = chunk.trim_end();
        let space = &chunk[word.len()..];
        if word.is_empty() {
            // A run of spaces is not a word: it must not consume the
            // "value follows" state, or `--token  abc` prints `abc`.
            out.push_str(chunk);
            continue;
        }
        let clean = if value_follows {
            // Keep the state through a scheme word so the token after
            // `Bearer` is redacted too.
            value_follows = matches!(word, "Bearer" | "Basic" | "Token");
            secrets::REDACTED.to_string()
        } else if let Some((flag, _)) = word.split_once('=') {
            if secrets::is_secret_key(flag.trim_start_matches('-')) {
                format!("{flag}={}", secrets::REDACTED)
            } else {
                redact_url_userinfo(&secrets::redact_text(word))
            }
        } else {
            let clean = redact_url_userinfo(&secrets::redact_text(word));
            let name = word.trim_end_matches(':').trim_start_matches('-');
            value_follows = !word.contains('=') && secrets::is_secret_key(name);
            clean
        };
        out.push_str(&clean);
        out.push_str(space);
    }
    out
}

fn provenance(display: &str, path: &Path) -> Provenance {
    Provenance::new(display.to_string(), None).with_path(path.to_string_lossy().into_owned())
}

/// One source resolved and read, with the probe it left behind.
struct FileRead {
    raw: String,
    display: String,
    probe_at: usize,
}

fn note_unknown(unknown: &mut Vec<String>, owners: &[&str]) {
    for owner in owners {
        if !unknown.iter().any(|id| id == owner) {
            unknown.push((*owner).to_string());
        }
    }
}

fn read_source(
    probes: &mut Vec<Probe>,
    findings: &mut Vec<Finding>,
    unknown: &mut Vec<String>,
    label: &str,
    noun: &str,
    path: &Path,
    owners: &[&str],
) -> Option<FileRead> {
    let display = crate::paths::display(path);
    match fs::read_to_string(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            probes.push(Probe {
                path: display,
                label: label.to_string(),
                result: ProbeResult::Absent,
                detail: None,
            });
            None
        }
        Ok(raw) => {
            let probe_at = probes.len();
            probes.push(Probe {
                path: display.clone(),
                label: label.to_string(),
                result: ProbeResult::Found,
                detail: None,
            });
            Some(FileRead {
                raw,
                display,
                probe_at,
            })
        }
        Err(err) => {
            probes.push(Probe {
                path: display.clone(),
                label: label.to_string(),
                result: ProbeResult::Unreadable,
                detail: Some(err.to_string()),
            });
            findings.push(
                Finding::new(
                    FindingKind::ConfigUnreadable,
                    format!("{label} {noun} config cannot be read"),
                    format!("{display}: {err}. Its {noun} are unknown, not zero."),
                    Provenance::new(display, None),
                    None,
                )
                .about(owners.iter().copied()),
            );
            note_unknown(unknown, owners);
            None
        }
    }
}

fn unparseable(
    findings: &mut Vec<Finding>,
    unknown: &mut Vec<String>,
    label: &str,
    noun: &str,
    display: &str,
    owners: &[&str],
) {
    findings.push(
        Finding::new(
            FindingKind::ConfigUnparseable,
            format!("{label} {noun} config does not parse"),
            format!("{display}: the file has a syntax error. Its {noun} are unknown, not zero."),
            Provenance::new(display.to_string(), None),
            None,
        )
        .about(owners.iter().copied()),
    );
    note_unknown(unknown, owners);
}

/// The source a finding is about: enough to name it without a long argument
/// list at every call site.
struct SourceContext<'a> {
    label: &'a str,
    noun: &'a str,
    display: &'a str,
    owners: &'a [&'a str],
}

fn unrecognised(
    probes: &mut [Probe],
    findings: &mut Vec<Finding>,
    unknown: &mut Vec<String>,
    probe_at: usize,
    source: &SourceContext,
    key: Option<&str>,
) {
    let key = key.unwrap_or("the document");
    let detail = format!(
        "{}: {key} is not a shape this build understands. Its {} are unknown, not zero.",
        source.display, source.noun
    );
    probes[probe_at].result = ProbeResult::Found;
    probes[probe_at].detail = Some(detail.clone());
    findings.push(
        Finding::new(
            FindingKind::ConfigUnrecognised,
            format!(
                "{} {} config has an unrecognised shape",
                source.label, source.noun
            ),
            detail,
            Provenance::new(source.display.to_string(), None),
            None,
        )
        .about(source.owners.iter().copied()),
    );
    note_unknown(unknown, source.owners);
}

fn secret_finding(
    findings: &mut Vec<Finding>,
    label: &str,
    noun: &str,
    display: &str,
    owners: &[&str],
    entries: usize,
    fields: &[String],
) {
    let entries_word = if entries == 1 { "entry" } else { "entries" };
    let fields = fields.join(", ");
    findings.push(
        Finding::new(
            FindingKind::SecretInPlaintext,
            format!("{label} {noun} hold plaintext credentials"),
            format!(
                "{display}: {entries} {entries_word} contain a credential in {fields}. \
                 The values are redacted everywhere Agent Toolbox reports them."
            ),
            Provenance::new(display.to_string(), None),
            Some(
                "Move each value into an environment variable the command reads, or rotate it."
                    .into(),
            ),
        )
        .about(owners.iter().copied()),
    );
}

/// A plugin declaration before it is attributed to an owner.
struct PluginSpec {
    raw_key: String,
    name: String,
    marketplace: Option<String>,
    enabled: Option<bool>,
    redacted: Vec<String>,
    source: Provenance,
}

fn plugin_spec(raw_name: &str, enabled: Option<bool>, source: Provenance) -> PluginSpec {
    // A local path is displayed by its file name, like a directory child, so
    // the same plugin declared twice dedupes and reads the same way.
    let (name, marketplace) = if is_path_spec(raw_name) {
        (plugin_key(raw_name), None)
    } else {
        split_marketplace(raw_name)
    };
    let mut redacted = Vec::new();
    let clean_name = redact_command(&name);
    if clean_name != name {
        redacted.push("name".to_string());
    }
    let clean_marketplace = marketplace.map(|marketplace| {
        let clean = redact_command(&marketplace);
        if clean != marketplace {
            redacted.push("marketplace".to_string());
        }
        clean
    });
    PluginSpec {
        raw_key: plugin_key(raw_name),
        name: clean_name,
        marketplace: clean_marketplace,
        enabled,
        redacted,
        source,
    }
}

pub fn read_plugins(tables: &registry::Merged) -> PluginReadout {
    let mut out = PluginReadout {
        plugins: Vec::new(),
        findings: Vec::new(),
        probes: Vec::new(),
        unknown: Vec::new(),
    };
    let mut rows: Vec<(String, Plugin)> = Vec::new();

    for source in tables
        .plugins()
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        let display = crate::paths::display(&path);

        if source.format == PluginFormat::Directory {
            read_plugin_directory(&mut out, &mut rows, source, &path, &display);
            continue;
        }

        let Some(file) = read_source(
            &mut out.probes,
            &mut out.findings,
            &mut out.unknown,
            source.label,
            "plugins",
            &path,
            source.owners,
        ) else {
            continue;
        };

        let syntax = match source.format {
            PluginFormat::JsonArray | PluginFormat::JsonMap => Syntax::Json,
            PluginFormat::TomlTable => Syntax::Toml,
            PluginFormat::Directory => unreachable!(),
        };
        let document = match parse_document(&file.raw, syntax) {
            Ok(document) => document,
            Err(_) => {
                unparseable(
                    &mut out.findings,
                    &mut out.unknown,
                    source.label,
                    "plugins",
                    &file.display,
                    source.owners,
                );
                continue;
            }
        };

        let mut specs: Vec<PluginSpec> = Vec::new();
        let mut bad_keys: Vec<String> = Vec::new();
        let provenance = provenance(&file.display, &path);

        match source.format {
            PluginFormat::JsonArray => {
                let keys: Vec<&str> = if source.keys.is_empty() {
                    vec![""]
                } else {
                    source.keys.to_vec()
                };
                for key in keys {
                    let value = if key.is_empty() {
                        Some(&document)
                    } else {
                        match jsonc::dotted_get(&document, key) {
                            Ok(value) => value,
                            Err(_) => {
                                bad_keys.push(key.to_string());
                                continue;
                            }
                        }
                    };
                    let Some(value) = value else { continue };
                    let Some(entries) = value.as_array() else {
                        bad_keys.push(key.to_string());
                        continue;
                    };
                    for entry in entries {
                        match entry {
                            Value::String(spec) => {
                                if spec.starts_with('-') {
                                    continue;
                                }
                                specs.push(plugin_spec(spec, None, provenance.clone()));
                            }
                            Value::Object(map) => {
                                match map.get("package").and_then(Value::as_str) {
                                    Some(spec) => {
                                        specs.push(plugin_spec(spec, None, provenance.clone()));
                                    }
                                    None => bad_keys.push(key.to_string()),
                                }
                            }
                            _ => bad_keys.push(key.to_string()),
                        }
                    }
                }
            }
            PluginFormat::JsonMap | PluginFormat::TomlTable => {
                let keys: Vec<&str> = if source.keys.is_empty() {
                    vec![""]
                } else {
                    source.keys.to_vec()
                };
                for key in keys {
                    let value = if key.is_empty() {
                        Some(&document)
                    } else {
                        match jsonc::dotted_get(&document, key) {
                            Ok(value) => value,
                            Err(_) => {
                                bad_keys.push(key.to_string());
                                continue;
                            }
                        }
                    };
                    let Some(value) = value else { continue };
                    let Some(entries) = value.as_object() else {
                        bad_keys.push(key.to_string());
                        continue;
                    };
                    // Codex's `plugins._default.enabled` sets the state of
                    // every entry that does not name one; `_default` is not a
                    // plugin of its own.
                    let default_enabled = entries.get("_default").and_then(|entry| match entry {
                        Value::Bool(enabled) => Some(*enabled),
                        Value::Object(map) => map.get("enabled").and_then(Value::as_bool),
                        _ => None,
                    });
                    for (name, entry) in entries {
                        if name == "_default" {
                            continue;
                        }
                        let enabled = match entry {
                            Value::Bool(enabled) => Some(*enabled),
                            Value::Object(map) => map.get("enabled").and_then(Value::as_bool),
                            _ => None,
                        }
                        .or(default_enabled);
                        specs.push(plugin_spec(name, enabled, provenance.clone()));
                    }
                }
            }
            PluginFormat::Directory => unreachable!(),
        }

        if !bad_keys.is_empty() {
            bad_keys.sort_unstable();
            bad_keys.dedup();
            unrecognised(
                &mut out.probes,
                &mut out.findings,
                &mut out.unknown,
                file.probe_at,
                &SourceContext {
                    label: source.label,
                    noun: "plugins",
                    display: &file.display,
                    owners: source.owners,
                },
                Some(&bad_keys.join(", ")),
            );
        }

        let (entries, fields) = redacted_fields(&specs);
        publish_plugins(&mut rows, specs, source.owners);
        if entries > 0 {
            secret_finding(
                &mut out.findings,
                source.label,
                "plugin entries",
                &file.display,
                source.owners,
                entries,
                &fields,
            );
        }
    }

    out.plugins = dedupe(rows);
    out
}

/// How many declarations in this source had a field redacted, and which
/// fields. Counted before owner expansion, so a multi-owner source reports its
/// entries once.
fn redacted_fields(specs: &[PluginSpec]) -> (usize, Vec<String>) {
    let mut entries = 0;
    let mut fields: Vec<String> = Vec::new();
    for spec in specs {
        if spec.redacted.is_empty() {
            continue;
        }
        entries += 1;
        for field in &spec.redacted {
            if !fields.contains(field) {
                fields.push(field.clone());
            }
        }
    }
    (entries, fields)
}

fn publish_plugins(rows: &mut Vec<(String, Plugin)>, specs: Vec<PluginSpec>, owners: &[&str]) {
    for spec in specs {
        for owner in owners {
            rows.push((
                spec.raw_key.clone(),
                Plugin {
                    name: spec.name.clone(),
                    agent: (*owner).to_string(),
                    marketplace: spec.marketplace.clone(),
                    enabled: spec.enabled,
                    source: spec.source.clone(),
                    redacted: spec.redacted.clone(),
                },
            ));
        }
    }
}

fn read_plugin_directory(
    out: &mut PluginReadout,
    rows: &mut Vec<(String, Plugin)>,
    source: &registry::PluginSource,
    path: &Path,
    display: &str,
) {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            out.probes.push(Probe {
                path: display.to_string(),
                label: source.label.to_string(),
                result: ProbeResult::Absent,
                detail: None,
            });
            return;
        }
        Err(err) => {
            out.probes.push(Probe {
                path: display.to_string(),
                label: source.label.to_string(),
                result: ProbeResult::Unreadable,
                detail: Some(err.to_string()),
            });
            out.findings.push(
                Finding::new(
                    FindingKind::ConfigUnreadable,
                    format!("{} plugins config cannot be read", source.label),
                    format!("{display}: {err}. Its plugins are unknown, not zero."),
                    Provenance::new(display.to_string(), None),
                    None,
                )
                .about(source.owners.iter().copied()),
            );
            note_unknown(&mut out.unknown, source.owners);
            return;
        }
    };

    out.probes.push(Probe {
        path: display.to_string(),
        label: source.label.to_string(),
        result: ProbeResult::Found,
        detail: None,
    });

    let mut children: Vec<(std::ffi::OsString, std::path::PathBuf)> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| (entry.file_name(), entry.path()))
        .collect();
    children.sort_by(|a, b| a.0.cmp(&b.0));

    let mut specs = Vec::new();
    for (name, child) in children {
        let name = name.to_string_lossy().into_owned();
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let plugin_name = match child.metadata() {
            Ok(metadata) if metadata.is_dir() => name.clone(),
            Ok(metadata) if metadata.is_file() => {
                let accepted = matches!(
                    child.extension().and_then(|extension| extension.to_str()),
                    Some("js" | "ts" | "mjs" | "cjs")
                );
                if !accepted {
                    continue;
                }
                child
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.clone())
            }
            _ => continue,
        };
        let child_display = crate::paths::display(&child);
        specs.push(plugin_spec(
            &plugin_name,
            None,
            provenance(&child_display, &child),
        ));
    }

    let (entries, fields) = redacted_fields(&specs);
    publish_plugins(rows, specs, source.owners);
    if entries > 0 {
        secret_finding(
            &mut out.findings,
            source.label,
            "plugin entries",
            display,
            source.owners,
            entries,
            &fields,
        );
    }
}

/// One hook declaration before it is attributed to an owner.
struct HookSpec {
    event: String,
    matcher: Option<String>,
    kind: String,
    command: Option<String>,
    timeout: Option<u64>,
    enabled: Option<bool>,
    redacted: Vec<String>,
    source: Provenance,
}

struct Handler {
    kind: String,
    command: Option<String>,
    timeout: Option<u64>,
    enabled: Option<bool>,
}

fn handler(value: &Value) -> Option<Handler> {
    let map = value.as_object()?;
    let kind = map
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("command")
        .to_string();
    let command = map
        .get("command")
        .and_then(Value::as_str)
        .or_else(|| map.get("url").and_then(Value::as_str))
        .map(str::to_string);
    let timeout = map.get("timeout").and_then(Value::as_u64);
    let enabled = map.get("enabled").and_then(Value::as_bool);
    Some(Handler {
        kind,
        command,
        timeout,
        enabled,
    })
}

fn hook_spec(
    event: &str,
    matcher: Option<String>,
    handler: Handler,
    source: Provenance,
) -> HookSpec {
    let mut redacted = Vec::new();
    let command = handler.command.map(|command| {
        let clean = redact_command(&command);
        if clean != command {
            redacted.push("command".to_string());
        }
        clean
    });
    HookSpec {
        event: event.to_string(),
        matcher,
        kind: handler.kind,
        command,
        timeout: handler.timeout,
        enabled: handler.enabled,
        redacted,
        source,
    }
}

fn walk_nested(
    root: &Value,
    provenance: &Provenance,
    specs: &mut Vec<HookSpec>,
    bad_events: &mut Vec<String>,
) {
    let Some(events) = root.as_object() else {
        bad_events.push("the document".to_string());
        return;
    };
    for (event, groups) in events {
        let Some(groups) = groups.as_array() else {
            bad_events.push(event.clone());
            continue;
        };
        for group in groups {
            match group {
                Value::Object(map) => {
                    if let Some(handlers) = map.get("hooks").and_then(Value::as_array) {
                        let matcher = map
                            .get("matcher")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        for value in handlers {
                            match handler(value) {
                                Some(found) => specs.push(hook_spec(
                                    event,
                                    matcher.clone(),
                                    found,
                                    provenance.clone(),
                                )),
                                None => bad_events.push(event.clone()),
                            }
                        }
                    } else if map.contains_key("command") || map.contains_key("url") {
                        let matcher = map
                            .get("matcher")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        match handler(group) {
                            Some(found) => {
                                specs.push(hook_spec(event, matcher, found, provenance.clone()))
                            }
                            None => bad_events.push(event.clone()),
                        }
                    } else {
                        bad_events.push(event.clone());
                    }
                }
                Value::String(command) => specs.push(hook_spec(
                    event,
                    None,
                    Handler {
                        kind: "command".to_string(),
                        command: Some(command.clone()),
                        timeout: None,
                        enabled: None,
                    },
                    provenance.clone(),
                )),
                _ => bad_events.push(event.clone()),
            }
        }
    }
}

fn walk_flat(
    root: &Value,
    provenance: &Provenance,
    specs: &mut Vec<HookSpec>,
    bad_events: &mut Vec<String>,
) {
    let Some(events) = root.as_object() else {
        bad_events.push("the document".to_string());
        return;
    };
    for (event, entries) in events {
        let Some(entries) = entries.as_array() else {
            bad_events.push(event.clone());
            continue;
        };
        for entry in entries {
            match entry {
                Value::String(command) => specs.push(hook_spec(
                    event,
                    None,
                    Handler {
                        kind: "command".to_string(),
                        command: Some(command.clone()),
                        timeout: None,
                        enabled: None,
                    },
                    provenance.clone(),
                )),
                Value::Object(_) => match handler(entry) {
                    Some(found) => specs.push(hook_spec(event, None, found, provenance.clone())),
                    None => bad_events.push(event.clone()),
                },
                _ => bad_events.push(event.clone()),
            }
        }
    }
}

pub fn read_hooks(tables: &registry::Merged) -> HookReadout {
    let mut out = HookReadout {
        hooks: Vec::new(),
        findings: Vec::new(),
        probes: Vec::new(),
        unknown: Vec::new(),
    };

    for source in tables
        .hooks()
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        let Some(file) = read_source(
            &mut out.probes,
            &mut out.findings,
            &mut out.unknown,
            source.label,
            "hooks",
            &path,
            source.owners,
        ) else {
            continue;
        };

        let syntax = match source.format {
            HookFormat::JsonNested | HookFormat::JsonFlat => Syntax::Json,
            HookFormat::TomlNested => Syntax::Toml,
        };
        let document = match parse_document(&file.raw, syntax) {
            Ok(document) => document,
            Err(_) => {
                unparseable(
                    &mut out.findings,
                    &mut out.unknown,
                    source.label,
                    "hooks",
                    &file.display,
                    source.owners,
                );
                continue;
            }
        };

        let Some(root) = at_keys(&document, source.keys) else {
            continue;
        };
        if !root.is_object() {
            unrecognised(
                &mut out.probes,
                &mut out.findings,
                &mut out.unknown,
                file.probe_at,
                &SourceContext {
                    label: source.label,
                    noun: "hooks",
                    display: &file.display,
                    owners: source.owners,
                },
                source.keys.first().copied(),
            );
            continue;
        }

        let provenance = provenance(&file.display, &path);
        let mut specs = Vec::new();
        let mut bad_events = Vec::new();
        match source.format {
            HookFormat::JsonNested | HookFormat::TomlNested => {
                walk_nested(root, &provenance, &mut specs, &mut bad_events)
            }
            HookFormat::JsonFlat => walk_flat(root, &provenance, &mut specs, &mut bad_events),
        }

        if !bad_events.is_empty() {
            bad_events.sort_unstable();
            bad_events.dedup();
            unrecognised(
                &mut out.probes,
                &mut out.findings,
                &mut out.unknown,
                file.probe_at,
                &SourceContext {
                    label: source.label,
                    noun: "hooks",
                    display: &file.display,
                    owners: source.owners,
                },
                Some(&bad_events.join(", ")),
            );
        }

        let mut redacted_entries = 0;
        let mut fields: Vec<String> = Vec::new();
        for spec in specs {
            if !spec.redacted.is_empty() {
                redacted_entries += 1;
                for field in &spec.redacted {
                    if !fields.contains(field) {
                        fields.push(field.clone());
                    }
                }
            }
            for owner in source.owners {
                out.hooks.push(Hook {
                    agent: (*owner).to_string(),
                    event: spec.event.clone(),
                    matcher: spec.matcher.clone(),
                    kind: spec.kind.clone(),
                    command: spec.command.clone(),
                    timeout: spec.timeout,
                    enabled: spec.enabled,
                    source: spec.source.clone(),
                    redacted: spec.redacted.clone(),
                });
            }
        }

        if redacted_entries > 0 {
            secret_finding(
                &mut out.findings,
                source.label,
                "hook commands",
                &file.display,
                source.owners,
                redacted_entries,
                &fields,
            );
        }
    }

    out.hooks.sort_by(|a, b| {
        a.agent
            .cmp(&b.agent)
            .then_with(|| a.event.cmp(&b.event))
            .then_with(|| a.source.file.cmp(&b.source.file))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tables_in;
    use std::path::{Path, PathBuf};

    fn scratch(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("atb-extensions-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("scratch directory");
        root
    }

    fn write(home: &Path, relative: &str, body: &str) {
        let path = home.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("fixture directory");
        }
        std::fs::write(path, body).expect("fixture file");
    }

    fn plugins_in(home: &Path) -> PluginReadout {
        crate::paths::with_home(home, || read_plugins(&tables_in(&crate::config::dir())))
    }

    fn hooks_in(home: &Path) -> HookReadout {
        crate::paths::with_home(home, || read_hooks(&tables_in(&crate::config::dir())))
    }

    #[test]
    fn plugin_array_reads_both_keys_and_normalises_names() {
        let home = scratch("array");
        write(
            &home,
            ".config/opencode/opencode.json",
            r#"{"plugin":["opencode-vibeguard@1.2.0","@acme/plugin"],"plugins":["file://./plugins/local.js"]}"#,
        );
        let read = plugins_in(&home);
        let names: Vec<&str> = read.plugins.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["@acme/plugin", "local", "opencode-vibeguard"]);
        assert!(read
            .plugins
            .iter()
            .all(|row| row.agent == "opencode" && row.enabled.is_none()));
        assert_eq!(read.own_count("opencode"), Some(3));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn plugin_map_reads_enabled_flags_and_marketplace() {
        let home = scratch("map");
        write(
            &home,
            ".claude/settings.json",
            r#"{"enabledPlugins":{"alpha@market":true,"beta@market":false,"gamma@market":{"enabled":true},"delta@market":"yes"}}"#,
        );
        let read = plugins_in(&home);
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert_eq!(by("alpha").enabled, Some(true));
        assert_eq!(by("alpha").marketplace.as_deref(), Some("market"));
        assert_eq!(by("beta").enabled, Some(false));
        assert_eq!(by("gamma").enabled, Some(true));
        assert_eq!(by("delta").enabled, None);
        assert_eq!(read.own_count("claude"), Some(4));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn plugin_toml_table_reads_codex_entries() {
        let home = scratch("toml");
        write(
            &home,
            ".codex/config.toml",
            "[plugins.\"pdf@openai-bundled\"]\nenabled = true\n\n[plugins.\"spreadsheet@openai-bundled\"]\n",
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2);
        let pdf = read
            .plugins
            .iter()
            .find(|row| row.name == "pdf")
            .expect("the pdf plugin");
        assert_eq!(pdf.marketplace.as_deref(), Some("openai-bundled"));
        assert_eq!(pdf.enabled, Some(true));
        assert_eq!(read.own_count("codex"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn codex_default_decides_the_state_of_an_entry_without_one() {
        let home = scratch("toml-default");
        write(
            &home,
            ".codex/config.toml",
            "[plugins._default]\nenabled = false\n\n[plugins.\"quiet@openai-bundled\"]\n\n[plugins.\"loud@openai-bundled\"]\nenabled = true\n",
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        assert!(
            !read.plugins.iter().any(|row| row.name == "_default"),
            "the default is not a plugin: {:?}",
            read.plugins
        );
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert_eq!(by("quiet").enabled, Some(false));
        assert_eq!(by("loud").enabled, Some(true));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn plugin_directory_lists_children_and_dedupes_config_entry() {
        let home = scratch("directory");
        write(
            &home,
            ".config/opencode/opencode.json",
            r#"{"plugin":["./plugins/cmux-session.js"]}"#,
        );
        write(
            &home,
            ".config/opencode/plugins/cmux-session.ts",
            "export {}\n",
        );
        write(&home, ".config/opencode/plugins/other.mjs", "export {}\n");
        write(&home, ".config/opencode/plugins/notes.md", "ignored\n");
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        assert!(read.plugins.iter().any(|row| row.name == "cmux-session"));
        assert!(read.plugins.iter().any(|row| row.name == "other"));
        assert!(!read.plugins.iter().any(|row| row.name == "notes"));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn nested_hooks_read_matcher_handlers_and_timeout() {
        let home = scratch("nested");
        write(
            &home,
            ".claude/settings.json",
            r#"{"hooks":{"SessionStart":[{"matcher":"Bash","hooks":[{"type":"command","command":"echo start","timeout":30}]}],"Stop":[{"type":"command","command":"echo stop"}]}}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 2, "{:?}", read.hooks);
        let start = read
            .hooks
            .iter()
            .find(|hook| hook.event == "SessionStart")
            .expect("the start hook");
        assert_eq!(start.matcher.as_deref(), Some("Bash"));
        assert_eq!(start.kind, "command");
        assert_eq!(start.command.as_deref(), Some("echo start"));
        assert_eq!(start.timeout, Some(30));
        assert_eq!(read.own_count("claude"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn flat_hooks_read_cursor_shape() {
        let home = scratch("flat");
        write(
            &home,
            ".cursor/hooks.json",
            r#"{"hooks":{"beforeShellExecution":[{"command":"echo one","type":"command"},{"url":"https://example.invalid/hook"},"echo two"]}}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 3);
        assert!(read
            .hooks
            .iter()
            .all(|hook| hook.event == "beforeShellExecution" && hook.matcher.is_none()));
        assert_eq!(
            read.hooks
                .iter()
                .find(|hook| hook.command.as_deref() == Some("https://example.invalid/hook"))
                .map(|hook| hook.kind.as_str()),
            Some("command")
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn toml_hooks_read_the_same_schema() {
        let home = scratch("toml-hooks");
        write(
            &home,
            ".codex/config.toml",
            "model = \"gpt-5\"\nwhen = 2026-12-11T09:00:00Z\n\n[[hooks.SessionStart]]\nmatcher = \"Bash\"\n\n[[hooks.SessionStart.hooks]]\ntype = \"command\"\ncommand = \"echo start\"\ntimeout = 10\n",
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        let hook = &read.hooks[0];
        assert_eq!(hook.event, "SessionStart");
        assert_eq!(hook.matcher.as_deref(), Some("Bash"));
        assert_eq!(hook.command.as_deref(), Some("echo start"));
        assert_eq!(hook.timeout, Some(10));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn an_empty_hooks_file_is_zero_not_unknown() {
        let home = scratch("empty");
        write(&home, ".codex/config.toml", "");
        let read = hooks_in(&home);
        assert!(read.hooks.is_empty());
        assert_eq!(read.own_count("codex"), Some(0));
        assert!(
            !read
                .findings
                .iter()
                .any(|finding| finding.agents.contains(&"codex".to_string())),
            "{:?}",
            read.findings
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_malformed_source_is_unknown_and_a_blocker() {
        let home = scratch("malformed");
        write(
            &home,
            ".claude/settings.json",
            "{\"hooks\": {\"SessionStart\": [{\"command\": \"echo sk-test-only\"",
        );
        let read = hooks_in(&home);
        assert_eq!(read.own_count("claude"), None);
        assert!(read
            .findings
            .iter()
            .any(|finding| finding.kind == FindingKind::ConfigUnparseable));
        let serialized =
            serde_json::to_string(&(&read.findings, &read.probes)).expect("the readout serialises");
        assert!(!serialized.contains("sk-test-only"), "{serialized}");
        std::fs::remove_dir_all(&home).ok();
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_source_is_unknown() {
        use std::os::unix::fs::PermissionsExt;

        let home = scratch("unreadable");
        let path = home.join(".claude/settings.json");
        write(&home, ".claude/settings.json", "{\"hooks\":{}}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))
            .expect("remove read permission");
        // Root can read the file anyway; the environment, not the reader, is
        // the reason, so do not fail on it.
        if std::fs::read_to_string(&path).is_ok() {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).ok();
            std::fs::remove_dir_all(&home).ok();
            return;
        }

        let read = hooks_in(&home);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).ok();
        assert_eq!(read.own_count("claude"), None);
        assert!(read
            .findings
            .iter()
            .any(|finding| finding.kind == FindingKind::ConfigUnreadable));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_wrong_shape_names_the_key_and_stays_unknown() {
        let home = scratch("shape");
        write(&home, ".claude/settings.json", r#"{"hooks":"x"}"#);
        let read = hooks_in(&home);
        assert_eq!(read.own_count("claude"), None);
        let finding = read
            .findings
            .iter()
            .find(|finding| finding.kind == FindingKind::ConfigUnrecognised)
            .expect("the shape finding");
        assert!(finding.detail.contains("hooks"), "{}", finding.detail);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_hook_command_with_a_token_is_redacted_and_reported() {
        let home = scratch("secrets");
        write(
            &home,
            ".claude/settings.json",
            r#"{"hooks":{"SessionStart":[{"command":"run --token not-a-real-value --header \"Authorization: Bearer sk-test-only\" https://user:not-a-real-password@example.invalid/x"}]}}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1);
        let serialized = serde_json::to_string(&read.hooks[0]).expect("the hook serialises");
        for leaked in ["not-a-real-value", "sk-test-only", "not-a-real-password"] {
            assert!(
                !serialized.contains(leaked),
                "{leaked} leaked: {serialized}"
            );
        }
        assert!(serialized.contains(secrets::REDACTED), "{serialized}");
        assert_eq!(read.hooks[0].redacted, ["command"]);
        assert_eq!(
            read.findings
                .iter()
                .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
                .count(),
            1
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_disabled_plugin_is_counted_and_not_a_finding() {
        let home = scratch("disabled");
        write(
            &home,
            ".claude/settings.json",
            r#"{"enabledPlugins":{"quiet@market":false}}"#,
        );
        let read = plugins_in(&home);
        assert_eq!(read.own_count("claude"), Some(1));
        assert_eq!(read.plugins[0].enabled, Some(false));
        assert!(read.findings.is_empty(), "{:?}", read.findings);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn an_absent_source_is_zero_with_no_finding() {
        let home = scratch("absent");
        let read = plugins_in(&home);
        assert_eq!(read.own_count("claude"), Some(0));
        assert!(read.findings.is_empty(), "{:?}", read.findings);
        assert!(read
            .probes
            .iter()
            .any(|probe| probe.result == ProbeResult::Absent));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn plugin_key_keeps_scopes_and_strips_versions() {
        assert_eq!(plugin_key("opencode-vibeguard@1.2.0"), "opencode-vibeguard");
        assert_eq!(plugin_key("@acme/plugin@1.2.0"), "@acme/plugin");
        assert_eq!(plugin_key("@acme/plugin"), "@acme/plugin");
        assert_eq!(plugin_key("./plugins/cmux-session.js"), "cmux-session");
        assert_eq!(plugin_key("/abs/path/foo.ts"), "foo");
        assert_eq!(plugin_key("cmux-session"), "cmux-session");
    }

    #[test]
    fn redaction_keeps_the_value_state_across_spaces() {
        let redacted = redact_command("run --token  not-a-real-value");
        assert!(!redacted.contains("not-a-real-value"), "{redacted}");
        assert!(redacted.contains(secrets::REDACTED), "{redacted}");
    }

    #[test]
    fn a_multi_owner_source_reports_one_row_per_owner() {
        let home = scratch("owners");
        let config = crate::paths::with_home(&home, crate::config::dir);
        std::fs::create_dir_all(&config).expect("config directory");
        std::fs::write(
            config.join("registry.toml"),
            r#"
[[plugins]]
path = "~/.demo/plugins.json"
format = "json_array"
keys = ["plugins"]
owners = ["claude", "codex"]
"#,
        )
        .expect("overlay");
        write(
            &home,
            ".demo/plugins.json",
            r#"{"plugins":["shared-plugin"]}"#,
        );

        let read =
            crate::paths::with_home(&home, || read_plugins(&tables_in(&crate::config::dir())));
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        assert_eq!(read.own_count("claude"), Some(1));
        assert_eq!(read.own_count("codex"), Some(1));
        std::fs::remove_dir_all(&home).ok();
    }
}
