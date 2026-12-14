//! Plugins and hooks: the two extension points an agent's own config declares.
//! Read-only. Every row carries provenance and redacted text only.

use crate::jsonc;
use crate::model::{
    Finding, FindingCategory, FindingKind, FindingTarget, Hook, Plugin, Probe, ProbeResult,
    Provenance,
};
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
    Yaml,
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
        Syntax::Yaml => serde_yaml_ng::from_str(raw).map_err(|_| ParseError),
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
                secrets::redact_url(&secrets::redact_text(word))
            }
        } else {
            let clean = secrets::redact_url(&secrets::redact_text(word));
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

/// Who a source belongs to, and which finding category its failures carry:
/// the two facts every reader passes together.
#[derive(Clone, Copy)]
struct Claim<'a> {
    owners: &'a [&'a str],
    category: FindingCategory,
}

/// The three sinks one source read writes to.
struct Sinks<'a> {
    probes: &'a mut Vec<Probe>,
    findings: &'a mut Vec<Finding>,
    unknown: &'a mut Vec<String>,
}

fn read_source(
    sinks: &mut Sinks<'_>,
    label: &str,
    noun: &str,
    path: &Path,
    claim: Claim,
    files: &crate::cache::FileCache,
) -> Option<FileRead> {
    let display = crate::paths::display(path);
    match files.read_to_string(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            sinks.probes.push(Probe {
                path: display,
                label: label.to_string(),
                result: ProbeResult::Absent,
                detail: None,
            });
            None
        }
        Ok(raw) => {
            let probe_at = sinks.probes.len();
            sinks.probes.push(Probe {
                path: display.clone(),
                label: label.to_string(),
                result: ProbeResult::Found,
                detail: None,
            });
            Some(FileRead {
                raw: raw.to_string(),
                display,
                probe_at,
            })
        }
        Err(err) => {
            sinks.probes.push(Probe {
                path: display.clone(),
                label: label.to_string(),
                result: ProbeResult::Unreadable,
                detail: Some(err.to_string()),
            });
            sinks.findings.push(
                Finding::new(
                    claim.category,
                    FindingKind::ConfigUnreadable,
                    format!("{label} {noun} config cannot be read"),
                    format!("{display}: {err}. Its {noun} are unknown, not zero."),
                    Provenance::new(display.clone(), None),
                    None,
                )
                .about(claim.owners.iter().copied())
                .targeting(FindingTarget::File { path: display }),
            );
            note_unknown(sinks.unknown, claim.owners);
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
    claim: Claim,
) {
    findings.push(
        Finding::new(
            claim.category,
            FindingKind::ConfigUnparseable,
            format!("{label} {noun} config does not parse"),
            format!("{display}: the file has a syntax error. Its {noun} are unknown, not zero."),
            Provenance::new(display.to_string(), None),
            None,
        )
        .about(claim.owners.iter().copied())
        .targeting(FindingTarget::File {
            path: display.to_string(),
        }),
    );
    note_unknown(unknown, claim.owners);
}

/// The source a finding is about: enough to name it without a long argument
/// list at every call site.
struct SourceContext<'a> {
    label: &'a str,
    noun: &'a str,
    display: &'a str,
    claim: Claim<'a>,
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
            source.claim.category,
            FindingKind::ConfigUnrecognised,
            format!(
                "{} {} config has an unrecognised shape",
                source.label, source.noun
            ),
            detail,
            Provenance::new(source.display.to_string(), None),
            None,
        )
        .about(source.claim.owners.iter().copied())
        .targeting(FindingTarget::File {
            path: source.display.to_string(),
        }),
    );
    note_unknown(unknown, source.claim.owners);
}

fn secret_finding(
    findings: &mut Vec<Finding>,
    label: &str,
    noun: &str,
    display: &str,
    claim: Claim,
    entries: usize,
    fields: &[String],
) {
    let entries_word = if entries == 1 { "entry" } else { "entries" };
    let fields = fields.join(", ");
    findings.push(
        Finding::new(
            claim.category,
            FindingKind::SecretInPlaintext,
            format!("{label} {noun} hold plaintext credentials"),
            format!("{display}: {entries} {entries_word} contain a credential in {fields}."),
            Provenance::new(display.to_string(), None),
            Some(secrets::secret_remediation(
                match claim.owners {
                    [one] => Some(*one),
                    _ => None,
                },
                display,
            )),
        )
        .about(claim.owners.iter().copied())
        .targeting(FindingTarget::File {
            path: display.to_string(),
        }),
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

/// The value under a dotted key, or the document itself for an empty key.
fn plugin_value<'a>(document: &'a Value, key: &str) -> Result<Option<&'a Value>, ()> {
    if key.is_empty() {
        return Ok(Some(document));
    }
    jsonc::dotted_get(document, key).map_err(|_| ())
}

