//! Reading every provider source and folding the declarations into
//! one row per provider.

use super::*;

/// Read every declared provider source from one registry table.
pub fn read_all(tables: &registry::Merged) -> ProviderReadout {
    read_all_with(tables, &crate::cache::FileCache::default())
}

/// The same read, sharing one file cache with the other readers of a scan.
pub fn read_all_with(
    tables: &registry::Merged,
    files: &crate::cache::FileCache,
) -> ProviderReadout {
    let mut raw: Vec<Raw> = Vec::new();
    let mut findings: Vec<Finding> = Vec::new();
    let mut probes: Vec<Probe> = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    let note_unknown = |unknown: &mut Vec<String>, agent: &str| {
        if !unknown.iter().any(|id| id == agent) {
            unknown.push(agent.to_string());
        }
    };

    for source in tables
        .providers()
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        let display = crate::paths::display(&path);
        let label = format!("{} model providers", source.label);

        // Application databases are binary: read them read-only, never as
        // text, and an unknown schema is unknown without a finding.
        if matches!(
            source.format,
            ProviderFormat::CherryDb
                | ProviderFormat::ClineDb
                | ProviderFormat::CursorDb
                | ProviderFormat::CrushDb
                | ProviderFormat::UnslothDb
                | ProviderFormat::RooDb
                | ProviderFormat::TraeDb
                | ProviderFormat::QoderDb
                | ProviderFormat::NodDb
                | ProviderFormat::OmpDb
        ) {
            if !crate::paths::exists(&path) {
                probes.push(Probe {
                    path: display,
                    label,
                    result: ProbeResult::Absent,
                    detail: None,
                });
                continue;
            }
            match read_db_source(source.format, source.agent, &path, &display) {
                Ok(mut decls) => {
                    probes.push(Probe {
                        path: display,
                        label,
                        result: ProbeResult::Found,
                        detail: None,
                    });
                    for decl in &mut decls {
                        decl.decl.from_database = true;
                    }
                    raw.extend(decls);
                }
                Err(ReadErr::Schema(detail)) => {
                    probes.push(Probe {
                        path: display,
                        label,
                        result: ProbeResult::Unreadable,
                        detail: Some(detail),
                    });
                    note_unknown(&mut unknown, source.agent);
                }
                Err(ReadErr::Parse(detail)) => {
                    probes.push(Probe {
                        path: display.clone(),
                        label: label.clone(),
                        result: ProbeResult::Unreadable,
                        detail: Some(detail.clone()),
                    });
                    findings.push(
                        Finding::new(
                            FindingCategory::Provider,
                            FindingKind::ConfigUnreadable,
                            format!("{} database cannot be read", source.label),
                            format!(
                                "{display}: {detail}. Its model providers are unknown, not zero."
                            ),
                            Provenance::new(display.clone(), None),
                            None,
                        )
                        .about([source.agent])
                        .targeting(FindingTarget::File { path: display }),
                    );
                    note_unknown(&mut unknown, source.agent);
                }
                Err(ReadErr::Shape(detail)) => {
                    probes.push(Probe {
                        path: display.clone(),
                        label,
                        result: ProbeResult::Unreadable,
                        detail: Some(detail.clone()),
                    });
                    findings.push(
                        Finding::new(
                            FindingCategory::Provider,
                            FindingKind::ConfigUnrecognised,
                            format!(
                                "{} model providers are in an unrecognised shape",
                                source.label
                            ),
                            format!("{display}: {detail}"),
                            Provenance::new(display.clone(), None),
                            None,
                        )
                        .about([source.agent])
                        .targeting(FindingTarget::File { path: display }),
                    );
                    note_unknown(&mut unknown, source.agent);
                }
            }
            continue;
        }

        let text = match files.read_to_string(&path) {
            Ok(text) => {
                probes.push(Probe {
                    path: display.clone(),
                    label: label.clone(),
                    result: ProbeResult::Found,
                    detail: None,
                });
                text
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                probes.push(Probe {
                    path: display,
                    label,
                    result: ProbeResult::Absent,
                    detail: None,
                });
                continue;
            }
            Err(err) => {
                probes.push(Probe {
                    path: display.clone(),
                    label: label.clone(),
                    result: ProbeResult::Unreadable,
                    detail: Some(err.to_string()),
                });
                findings.push(
                    Finding::new(
                        FindingCategory::Provider,
                        FindingKind::ConfigUnreadable,
                        format!("{} config cannot be read", source.label),
                        format!("{display}: {err}. Its model providers are unknown, not zero."),
                        Provenance::new(display.clone(), None),
                        None,
                    )
                    .about([source.agent])
                    .targeting(FindingTarget::File { path: display }),
                );
                note_unknown(&mut unknown, source.agent);
                continue;
            }
        };

        let auth_path = source
            .auth_path
            .and_then(|spec| crate::platform::resolve(&spec));
        match read_source(
            source.format,
            source.agent,
            &text,
            &path,
            &display,
            auth_path.as_deref(),
        ) {
            Ok(decls) => raw.extend(decls),
            Err(ReadErr::Schema(detail)) => {
                findings.push(
                    Finding::new(
                        FindingCategory::Provider,
                        FindingKind::ConfigUnreadable,
                        format!("{} config cannot be read", source.label),
                        format!("{display}: {detail}. Its model providers are unknown, not zero."),
                        Provenance::new(display.clone(), None),
                        None,
                    )
                    .about([source.agent])
                    .targeting(FindingTarget::File { path: display }),
                );
                note_unknown(&mut unknown, source.agent);
            }
            Err(ReadErr::Parse(detail)) => {
                findings.push(
                    Finding::new(
                        FindingCategory::Provider,
                        FindingKind::ConfigUnparseable,
                        format!("{} config does not parse", source.label),
                        format!("{display}: {detail}. Its model providers are unknown, not zero."),
                        Provenance::new(display.clone(), None),
                        None,
                    )
                    .about([source.agent])
                    .targeting(FindingTarget::File { path: display }),
                );
                note_unknown(&mut unknown, source.agent);
            }
            Err(ReadErr::Shape(detail)) => {
                findings.push(
                    Finding::new(
                        FindingCategory::Provider,
                        FindingKind::ConfigUnrecognised,
                        format!(
                            "{} model providers are in an unrecognised shape",
                            source.label
                        ),
                        format!("{display}: {detail}. Its model providers are unknown, not empty."),
                        Provenance::new(display.clone(), None),
                        None,
                    )
                    .about([source.agent])
                    .targeting(FindingTarget::File { path: display }),
                );
                note_unknown(&mut unknown, source.agent);
            }
        }
    }

    let mut declarations = dedupe(raw, &mut findings);
    declarations.sort_by(|a, b| {
        group_key(a)
            .cmp(&group_key(b))
            .then(a.agent.cmp(&b.agent))
            .then(a.name.cmp(&b.name))
    });
    let providers = group(declarations.clone());

    ProviderReadout {
        providers,
        declarations,
        findings,
        probes,
        unknown,
    }
}

