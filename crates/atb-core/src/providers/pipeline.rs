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
    let mut gptme_configs: Vec<GptmeConfig> = Vec::new();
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

        let Some(read) = crate::source::read_source_file(
            &mut crate::source::Sinks {
                probes: &mut probes,
                findings: &mut findings,
                unknown: &mut unknown,
            },
            &path,
            &label,
            files,
            &[source.agent],
            |display, err| {
                Finding::new(
                    FindingCategory::Provider,
                    FindingKind::ConfigUnreadable,
                    format!("{} config cannot be read", source.label),
                    format!("{display}: {err}. Its model providers are unknown, not zero."),
                    Provenance::new(display.to_string(), None),
                    None,
                )
                .about([source.agent])
                .targeting(FindingTarget::File {
                    path: display.to_string(),
                })
            },
        ) else {
            continue;
        };

        // gptme merges config.local.toml over config.toml, so hold both and
        // read them together instead of file by file.
        if source.format == ProviderFormat::GptmeToml {
            gptme_configs.push(GptmeConfig {
                raw: read.raw,
                path,
                display,
                agent: source.agent.to_string(),
                label: source.label.to_string(),
            });
            continue;
        }

        let auth_path = source
            .auth_path
            .and_then(|spec| crate::platform::resolve(&spec));
        match read_source(
            source.format,
            source.agent,
            &read.raw,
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

    if !gptme_configs.is_empty() {
        let agent = gptme_configs[0].agent.as_str();
        match read_gptme_configs(agent, &gptme_configs) {
            // The config declarations go before the credentials store (read
            // earlier in registry order) so first-wins merging keeps the
            // config file as the row's source and its endpoint as the row's
            // endpoint; the stored key only fills what is missing.
            Ok(decls) => {
                raw.splice(0..0, decls);
            }
            Err((index, err)) => {
                let config = &gptme_configs[index];
                let detail = match &err {
                    ReadErr::Parse(detail) | ReadErr::Shape(detail) | ReadErr::Schema(detail) => {
                        detail.clone()
                    }
                };
                let (kind, title) = if matches!(err, ReadErr::Parse(_)) {
                    (
                        FindingKind::ConfigUnparseable,
                        format!("{} config does not parse", config.label),
                    )
                } else {
                    (
                        FindingKind::ConfigUnrecognised,
                        format!(
                            "{} model providers are in an unrecognised shape",
                            config.label
                        ),
                    )
                };
                findings.push(
                    Finding::new(
                        FindingCategory::Provider,
                        kind,
                        title,
                        format!(
                            "{}: {detail}. Its model providers are unknown, not zero.",
                            config.display
                        ),
                        Provenance::new(config.display.clone(), None),
                        None,
                    )
                    .about([config.agent.as_str()])
                    .targeting(FindingTarget::File {
                        path: config.display.clone(),
                    }),
                );
                note_unknown(&mut unknown, config.agent.as_str());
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
    let mut out: Vec<Raw> = Vec::new();
    // One plaintext credential is one finding, even when several providers
    // name the same env var: the evidence is the same line of the same file.
    // A database row has no line, so its position in the list is part of the
    // key and distinct rows never collapse. Other line-less declarations keep
    // grouping by provider name and endpoint.
    type FlagKey = (
        String,
        Option<u32>,
        Option<(Option<usize>, String, Option<String>)>,
        String,
    );
    let mut flagged: Vec<FlagKey> = Vec::new();
    for (index, item) in raw.into_iter().enumerate() {
        if let Some(field) = &item.inline_secret {
            let source = item
                .secret_source
                .clone()
                .unwrap_or_else(|| item.decl.source.clone());
            let row = source.line.is_none().then(|| {
                let row_id = item.decl.from_database.then_some(index);
                (row_id, item.decl.name.clone(), item.decl.endpoint.clone())
            });
            let key = (source.file.clone(), source.line, row, field.clone());
            if !flagged.contains(&key) {
                flagged.push(key);
                findings.push(
                    Finding::new(
                        FindingCategory::Provider,
                        FindingKind::SecretInPlaintext,
                        format!("{} holds a plaintext credential", item.decl.name),
                        format!("{field} in {}.", source.file),
                        source.clone(),
                        Some(secrets::secret_remediation(
                            Some(&item.decl.agent),
                            &source.file,
                        )),
                    )
                    .about([item.decl.agent.clone()])
                    .targeting(FindingTarget::File {
                        path: source.path.clone().unwrap_or_else(|| source.file.clone()),
                    }),
                );
            }
        }
        if item.secret_only {
            continue;
        }
        let gptme_merge = item.gptme_merge;
        let id = item.provider_id.clone();
        let decl = item.decl;
        if let Some(existing) = out
            .iter_mut()
            .find(|d| same_declaration(d, &decl, id.as_deref()))
        {
            let gptme_merge = existing.gptme_merge;
            let existing = &mut existing.decl;
            // gptme reads its files in override order (config.local.toml,
            // config.toml, config.runtime.toml, then the credentials store),
            // so its first declaration wins the endpoint and its weakest
            // auth gives way to a stored or declared one. Every other reader
            // keeps the original merge rules: last endpoint wins and only
            // an unknown auth is replaced.
            existing.active = existing.active || decl.active;
            let replaces_auth = if gptme_merge {
                more_specific_auth(existing.auth, decl.auth)
            } else {
                existing.auth == ProviderAuth::Unknown && decl.auth != ProviderAuth::Unknown
            };
            if replaces_auth {
                existing.auth = decl.auth;
                existing.auth_ref = decl.auth_ref.clone();
            }
            if gptme_merge {
                if existing.endpoint.is_none() && decl.endpoint.is_some() {
                    existing.name = decl.name.clone();
                    existing.endpoint = decl.endpoint.clone();
                }
            } else if decl.endpoint.is_some() {
                existing.endpoint = decl.endpoint.clone();
            }
            for field in &decl.redacted {
                if !existing.redacted.contains(field) {
                    existing.redacted.push(field.clone());
                }
            }
        } else {
            out.push(Raw {
                inline_secret: None,
                provider_id: id,
                secret_only: false,
                secret_source: None,
                gptme_merge,
                decl,
            });
        }
    }
    // After merging, so the normalised form is the final declaration: every
    // field, redacted field and endpoint the row actually carries.
    let mut declarations: Vec<ProviderDeclaration> = out.into_iter().map(|r| r.decl).collect();
    for decl in &mut declarations {
        decl.normalised = Some(normalised_declaration(decl));
    }
    declarations
}

/// Whether `candidate` says more about auth than `existing`: an unknown auth,
/// or a local endpoint assumed to need none, gives way to a declared one (a
/// stored key in `credentials.toml`, an env var, a sign-in).
fn more_specific_auth(existing: ProviderAuth, candidate: ProviderAuth) -> bool {
    let weak = |auth: ProviderAuth| matches!(auth, ProviderAuth::Unknown | ProviderAuth::None);
    weak(existing) && !weak(candidate)
}

/// Whether two declarations describe the same provider for one agent: the
/// same endpoint and name, or the same declared id across the agent's files
/// (a gptme selection or `credentials.toml` entry naming a provider declared
/// in the sibling config file, including a `config.local.toml` override of
/// its `base_url`).
fn same_declaration(existing: &Raw, decl: &ProviderDeclaration, id: Option<&str>) -> bool {
    if existing.decl.agent != decl.agent {
        return false;
    }
    if group_key(&existing.decl) == group_key(decl)
        && existing.decl.name.to_lowercase() == decl.name.to_lowercase()
    {
        return true;
    }
    matches!(
        (existing.provider_id.as_deref(), id),
        (Some(a), Some(b)) if a.to_lowercase() == b.to_lowercase()
    )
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
