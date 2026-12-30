//! Plugin sources: what each agent's configuration declares or installs.

use super::*;

/// A plugin declaration before it is attributed to an owner.
struct PluginSpec {
    raw_key: String,
    name: String,
    marketplace: Option<String>,
    enabled: Option<bool>,
    redacted: Vec<String>,
    source: Provenance,
}

/// A suffix that is a version, not a marketplace: `1.2.0`, `v2`, `2024.1`.
/// There is no syntax that tells them apart, so the numeric shape decides.
fn looks_like_version(suffix: &str) -> bool {
    let rest = suffix.strip_prefix('v').unwrap_or(suffix);
    rest.starts_with(|c: char| c.is_ascii_digit())
}

fn plugin_spec(raw_name: &str, enabled: Option<bool>, source: Provenance) -> PluginSpec {
    // A local path is displayed by its file name, like a directory child, so
    // the same plugin declared twice dedupes and reads the same way.
    let (name, marketplace) = if is_path_spec(raw_name) {
        (plugin_key(raw_name), None)
    } else {
        let (name, suffix) = split_marketplace(raw_name);
        // `beta@market` names a marketplace; `opencode-vibeguard@1.2.0` names
        // a version, which is not a marketplace and is not identity.
        (name, suffix.filter(|suffix| !looks_like_version(suffix)))
    };
    // `plugin_key` strips a version but keeps a marketplace, so two
    // marketplaces of one plugin stay two rows.
    named_plugin_spec(&name, marketplace, enabled, plugin_key(raw_name), source)
}