/// Merge declarations of the same provider by the same agent (Claude's
/// sign-in and its settings env describe one Anthropic provider), and raise
/// the plaintext-credential finding for each inline key found.
pub(in crate::providers) fn dedupe(
    raw: Vec<Raw>,
    findings: &mut Vec<Finding>,
) -> Vec<ProviderDeclaration> {
    let mut out: Vec<ProviderDeclaration> = Vec::new();
    for item in raw {
        if let Some(field) = &item.inline_secret {
            findings.push(
                Finding::new(
                    FindingCategory::Provider,
                    FindingKind::SecretInPlaintext,
                    format!("{} holds a plaintext credential", item.decl.name),
                    format!("{field} in {}.", item.decl.source.file),
                    item.decl.source.clone(),
                    Some(secrets::secret_remediation(
                        Some(&item.decl.agent),
                        &item.decl.source.file,
                    )),
                )
                .about([item.decl.agent.clone()])
                .targeting(FindingTarget::File {
                    path: item
                        .decl
                        .source
                        .path
                        .clone()
                        .unwrap_or_else(|| item.decl.source.file.clone()),
                }),
            );
        }
        let decl = item.decl;
        let key = (
            decl.agent.clone(),
            group_key(&decl),
            decl.name.to_lowercase(),
        );
        if let Some(existing) = out
            .iter_mut()
            .find(|d| (d.agent.clone(), group_key(d), d.name.to_lowercase()) == key)
        {
            existing.active = existing.active || decl.active;
            if existing.auth == ProviderAuth::Unknown && decl.auth != ProviderAuth::Unknown {
                existing.auth = decl.auth;
                existing.auth_ref = decl.auth_ref.clone();
            }
            if decl.endpoint.is_some() {
                existing.endpoint = decl.endpoint.clone();
            }
            for field in &decl.redacted {
                if !existing.redacted.contains(field) {
                    existing.redacted.push(field.clone());
                }
            }
        } else {
            out.push(decl);
        }
    }
    out
}

/// The identity a declaration groups under: its endpoint, or its name when
/// no endpoint is known.
pub(in crate::providers) fn group_key(decl: &ProviderDeclaration) -> String {
    match &decl.endpoint {
        Some(endpoint) => endpoint.clone(),
        // Squashed, so the key the interfaces derive from the display name
        // (`Xiaomi MiMo` → `builtin:xiaomimimo`) is this same string.
        None => format!("builtin:{}", squash(&decl.name)),
    }
}

pub(in crate::providers) fn group(declarations: Vec<ProviderDeclaration>) -> Vec<ModelProvider> {
    let mut by_key: BTreeMap<String, ModelProvider> = BTreeMap::new();
    for decl in declarations {
        let key = group_key(&decl);
        let entry = by_key.entry(key.clone()).or_insert_with(|| ModelProvider {
            key: key.clone(),
            endpoint: decl.endpoint.clone(),
            name: decl.name.clone(),
            agents: Vec::new(),
            declarations: Vec::new(),
        });
        if !entry.agents.contains(&decl.agent) {
            entry.agents.push(decl.agent.clone());
        }
        entry.declarations.push(decl);
    }
    let mut providers: Vec<ModelProvider> = by_key.into_values().collect();
    for provider in &mut providers {
        provider.agents.sort();
        // One group, one name: when the declarations name a known provider
        // in differing spellings (`google` here, `gemini` there), the
        // endpoint host's canonical name is the group's. A declaration
        // whose name is a proper multi-word label keeps it, because no
        // declaration then squashes to a known id.
        let names_known_provider = provider
            .declarations
            .iter()
            .any(|decl| canonical_display_name(&squash(&decl.name)).is_some());
        if names_known_provider {
            if let Some(endpoint) = &provider.endpoint {
                if let Some(canonical) = host_display_name(endpoint) {
                    provider.name = canonical.to_string();
                }
            }
        }
    }
    providers.sort_by(|a, b| {
        a.endpoint
            .cmp(&b.endpoint)
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    providers
}
