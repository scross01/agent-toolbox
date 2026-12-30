//! Hook sources: the events each agent has configured, presence only.

use super::*;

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
    ignore: &[&str],
    specs: &mut Vec<HookSpec>,
    bad_events: &mut Vec<String>,
) {
    let Some(events) = root.as_object() else {
        bad_events.push("the document".to_string());
        return;
    };
    for (event, groups) in events {
        if ignore.contains(&event.as_str()) {
            continue;
        }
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
        match entries {
            // Jcode maps an event to one command string.
            Value::String(_) => specs.push(hook_spec(event, None, provenance.clone())),
            Value::Array(entries) => {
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
            _ => bad_events.push(event.clone()),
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
            &[],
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
    ignore: &[&str],
    provenance: &Provenance,
) -> Result<HookCollection, ParseError> {
    let document = parse_document(raw, syntax)?;
    if format == HookFormat::ZeroJson {
        let mut specs = Vec::new();
        let mut bad_events = Vec::new();
        let Value::Object(root) = &document else {
            bad_events.push("the document".to_string());
            return Ok(Some((specs, bad_events)));
        };
        let master = match root.get("enabled") {
            None => true,
            Some(Value::Bool(enabled)) => *enabled,
            Some(_) => {
                bad_events.push("the document".to_string());
                true
            }
        };
        let entries = match root.get("hooks") {
            None => return Ok(None),
            Some(Value::Array(entries)) => entries,
            Some(_) => {
                bad_events.push("hooks".to_string());
                return Ok(Some((specs, bad_events)));
            }
        };
        for entry in entries {
            let Some(obj) = entry.as_object() else {
                bad_events.push("an entry".to_string());
                continue;
            };
            let Some(event) = obj.get("event").and_then(Value::as_str) else {
                bad_events.push("an entry".to_string());
                continue;
            };
            let entry_enabled = match obj.get("enabled") {
                None => true,
                Some(Value::Bool(enabled)) => *enabled,
                Some(_) => {
                    bad_events.push("an entry".to_string());
                    continue;
                }
            };
            specs.push(hook_spec(
                event,
                Some(master && entry_enabled),
                provenance.clone(),
            ));
        }
        return Ok(Some((specs, bad_events)));
    }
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
                walk_nested(root, provenance, ignore, &mut specs, &mut bad_events);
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
        HookFormat::JsonDirectory | HookFormat::YamlEventDirectory | HookFormat::ZeroJson => {
            unreachable!()
        }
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
    match collect_hooks(
        &file.raw,
        syntax,
        format,
        source.keys,
        source.ignore,
        &provenance,
    ) {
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
                    HookFormat::JsonNested
                    | HookFormat::JsonFlat
                    | HookFormat::JsonHookSet
                    | HookFormat::ZeroJson => Syntax::Json,
                    HookFormat::TomlNested | HookFormat::TomlFlat | HookFormat::TomlArray => {
                        Syntax::Toml
                    }
                    HookFormat::YamlNested => Syntax::Yaml,
                    HookFormat::JsonDirectory | HookFormat::YamlEventDirectory => {
                        unreachable!()
                    }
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
mod zero_tests {
    use super::*;
    use crate::registry::tables_in;
    use std::path::{Path, PathBuf};

    fn scratch(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("atb-hooks-zero-{}-{tag}", std::process::id()));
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

    fn hooks_in(home: &Path) -> HookReadout {
        crate::paths::with_home(home, || read_hooks(&tables_in(&crate::config::dir())))
    }

    #[test]
    fn zero_master_switch_and_entry_state_read_effective_enablement() {
        let home = scratch("master");
        write(
            &home,
            ".config/zero/hooks.json",
            r#"{"enabled":false,"hooks":[{"id":"h1","event":"beforeTool","command":"echo","args":[],"enabled":true}]}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        let row = &read.hooks[0];
        assert_eq!(row.agent, "zero");
        assert_eq!(row.event, "beforeTool");
        assert_eq!(row.enabled, Some(false));
        std::fs::remove_dir_all(&home).ok();

        let home = scratch("entry-off");
        write(
            &home,
            ".config/zero/hooks.json",
            r#"{"enabled":true,"hooks":[{"event":"sessionStart","enabled":false},{"event":"sessionEnd"}]}"#,
        );
        let read = hooks_in(&home);
        let start = read
            .hooks
            .iter()
            .find(|hook| hook.event == "sessionStart")
            .expect("the disabled hook");
        assert_eq!(start.enabled, Some(false));
        let end = read
            .hooks
            .iter()
            .find(|hook| hook.event == "sessionEnd")
            .expect("the enabled hook");
        assert_eq!(end.enabled, Some(true));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn zero_hooks_without_the_array_are_zero_not_unknown() {
        let home = scratch("no-hooks");
        write(&home, ".config/zero/hooks.json", r#"{"enabled":true}"#);
        let read = hooks_in(&home);
        assert!(read.hooks.is_empty());
        assert_eq!(read.own_count("zero"), Some(0));
        assert!(
            !read
                .findings
                .iter()
                .any(|finding| finding.agents.contains(&"zero".to_string())),
            "{:?}",
            read.findings
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn zero_malformed_entry_is_a_shape_finding() {
        let home = scratch("bad-entry");
        write(
            &home,
            ".config/zero/hooks.json",
            r#"{"enabled":true,"hooks":[{"event":"beforeTool","enabled":"yes"},{"command":"echo"},{"event":"afterTool"}]}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        assert_eq!(read.hooks[0].event, "afterTool");
        assert_eq!(read.own_count("zero"), None);
        assert!(
            read.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::ConfigUnrecognised),
            "{:?}",
            read.findings
        );
        std::fs::remove_dir_all(&home).ok();
    }
}