/// Build a spec from a name and marketplace that are already separate, applying
/// the same redaction and identity rules as `plugin_spec`.
fn named_plugin_spec(
    name: &str,
    marketplace: Option<String>,
    enabled: Option<bool>,
    raw_key: String,
    source: Provenance,
) -> PluginSpec {
    let mut redacted = Vec::new();
    let clean_name = redact_command(name);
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
        raw_key,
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

/// Paseo's `config.json`: a `plugins` map whose entries are enabled only while
/// the root `pluginsEnabled` master switch is true and the entry's own
/// `enabled` flag is not `false`. The switch defaults to `false`, so every
/// configured plugin reads disabled until it is turned on.
fn push_paseo_plugins(
    document: &Value,
    keys: &[&str],
    provenance: &Provenance,
    specs: &mut Vec<PluginSpec>,
    bad_keys: &mut Vec<String>,
) {
    let Some(key) = keys.first().copied() else {
        return;
    };
    let value = match plugin_value(document, key) {
        Ok(value) => value,
        Err(()) => {
            bad_keys.push(key.to_string());
            return;
        }
    };
    let Some(value) = value else { return };
    let Some(entries) = value.as_object() else {
        bad_keys.push(key.to_string());
        return;
    };
    let master = document
        .get("pluginsEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    for (name, entry) in entries {
        let explicit = match entry {
            Value::Bool(enabled) => Some(*enabled),
            Value::Object(map) => map.get("enabled").and_then(Value::as_bool),
            _ => None,
        };
        let enabled = Some(master && explicit != Some(false));
        specs.push(plugin_spec(name, enabled, provenance.clone()));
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
        if source.format == PluginFormat::NestedDirectory {
            read_plugin_nested_directory(&mut out, &mut rows, source, &path, &display);
            continue;
        }
        if source.format == PluginFormat::ZeroDirectory {
            read_zero_plugin_directory(&mut out, &mut rows, source, &path, &display);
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
            PluginFormat::JsonArray
            | PluginFormat::JsonMap
            | PluginFormat::VsCodeInstalled
            | PluginFormat::PaseoJson => Syntax::Json,
            PluginFormat::TomlTable | PluginFormat::TomlArray | PluginFormat::TomlAllowList => {
                Syntax::Toml
            }
            PluginFormat::YamlMap | PluginFormat::YamlAllowList => Syntax::Yaml,
            PluginFormat::Directory
            | PluginFormat::NestedDirectory
            | PluginFormat::ZeroDirectory => unreachable!(),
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
            PluginFormat::PaseoJson => push_paseo_plugins(
                &document,
                source.keys,
                &provenance,
                &mut specs,
                &mut bad_keys,
            ),
            PluginFormat::JsonMap | PluginFormat::TomlTable | PluginFormat::YamlMap => {
                push_plugin_maps(
                    &document,
                    source.keys,
                    &provenance,
                    &mut specs,
                    &mut bad_keys,
                );
            }
            PluginFormat::VsCodeInstalled => push_vscode_installed(
                &document,
                source.keys,
                &provenance,
                &mut specs,
                &mut bad_keys,
            ),
            PluginFormat::Directory
            | PluginFormat::NestedDirectory
            | PluginFormat::ZeroDirectory => unreachable!(),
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

/// Zero keeps one directory per plugin, each with a `plugin.json` manifest.
/// The manifest's `enabled` bool (default true) is the plugin's state; the
/// directory root also holds lockfiles, which are skipped.
fn read_zero_plugin_directory(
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
        if !child.metadata().is_ok_and(|metadata| metadata.is_dir()) {
            continue;
        }
        let Some(manifest_name) = source.manifest else {
            continue;
        };
        let manifest_path = child.join(manifest_name);
        if !manifest_path.is_file() {
            continue;
        }
        let manifest_display = crate::paths::display(&manifest_path);
        let text = match fs::read_to_string(&manifest_path) {
            Ok(text) => text,
            Err(err) => {
                out.findings.push(
                    Finding::new(
                        FindingCategory::Plugin,
                        FindingKind::ConfigUnreadable,
                        format!("{} plugin manifest cannot be read", source.label),
                        format!("{manifest_display}: {err}. Its plugin state is unknown."),
                        Provenance::new(manifest_display.clone(), None),
                        None,
                    )
                    .about(source.owners.iter().copied())
                    .targeting(FindingTarget::File {
                        path: manifest_display,
                    }),
                );
                note_unknown(&mut out.unknown, source.owners);
                continue;
            }
        };
        let manifest = match crate::jsonc::parse_jsonc(&text) {
            Ok(Value::Object(manifest)) => manifest,
            Ok(_) | Err(_) => {
                out.findings.push(
                    Finding::new(
                        FindingCategory::Plugin,
                        FindingKind::ConfigUnparseable,
                        format!("{} plugin manifest does not parse", source.label),
                        format!("{manifest_display}: the manifest is malformed. Its plugin state is unknown."),
                        Provenance::new(manifest_display.clone(), None),
                        None,
                    )
                    .about(source.owners.iter().copied())
                    .targeting(FindingTarget::File {
                        path: manifest_display,
                    }),
                );
                note_unknown(&mut out.unknown, source.owners);
                continue;
            }
        };
        let enabled = manifest
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        specs.push(plugin_spec(
            &name,
            Some(enabled),
            provenance(&manifest_display, &manifest_path),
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

/// A bucket's child is a plugin only when it holds one of the documented
/// manifests; cache and stray directories have none.
fn has_plugin_manifest(path: &Path) -> bool {
    [
        "plugin.json",
        ".plugin/plugin.json",
        ".github/plugin/plugin.json",
        ".claude-plugin/plugin.json",
    ]
    .iter()
    .any(|manifest| path.join(manifest).is_file())
}

/// The shared Copilot store is two levels deep: a marketplace bucket (or
/// `_direct`) then the plugin directory. Only directory names and manifest
/// existence are read; nothing inside a plugin is opened.
fn read_plugin_nested_directory(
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

    let mut buckets: Vec<(std::ffi::OsString, std::path::PathBuf)> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| (entry.file_name(), entry.path()))
        .collect();
    buckets.sort_by(|a, b| a.0.cmp(&b.0));

    let mut specs = Vec::new();
    for (bucket_name, bucket_path) in buckets {
        let bucket_name = bucket_name.to_string_lossy().into_owned();
        if bucket_name.starts_with('.')
            || bucket_name == "node_modules"
            || source.ignore.contains(&bucket_name.as_str())
        {
            continue;
        }
        match bucket_path.metadata() {
            Ok(metadata) if metadata.is_dir() => {}
            _ => continue,
        }
        let Ok(children) = fs::read_dir(&bucket_path) else {
            continue;
        };
        let mut plugins: Vec<(std::ffi::OsString, std::path::PathBuf)> = children
            .filter_map(|entry| entry.ok())
            .map(|entry| (entry.file_name(), entry.path()))
            .collect();
        plugins.sort_by(|a, b| a.0.cmp(&b.0));
        let marketplace = if bucket_name == "_direct" {
            None
        } else {
            Some(bucket_name.clone())
        };
        for (plugin_name, plugin_path) in plugins {
            let plugin_name = plugin_name.to_string_lossy().into_owned();
            if plugin_name.starts_with('.') {
                continue;
            }
            match plugin_path.metadata() {
                Ok(metadata) if metadata.is_dir() => {}
                _ => continue,
            }
            if !has_plugin_manifest(&plugin_path) {
                continue;
            }
            let raw_key = match &marketplace {
                Some(marketplace) => format!("{plugin_name}@{marketplace}"),
                None => plugin_name.clone(),
            };
            let child_display = crate::paths::display(&plugin_path);
            specs.push(named_plugin_spec(
                &plugin_name,
                marketplace.clone(),
                None,
                raw_key,
                provenance(&child_display, &plugin_path),
            ));
        }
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

/// The last non-empty path segment, trimming trailing separators first.
fn last_path_segment(raw: &str) -> Option<&str> {
    let trimmed = raw.trim_end_matches(['/', '\\']);
    let segment = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    (!segment.is_empty()).then_some(segment)
}

/// VS Code's `agent-plugins/installed.json`: an `installed` array of entries.
/// The file carries no enablement, so every row keeps `enabled: None`.
fn push_vscode_installed(
    document: &Value,
    keys: &[&str],
    provenance: &Provenance,
    specs: &mut Vec<PluginSpec>,
    bad_keys: &mut Vec<String>,
) {
    let Some(key) = keys.first().copied() else {
        return;
    };
    let Some(value) = document.get(key) else {
        bad_keys.push(key.to_string());
        return;
    };
    let Some(entries) = value.as_array() else {
        bad_keys.push(key.to_string());
        return;
    };
    for entry in entries {
        let Some(map) = entry.as_object() else {
            bad_keys.push(key.to_string());
            continue;
        };
        let explicit_name = map
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty());
        let name = explicit_name
            .or_else(|| {
                map.get("relativePath")
                    .and_then(Value::as_str)
                    .and_then(last_path_segment)
            })
            .or_else(|| {
                map.get("pluginUri")
                    .and_then(Value::as_str)
                    .and_then(last_path_segment)
            });
        let Some(name) = name else {
            bad_keys.push(key.to_string());
            continue;
        };
        let marketplace = map
            .get("marketplace")
            .and_then(Value::as_str)
            .filter(|marketplace| !marketplace.is_empty())
            .map(str::to_string);
        let raw_key = match &marketplace {
            Some(marketplace) => format!("{name}@{marketplace}"),
            None => name.to_string(),
        };
        specs.push(named_plugin_spec(
            name,
            marketplace,
            None,
            raw_key,
            provenance.clone(),
        ));
    }
}

/// `name@marketplace` -> (name, Some(marketplace)). A scoped package keeps its
/// leading `@`: `@acme/plugin` has no marketplace because the head is empty.
pub(super) fn split_marketplace(key: &str) -> (String, Option<String>) {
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
pub(super) fn is_path_spec(spec: &str) -> bool {
    spec.starts_with("./")
        || spec.starts_with("../")
        || spec.starts_with('/')
        || spec.starts_with("file:")
}

pub(super) fn plugin_key(spec: &str) -> String {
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
    // A version suffix is not identity; a marketplace suffix is.
    match spec.rsplit_once('@') {
        Some((head, suffix)) if !head.is_empty() && looks_like_version(suffix) => head.to_string(),
        _ => spec.to_string(),
    }
}

/// Dedupe rows by the raw identity kept beside them (`plugin_key` of the
/// unredacted name), then drop the keys. Redaction can collapse two names to
/// the same display text, so identity is never the redacted name.
pub(super) fn dedupe(rows: Vec<(String, Plugin)>) -> Vec<Plugin> {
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

pub(super) fn redact_command(command: &str) -> String {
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

#[cfg(test)]
mod zero_tests {
    use super::*;
    use crate::registry::tables_in;
    use std::path::{Path, PathBuf};

    fn scratch(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("atb-plugins-zero-{}-{tag}", std::process::id()));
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

    #[test]
    fn zero_plugin_directory_reads_manifest_enablement_and_ignores_locks() {
        let home = scratch("plugins");
        write(
            &home,
            ".config/zero/plugins/on/plugin.json",
            r#"{"schemaVersion":1,"id":"on","name":"On"}"#,
        );
        write(
            &home,
            ".config/zero/plugins/off/plugin.json",
            r#"{"id":"off","enabled":false}"#,
        );
        write(&home, ".config/zero/plugins/plugins.lock", "{}");
        write(&home, ".config/zero/plugins/.zero-install.lock", "");
        write(
            &home,
            ".config/zero/plugins/stray/readme.txt",
            "not a plugin",
        );

        let read = plugins_in(&home);
        let rows: Vec<&Plugin> = read
            .plugins
            .iter()
            .filter(|row| row.agent == "zero")
            .collect();
        assert_eq!(rows.len(), 2, "{:?}", rows);
        let on = rows
            .iter()
            .find(|row| row.name == "on")
            .expect("the on plugin");
        assert_eq!(on.enabled, Some(true));
        let off = rows
            .iter()
            .find(|row| row.name == "off")
            .expect("the off plugin");
        assert_eq!(off.enabled, Some(false));
        assert!(
            rows.iter()
                .all(|row| row.source.file.ends_with("plugin.json")),
            "{:?}",
            rows
        );
        assert_eq!(read.own_count("zero"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn zero_malformed_plugin_manifest_is_unknown_and_a_finding() {
        let home = scratch("malformed");
        write(&home, ".config/zero/plugins/bad/plugin.json", "{");
        let read = plugins_in(&home);
        assert_eq!(read.own_count("zero"), None);
        assert!(
            read.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::ConfigUnparseable
                    && finding
                        .evidence
                        .file
                        .contains(".config/zero/plugins/bad/plugin.json")),
            "{:?}",
            read.findings
        );
        assert!(!read.plugins.iter().any(|row| row.name == "bad"));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn zero_absent_plugin_directory_is_an_absent_probe() {
        let home = scratch("absent");
        let read = plugins_in(&home);
        assert!(
            read.probes
                .iter()
                .any(|probe| probe.path == "~/.config/zero/plugins"
                    && probe.result == ProbeResult::Absent),
            "{:?}",
            read.probes
        );
        std::fs::remove_dir_all(&home).ok();
    }
}