/// A plugin name in an array entry: a bare string, or a table with `name` or
/// `package` (Vibe and some JSON arrays use a table).
fn array_plugin_name(entry: &Value) -> Option<&str> {
    match entry {
        Value::String(spec) => Some(spec.as_str()),
        Value::Object(map) => map
            .get("name")
            .and_then(Value::as_str)
            .or_else(|| map.get("package").and_then(Value::as_str)),
        _ => None,
    }
}

fn push_plugin_arrays(
    document: &Value,
    keys: &[&str],
    enabled: Option<bool>,
    skip: &std::collections::HashSet<String>,
    provenance: &Provenance,
    specs: &mut Vec<PluginSpec>,
    bad_keys: &mut Vec<String>,
) {
    let keys: Vec<&str> = if keys.is_empty() {
        vec![""]
    } else {
        keys.to_vec()
    };
    for key in keys {
        let value = match plugin_value(document, key) {
            Ok(value) => value,
            Err(()) => {
                bad_keys.push(key.to_string());
                continue;
            }
        };
        let Some(value) = value else { continue };
        let Some(entries) = value.as_array() else {
            bad_keys.push(key.to_string());
            continue;
        };
        for entry in entries {
            let Some(name) = array_plugin_name(entry) else {
                bad_keys.push(key.to_string());
                continue;
            };
            if name.starts_with('-') || skip.contains(name) {
                continue;
            }
            specs.push(plugin_spec(name, enabled, provenance.clone()));
        }
    }
}

fn push_plugin_maps(
    document: &Value,
    keys: &[&str],
    provenance: &Provenance,
    specs: &mut Vec<PluginSpec>,
    bad_keys: &mut Vec<String>,
) {
    let keys: Vec<&str> = if keys.is_empty() {
        vec![""]
    } else {
        keys.to_vec()
    };
    for key in keys {
        let value = match plugin_value(document, key) {
            Ok(value) => value,
            Err(()) => {
                bad_keys.push(key.to_string());
                continue;
            }
        };
        let Some(value) = value else { continue };
        let Some(entries) = value.as_object() else {
            bad_keys.push(key.to_string());
            continue;
        };
        // Codex's `plugins._default.enabled` sets the state of every entry
        // that does not name one; `_default` is not a plugin of its own.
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

pub fn read_plugins(tables: &registry::Merged) -> PluginReadout {
    read_plugins_with(tables, &crate::cache::FileCache::default())
}

/// The same read, sharing one file cache with the other readers of a scan.
pub fn read_plugins_with(
    tables: &registry::Merged,
    files: &crate::cache::FileCache,
) -> PluginReadout {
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
            &mut Sinks {
                probes: &mut out.probes,
                findings: &mut out.findings,
                unknown: &mut out.unknown,
            },
            source.label,
            "plugins",
            &path,
            Claim {
                owners: source.owners,
                category: FindingCategory::Plugin,
            },
            files,
        ) else {
            continue;
        };

        let syntax = match source.format {
            PluginFormat::JsonArray | PluginFormat::JsonMap => Syntax::Json,
            PluginFormat::TomlTable | PluginFormat::TomlArray | PluginFormat::TomlAllowList => {
                Syntax::Toml
            }
            PluginFormat::YamlMap | PluginFormat::YamlAllowList => Syntax::Yaml,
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
                    Claim {
                        owners: source.owners,
                        category: FindingCategory::Plugin,
                    },
                );
                continue;
            }
        };

        let mut specs: Vec<PluginSpec> = Vec::new();
        let mut bad_keys: Vec<String> = Vec::new();
        let provenance = provenance(&file.display, &path);

        match source.format {
            PluginFormat::JsonArray | PluginFormat::TomlArray => push_plugin_arrays(
                &document,
                source.keys,
                None,
                &Default::default(),
                &provenance,
                &mut specs,
                &mut bad_keys,
            ),
            PluginFormat::YamlAllowList | PluginFormat::TomlAllowList => {
                // The deny-list wins, and is read first so a disabled name
                // keeps its false state even if it is also in the allow-list.
                let mut disabled = std::collections::HashSet::new();
                for key in source.disabled_keys {
                    let value = match plugin_value(&document, key) {
                        Ok(value) => value,
                        Err(()) => {
                            bad_keys.push((*key).to_string());
                            continue;
                        }
                    };
                    let Some(value) = value else { continue };
                    let Some(entries) = value.as_array() else {
                        bad_keys.push((*key).to_string());
                        continue;
                    };
                    push_plugin_arrays(
                        &document,
                        &[*key],
                        Some(false),
                        &Default::default(),
                        &provenance,
                        &mut specs,
                        &mut bad_keys,
                    );
                    for entry in entries {
                        if let Some(name) = array_plugin_name(entry) {
                            disabled.insert(name.to_string());
                        }
                    }
                }
                push_plugin_arrays(
                    &document,
                    source.keys,
                    Some(true),
                    &disabled,
                    &provenance,
                    &mut specs,
                    &mut bad_keys,
                );
            }
            PluginFormat::JsonMap | PluginFormat::TomlTable | PluginFormat::YamlMap => {
                push_plugin_maps(
                    &document,
                    source.keys,
                    &provenance,
                    &mut specs,
                    &mut bad_keys,
                );
            }
            PluginFormat::Directory => unreachable!(),
        }

        if let Some(default_enabled) = source.default_enabled {
            for spec in &mut specs {
                if spec.enabled.is_none() {
                    spec.enabled = Some(default_enabled);
                }
            }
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
                    claim: Claim {
                        owners: source.owners,
                        category: FindingCategory::Plugin,
                    },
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
                Claim {
                    owners: source.owners,
                    category: FindingCategory::Plugin,
                },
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
                    FindingCategory::Plugin,
                    FindingKind::ConfigUnreadable,
                    format!("{} plugins config cannot be read", source.label),
                    format!("{display}: {err}. Its plugins are unknown, not zero."),
                    Provenance::new(display.to_string(), None),
                    None,
                )
                .about(source.owners.iter().copied())
                .targeting(FindingTarget::File {
                    path: display.to_string(),
                }),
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
        if name.starts_with('.') || name == "node_modules" || source.ignore.contains(&name.as_str())
        {
            continue;
        }
        let metadata = match child.metadata() {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        let plugin_name = if let Some(manifest) = source.manifest {
            // A manifest keeps reserved sub-categories, caches and stray
            // directories out of the plugin inventory.
            if !metadata.is_dir() || !child.join(manifest).is_file() {
                continue;
            }
            name.clone()
        } else {
            match metadata {
                metadata if metadata.is_dir() => name.clone(),
                metadata if metadata.is_file() => {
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
            }
        };
        let child_display = crate::paths::display(&child);
        specs.push(plugin_spec(
            &plugin_name,
            source.default_enabled,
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
            Claim {
                owners: source.owners,
                category: FindingCategory::Plugin,
            },
            entries,
            &fields,
        );
    }
}

/// One hook declaration before it is attributed to an owner. Only presence
/// and the declared state are kept: the command, matcher and timeout are not
/// extracted, so a row says a hook is configured, not what it runs.
struct HookSpec {
    event: String,
    enabled: Option<bool>,
    source: Provenance,
}

/// A handler object names its command under one of the documented spellings;
/// the outer matcher group names none and carries a `hooks` array instead.
fn has_command(map: &serde_json::Map<String, Value>) -> bool {
    ["command", "bash", "exec", "url"]
        .iter()
        .any(|key| map.contains_key(*key))
}

fn enabled_of(map: &serde_json::Map<String, Value>) -> Option<bool> {
    map.get("enabled").and_then(Value::as_bool)
}

fn hook_spec(event: &str, enabled: Option<bool>, source: Provenance) -> HookSpec {
    HookSpec {
        event: event.to_string(),
        enabled,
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
                        for value in handlers {
                            match value {
                                Value::Object(handler) => specs.push(hook_spec(
                                    event,
                                    enabled_of(handler),
                                    provenance.clone(),
                                )),
                                Value::String(_) => {
                                    specs.push(hook_spec(event, None, provenance.clone()))
                                }
                                _ => bad_events.push(event.clone()),
                            }
                        }
                    } else if has_command(map) {
                        specs.push(hook_spec(event, enabled_of(map), provenance.clone()));
                    } else {
                        bad_events.push(event.clone());
                    }
                }
                Value::String(_) => specs.push(hook_spec(event, None, provenance.clone())),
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
                Value::String(_) => specs.push(hook_spec(event, None, provenance.clone())),
                Value::Object(map) => {
                    specs.push(hook_spec(event, enabled_of(map), provenance.clone()))
                }
                _ => bad_events.push(event.clone()),
            }
        }
    }
}

/// A top-level map of named hook sets, each with the usual event map.
fn walk_hook_set(
    root: &Value,
    provenance: &Provenance,
    specs: &mut Vec<HookSpec>,
    bad_events: &mut Vec<String>,
) {
    let Some(sets) = root.as_object() else {
        bad_events.push("the document".to_string());
        return;
    };
    for (set, events) in sets {
        let Some(events) = events.as_object() else {
            bad_events.push(set.clone());
            continue;
        };
        let mut inner = Vec::new();
        walk_nested(
            &Value::Object(events.clone()),
            provenance,
            specs,
            &mut inner,
        );
        for event in inner {
            bad_events.push(format!("{set}.{event}"));
        }
    }
}

/// An array of hook tables. The event is a field, not the table key.
fn walk_array(
    root: &Value,
    provenance: &Provenance,
    specs: &mut Vec<HookSpec>,
    bad_events: &mut Vec<String>,
) {
    let Some(entries) = root.as_array() else {
        bad_events.push("the document".to_string());
        return;
    };
    for entry in entries {
        let Some(map) = entry.as_object() else {
            bad_events.push("an entry".to_string());
            continue;
        };
        let event = map.get("event").and_then(Value::as_str).or_else(|| {
            map.get("type")
                .and_then(Value::as_str)
                .filter(|kind| !matches!(*kind, "command" | "http"))
        });
        let Some(event) = event else {
            bad_events.push("an entry".to_string());
            continue;
        };
        specs.push(hook_spec(event, enabled_of(map), provenance.clone()));
    }
}

/// A parsed hook document: the rows, plus the events that did not fit the
/// schema. `None` means the declared key is absent, which is zero rows and not
/// a finding.
type HookCollection = Option<(Vec<HookSpec>, Vec<String>)>;

/// Parse one hook document.
fn collect_hooks(
    raw: &str,
    syntax: Syntax,
    format: HookFormat,
    keys: &[&str],
    provenance: &Provenance,
) -> Result<HookCollection, ParseError> {
    let document = parse_document(raw, syntax)?;
    let Some(root) = at_keys(&document, keys) else {
        return Ok(None);
    };
    let mut specs = Vec::new();
    let mut bad_events = Vec::new();
    match format {
        HookFormat::JsonNested | HookFormat::TomlNested | HookFormat::YamlNested => {
            if !root.is_object() {
                bad_events.push("the document".to_string());
            } else {
                walk_nested(root, provenance, &mut specs, &mut bad_events);
            }
        }
        HookFormat::JsonFlat | HookFormat::TomlFlat => {
            if !root.is_object() {
                bad_events.push("the document".to_string());
            } else {
                walk_flat(root, provenance, &mut specs, &mut bad_events);
            }
        }
        HookFormat::JsonHookSet => walk_hook_set(root, provenance, &mut specs, &mut bad_events),
        HookFormat::TomlArray => walk_array(root, provenance, &mut specs, &mut bad_events),
        HookFormat::JsonDirectory | HookFormat::YamlEventDirectory => unreachable!(),
    }
    Ok(Some((specs, bad_events)))
}

fn report_bad_hooks(
    out: &mut HookReadout,
    probe_at: usize,
    source: &registry::HookSource,
    display: &str,
    mut bad_events: Vec<String>,
) {
    if bad_events.is_empty() {
        return;
    }
    bad_events.sort_unstable();
    bad_events.dedup();
    unrecognised(
        &mut out.probes,
        &mut out.findings,
        &mut out.unknown,
        probe_at,
        &SourceContext {
            label: source.label,
            noun: "hooks",
            display,
            claim: Claim {
                owners: source.owners,
                category: FindingCategory::Hook,
            },
        },
        Some(&bad_events.join(", ")),
    );
}

fn publish_hook_specs(out: &mut HookReadout, specs: Vec<HookSpec>, source: &registry::HookSource) {
    // One row per hook presence: repeated declarations of the same event with
    // the same state in one file are the same fact.
    let mut seen: std::collections::BTreeSet<(String, String, Option<bool>)> = Default::default();
    for spec in specs {
        for owner in source.owners {
            if !seen.insert(((*owner).to_string(), spec.event.clone(), spec.enabled)) {
                continue;
            }
            out.hooks.push(Hook {
                agent: (*owner).to_string(),
                event: spec.event.clone(),
                enabled: spec.enabled,
                source: spec.source.clone(),
            });
        }
    }
}

/// Read one hook file. Returns whether it was present and parsed.
fn read_hook_file(
    out: &mut HookReadout,
    source: &registry::HookSource,
    path: &Path,
    syntax: Syntax,
    format: HookFormat,
    files: &crate::cache::FileCache,
) -> bool {
    let Some(file) = read_source(
        &mut Sinks {
            probes: &mut out.probes,
            findings: &mut out.findings,
            unknown: &mut out.unknown,
        },
        source.label,
        "hooks",
        path,
        Claim {
            owners: source.owners,
            category: FindingCategory::Hook,
        },
        files,
    ) else {
        return false;
    };
    let provenance = provenance(&file.display, path);
    match collect_hooks(&file.raw, syntax, format, source.keys, &provenance) {
        Err(_) => {
            unparseable(
                &mut out.findings,
                &mut out.unknown,
                source.label,
                "hooks",
                &file.display,
                Claim {
                    owners: source.owners,
                    category: FindingCategory::Hook,
                },
            );
            false
        }
        Ok(None) => true,
        Ok(Some((specs, bad_events))) => {
            report_bad_hooks(out, file.probe_at, source, &file.display, bad_events);
            publish_hook_specs(out, specs, source);
            true
        }
    }
}

/// One Hermes gateway hook manifest: `HOOK.yaml` names the events, and the
/// handler is code rather than a command. The directory is trusted by
/// placement, so a valid manifest is an enabled row.
fn read_event_manifest(
    out: &mut HookReadout,
    source: &registry::HookSource,
    path: &Path,
    files: &crate::cache::FileCache,
) {
    let Some(file) = read_source(
        &mut Sinks {
            probes: &mut out.probes,
            findings: &mut out.findings,
            unknown: &mut out.unknown,
        },
        source.label,
        "hooks",
        path,
        Claim {
            owners: source.owners,
            category: FindingCategory::Hook,
        },
        files,
    ) else {
        return;
    };
    let document = match parse_document(&file.raw, Syntax::Yaml) {
        Ok(document) => document,
        Err(_) => {
            unparseable(
                &mut out.findings,
                &mut out.unknown,
                source.label,
                "hooks",
                &file.display,
                Claim {
                    owners: source.owners,
                    category: FindingCategory::Hook,
                },
            );
            return;
        }
    };
    let Some(events) = at_keys(&document, source.keys) else {
        return;
    };
    let Some(events) = events.as_array() else {
        unrecognised(
            &mut out.probes,
            &mut out.findings,
            &mut out.unknown,
            file.probe_at,
            &SourceContext {
                label: source.label,
                noun: "hooks",
                display: &file.display,
                claim: Claim {
                    owners: source.owners,
                    category: FindingCategory::Hook,
                },
            },
            source.keys.first().copied(),
        );
        return;
    };
    let provenance = provenance(&file.display, path);
    let mut specs = Vec::new();
    let mut bad = Vec::new();
    for event in events {
        match event.as_str() {
            Some(event) => specs.push(hook_spec(event, Some(true), provenance.clone())),
            None => bad.push("events".to_string()),
        }
    }
    report_bad_hooks(out, file.probe_at, source, &file.display, bad);
    publish_hook_specs(out, specs, source);
}

/// Read a directory of hook files, or a directory of `<name>/HOOK.yaml`
/// manifests. Returns after pushing the directory's own probe.
fn read_hook_directory(
    out: &mut HookReadout,
    source: &registry::HookSource,
    path: &Path,
    display: &str,
    files: &crate::cache::FileCache,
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
                    FindingCategory::Hook,
                    FindingKind::ConfigUnreadable,
                    format!("{} hooks config cannot be read", source.label),
                    format!("{display}: {err}. Its hooks are unknown, not zero."),
                    Provenance::new(display.to_string(), None),
                    None,
                )
                .about(source.owners.iter().copied())
                .targeting(FindingTarget::File {
                    path: display.to_string(),
                }),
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

    for (name, child) in children {
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        match source.format {
            HookFormat::JsonDirectory => {
                if child.extension().and_then(|extension| extension.to_str()) != Some("json") {
                    continue;
                }
                read_hook_file(
                    out,
                    source,
                    &child,
                    Syntax::Json,
                    HookFormat::JsonNested,
                    files,
                );
            }
            HookFormat::YamlEventDirectory => {
                if !child.is_dir()
                    || !child.join("handler.py").is_file()
                    || !child.join("HOOK.yaml").is_file()
                {
                    continue;
                }
                read_event_manifest(out, source, &child.join("HOOK.yaml"), files);
            }
            _ => unreachable!(),
        }
    }
}

pub fn read_hooks(tables: &registry::Merged) -> HookReadout {
    read_hooks_with(tables, &crate::cache::FileCache::default())
}

/// The same read, sharing one file cache with the other readers of a scan.
pub fn read_hooks_with(tables: &registry::Merged, files: &crate::cache::FileCache) -> HookReadout {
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

        match source.format {
            HookFormat::JsonDirectory | HookFormat::YamlEventDirectory => {
                let display = crate::paths::display(&path);
                read_hook_directory(&mut out, source, &path, &display, files);
            }
            format => {
                let syntax = match format {
                    HookFormat::JsonNested | HookFormat::JsonFlat | HookFormat::JsonHookSet => {
                        Syntax::Json
                    }
                    HookFormat::TomlNested | HookFormat::TomlFlat | HookFormat::TomlArray => {
                        Syntax::Toml
                    }
                    HookFormat::YamlNested => Syntax::Yaml,
                    HookFormat::JsonDirectory | HookFormat::YamlEventDirectory => unreachable!(),
                };
                read_hook_file(&mut out, source, &path, syntax, format, files);
            }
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
    fn nested_hooks_keep_presence_and_declared_state() {
        let home = scratch("nested");
        write(
            &home,
            ".claude/settings.json",
            r#"{"hooks":{"SessionStart":[{"matcher":"Bash","hooks":[{"type":"command","command":"echo start","timeout":30,"enabled":false}]}],"Stop":[{"type":"command","command":"echo stop"}]}}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 2, "{:?}", read.hooks);
        let start = read
            .hooks
            .iter()
            .find(|hook| hook.event == "SessionStart")
            .expect("the start hook");
        assert_eq!(start.enabled, Some(false));
        let stop = read
            .hooks
            .iter()
            .find(|hook| hook.event == "Stop")
            .expect("the stop hook");
        assert_eq!(stop.enabled, None);
        assert_eq!(read.own_count("claude"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn flat_hooks_are_one_row_per_event_state() {
        let home = scratch("flat");
        write(
            &home,
            ".cursor/hooks.json",
            r#"{"hooks":{"beforeShellExecution":[{"command":"echo one","type":"command"},{"url":"https://example.invalid/hook"},"echo two"]}}"#,
        );
        let read = hooks_in(&home);
        // Three declarations of the same event with the same unknown state are
        // one presence row: the command is never extracted.
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        assert_eq!(read.hooks[0].event, "beforeShellExecution");
        assert_eq!(read.hooks[0].enabled, None);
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
        assert_eq!(hook.enabled, None);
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
    fn hook_rows_carry_no_command_text() {
        let home = scratch("hook-secrets");
        write(
            &home,
            ".claude/settings.json",
            r#"{"hooks":{"SessionStart":[{"command":"run --token not-a-real-value --header \"Authorization: Bearer sk-test-only\" https://user:not-a-real-password@example.invalid/x"}]}}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1);
        let serialized = serde_json::to_string(&read.hooks[0]).expect("the hook serialises");
        for leaked in [
            "not-a-real-value",
            "sk-test-only",
            "not-a-real-password",
            "run --token",
        ] {
            assert!(
                !serialized.contains(leaked),
                "{leaked} leaked: {serialized}"
            );
        }
        assert!(
            !read
                .findings
                .iter()
                .any(|finding| finding.kind == FindingKind::SecretInPlaintext),
            "nothing was read, so nothing is reported"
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

    #[test]
    fn yaml_allow_list_reads_enabled_and_disabled_names() {
        let home = scratch("hermes-allow");
        write(
            &home,
            ".hermes/config.yaml",
            "plugins:\n  enabled:\n    - alpha\n    - beta\n  disabled:\n    - beta\n",
        );
        let read = plugins_in(&home);
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert_eq!(by("alpha").enabled, Some(true));
        assert_eq!(by("beta").enabled, Some(false));
        assert_eq!(read.own_count("hermes"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn hermes_directory_requires_a_manifest_and_defaults_to_disabled() {
        let home = scratch("hermes-plugins");
        write(
            &home,
            ".hermes/config.yaml",
            "plugins:\n  enabled:\n    - alpha\n  disabled:\n    - beta\n",
        );
        write(&home, ".hermes/plugins/alpha/plugin.yaml", "name: alpha\n");
        write(&home, ".hermes/plugins/beta/plugin.yaml", "name: beta\n");
        write(&home, ".hermes/plugins/gamma/plugin.yaml", "name: gamma\n");
        // Reserved sub-categories are not general plugins, even with a
        // manifest in the sub-category directory.
        write(
            &home,
            ".hermes/plugins/platforms/plugin.yaml",
            "name: platforms\n",
        );
        // A directory without a manifest is not a plugin.
        write(&home, ".hermes/plugins/latent/notes.md", "not a plugin\n");

        let read = plugins_in(&home);
        let mut names: Vec<&str> = read.plugins.iter().map(|row| row.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["alpha", "beta", "gamma"]);
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert_eq!(by("alpha").enabled, Some(true));
        assert_eq!(by("beta").enabled, Some(false));
        assert_eq!(
            by("gamma").enabled,
            Some(false),
            "a discovered but unlisted plugin is disabled"
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn antigravity_reads_its_hook_set_not_gemini_clis_settings() {
        let home = scratch("agy-hooks");
        write(
            &home,
            ".gemini/config/hooks.json",
            r#"{"cmux":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"echo agy"}]}]}}"#,
        );
        write(
            &home,
            ".gemini/settings.json",
            r#"{"hooks":{"SessionStart":[{"command":"echo gemini"}]}}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        let hook = &read.hooks[0];
        assert_eq!(hook.event, "PreToolUse");
        assert!(hook.source.file.ends_with(".gemini/config/hooks.json"));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn yaml_nested_hooks_read_hermes_shell_shape() {
        let home = scratch("hermes-hooks");
        write(
            &home,
            ".hermes/config.yaml",
            "hooks:\n  on_session_start:\n    - command: echo start\n      timeout: 5\n",
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        let hook = &read.hooks[0];
        assert_eq!(hook.agent, "hermes");
        assert_eq!(hook.event, "on_session_start");
        assert_eq!(hook.enabled, None);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn hermes_gateway_hooks_are_inventoried_from_their_manifests() {
        let home = scratch("hermes-gateway");
        write(
            &home,
            ".hermes/hooks/audit/HOOK.yaml",
            "name: audit\nevents:\n  - agent:start\n  - agent:end\n",
        );
        write(
            &home,
            ".hermes/hooks/audit/handler.py",
            "def handle(**kw): pass\n",
        );
        // The vendor skips a directory without both files.
        write(
            &home,
            ".hermes/hooks/incomplete/HOOK.yaml",
            "name: incomplete\nevents:\n  - session:start\n",
        );

        let read = hooks_in(&home);
        let mut events: Vec<&str> = read.hooks.iter().map(|hook| hook.event.as_str()).collect();
        events.sort_unstable();
        assert_eq!(events, ["agent:end", "agent:start"]);
        assert!(read.hooks.iter().all(|hook| hook.enabled == Some(true)));
        assert_eq!(read.own_count("hermes"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn toml_array_hooks_read_event_and_type_fields() {
        let home = scratch("toml-array-hooks");
        write(
            &home,
            ".kimi/config.toml",
            "[[hooks]]\nevent = \"PostToolUse\"\nmatcher = \"Write\"\ncommand = \"echo kimi\"\ntimeout = 10\n",
        );
        write(
            &home,
            ".vibe/hooks.toml",
            "[[hooks]]\nname = \"guard\"\ntype = \"pre_tool\"\nmatch = \"bash\"\ncommand = \"echo vibe\"\n",
        );
        let read = hooks_in(&home);
        let by_agent = |agent: &str| {
            read.hooks
                .iter()
                .find(|hook| hook.agent == agent)
                .unwrap_or_else(|| panic!("{agent} has a hook"))
        };
        let kimi = by_agent("kimi");
        assert_eq!(kimi.event, "PostToolUse");
        let vibe = by_agent("vibe");
        assert_eq!(vibe.event, "pre_tool");
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn toml_flat_hooks_read_an_event_keyed_array() {
        let home = scratch("toml-flat-hooks");
        write(
            &home,
            ".jcode/config.toml",
            "[hooks]\nSessionStart = [\"echo start\"]\n",
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        assert_eq!(read.hooks[0].event, "SessionStart");
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_json_hook_directory_reads_each_file() {
        let home = scratch("json-hook-dir");
        write(
            &home,
            ".grok/hooks/session.json",
            r#"{"hooks":{"SessionStart":[{"type":"command","command":"echo start"}]}}"#,
        );
        write(
            &home,
            ".grok/hooks/stop.json",
            r#"{"hooks":{"Stop":[{"type":"command","command":"echo stop"}]}}"#,
        );
        write(&home, ".grok/hooks/notes.txt", "ignored\n");
        let read = hooks_in(&home);
        let mut events: Vec<&str> = read.hooks.iter().map(|hook| hook.event.as_str()).collect();
        events.sort_unstable();
        assert_eq!(events, ["SessionStart", "Stop"]);
        assert_eq!(
            read.hooks
                .iter()
                .filter(|hook| hook.source.file.ends_with(".grok/hooks/session.json"))
                .count(),
            1
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn toml_array_plugins_read_vibe_enabled_plugins() {
        let home = scratch("vibe-plugins");
        write(
            &home,
            ".vibe/config.toml",
            "enabled_plugins = [\"alpha\", \"beta@market\"]\n",
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        let beta = read
            .plugins
            .iter()
            .find(|row| row.name == "beta")
            .expect("beta is a row");
        assert_eq!(beta.marketplace.as_deref(), Some("market"));
        assert_eq!(read.own_count("vibe"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_toml_allow_list_reads_both_agent_shapes() {
        let home = scratch("toml-allow");
        write(
            &home,
            ".vibe/config.toml",
            "enabled_plugins = [\"alpha\"]\ndisabled_plugins = [\"beta\"]\n",
        );
        // gptme's `plugins` table also holds `paths`; only the allow-list is a
        // plugin, and `paths` must never appear as one.
        write(
            &home,
            ".config/gptme/config.toml",
            "[plugins]\nenabled = [\"gamma\"]\npaths = [\"~/plugins\"]\n",
        );
        let read = plugins_in(&home);
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert_eq!(by("alpha").enabled, Some(true));
        assert_eq!(by("beta").enabled, Some(false));
        assert_eq!(by("gamma").enabled, Some(true));
        assert!(
            read.plugins.iter().all(|row| row.name != "paths"),
            "a discovery path is not a plugin"
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn yaml_map_plugins_read_goose_extensions() {
        let home = scratch("goose-plugins");
        write(
            &home,
            ".config/goose/config.yaml",
            "extensions:\n  alpha:\n    enabled: true\n  beta:\n    enabled: false\n",
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        assert_eq!(
            read.plugins
                .iter()
                .find(|row| row.name == "alpha")
                .map(|row| row.enabled),
            Some(Some(true))
        );
        assert_eq!(
            read.plugins
                .iter()
                .find(|row| row.name == "beta")
                .map(|row| row.enabled),
            Some(Some(false))
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn ignored_directory_children_are_not_plugins() {
        let home = scratch("grok-ignore");
        write(
            &home,
            ".grok/plugins/marketplaces/cache/plugin.json",
            "{}\n",
        );
        write(&home, ".grok/plugins/known_marketplaces.json", "{}\n");
        write(&home, ".grok/plugins/real-plugin/readme.md", "one plugin\n");
        let read = plugins_in(&home);
        let names: Vec<&str> = read.plugins.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["real-plugin"]);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_manifest_directory_skips_children_without_the_manifest() {
        let home = scratch("qwen-manifest");
        write(&home, ".qwen/extensions/good/qwen-extension.json", "{}\n");
        write(&home, ".qwen/extensions/bad/other.txt", "not a plugin\n");
        let read = plugins_in(&home);
        let names: Vec<&str> = read.plugins.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["good"]);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_malformed_yaml_plugin_source_is_unknown() {
        let home = scratch("bad-yaml");
        write(&home, ".hermes/config.yaml", "plugins: [\n");
        let read = plugins_in(&home);
        assert_eq!(read.own_count("hermes"), None);
        assert!(read
            .findings
            .iter()
            .any(|finding| finding.kind == FindingKind::ConfigUnparseable));
        std::fs::remove_dir_all(&home).ok();
    }
}
