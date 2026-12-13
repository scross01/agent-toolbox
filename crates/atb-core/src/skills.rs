//! Skills scanning.
//!
//! A skill is a directory with a `SKILL.md`. Sharing happens three ways at once —
//! a shared directory (`.agents/skills`), symlinks into it, and independent
//! copies — so identity is the pair (name, resolved real path). Same content at
//! the same real path is *shared*, never duplicated.

use crate::model::{
    BuiltInSkill, CopyPlace, Finding, FindingCategory, FindingKind, FindingTarget, InstallCheck,
    Probe, ProbeResult, Provenance, Skill, SkillCopy, SkillState,
};
use crate::paths;
use crate::registry;
use crate::secrets;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

mod frontmatter;
mod hash;
pub mod manifest;
mod toggles;
pub mod verify;

pub use manifest::read as read_manifest;
pub use manifest::SkillManifest;
pub use verify::{verify, verify_all, InstallVerification, VerifyState};

use self::frontmatter::{hex, parse_frontmatter, place_of, shell_quote};
use self::toggles::{
    builtin_disabled, copy_disabled, read_codex_skill_config, read_disabled, read_json_names,
    read_skill_overrides, read_vibe_filters, skill_disabled, ToggleRead, ToggleSet,
};

pub struct SkillsReadout {
    pub skills: Vec<Skill>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
}

pub struct BuiltInReadout {
    pub skills: Vec<BuiltInSkill>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
}

/// Read the skills each vendor ships with its agent.
///
/// Deliberately separate from `read_all`: a built-in is not an installed copy,
/// so it gets no state and no copy count, and never adds to the installed
/// totals. It is read so a skill the agent already carries is reported as such,
/// not taken for something the user installed, and so an interface can put it
/// beside the installs it belongs with. Each directory is flat, one folder per
/// skill, and a child without a readable `SKILL.md` is not a skill.
pub fn read_builtin() -> BuiltInReadout {
    let mut out = BuiltInReadout {
        skills: Vec::new(),
        findings: Vec::new(),
        probes: Vec::new(),
    };
    // A vendor's own settings file switches its built-ins off, and it is the
    // file the installed reader reads. Its findings are left to that reader: one
    // unreadable settings file is one finding per scan, not two.
    let toggles = read_toggles(&mut Vec::new());
    for source in registry::BUILTIN_SKILL_SOURCES
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(dir) = crate::platform::resolve(&source.path) else {
            continue;
        };
        let display = paths::display(&dir);
        if !paths::exists(&dir) {
            out.probes.push(Probe {
                path: display,
                label: source.label.to_string(),
                result: ProbeResult::Absent,
                detail: None,
            });
            continue;
        }
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) => {
                out.probes.push(Probe {
                    path: display.clone(),
                    label: source.label.to_string(),
                    result: ProbeResult::Unreadable,
                    detail: Some(err.to_string()),
                });
                out.findings.push(
                    Finding::new(
                        FindingCategory::Skill,
                        FindingKind::ConfigUnreadable,
                        format!("{} built-in skills cannot be read", source.label),
                        format!("{display}: {err}. Its bundled skills are unknown, not none."),
                        Provenance::new(display, None),
                        None,
                    )
                    .about(source.owners.iter().copied()),
                );
                continue;
            }
        };
        out.probes.push(Probe {
            path: display,
            label: source.label.to_string(),
            result: ProbeResult::Found,
            detail: None,
        });
        let Some(agent) = source.owners.first() else {
            continue;
        };
        let mut children: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        children.sort();
        for path in children {
            if !path.is_dir() {
                continue;
            }
            let Ok(text) = fs::read_to_string(path.join("SKILL.md")) else {
                continue;
            };
            let dir = paths::display(&path);
            let dir_name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let front = parse_frontmatter(&text, &dir_name);
            out.skills.push(BuiltInSkill {
                name: front.name.clone(),
                description: front.description,
                agent: agent.to_string(),
                dir: dir.clone(),
                disabled: builtin_disabled(&toggles, agent, &front.name, &dir),
                bytes: text.len() as u64,
                lines: text.lines().count() as u64,
            });
        }
    }
    out.skills
        .sort_by(|a, b| a.agent.cmp(&b.agent).then_with(|| a.name.cmp(&b.name)));
    out
}

struct Acc {
    description: Option<String>,
    copies: Vec<SkillCopy>,
    bytes: u64,
    lines: u64,
}

/// Whether a copy may be removed from where it sits. Scope is `$HOME`; scope of
/// ownership is the agent's own configuration or the shared hub. Another app's
/// data directory or a checkout is read here, never deleted, and a link is
/// removable because removing it touches the link and not what it points at.
fn removable_copy(
    raw: &Path,
    resolved: &Path,
    place: Option<CopyPlace>,
    symlink: bool,
    home: &Path,
    home_real: &Path,
) -> bool {
    // macOS keeps `/tmp` as a link to `/private/tmp`, so a canonical path can
    // disagree with the home directory as the user writes it. Both forms are
    // inside the user's home for this decision.
    let inside = |path: &Path| path.starts_with(home) || path.starts_with(home_real);
    if !inside(raw) {
        return false;
    }
    if symlink {
        return true;
    }
    matches!(place, Some(CopyPlace::Hub | CopyPlace::Config)) && inside(resolved)
}

/// The per-app skill off-switches, read once. Both readers use the map: the
/// settings file that switches an installed copy off also switches off a skill
/// the vendor ships, so a built-in needs the same answer.
fn read_toggles(findings: &mut Vec<Finding>) -> BTreeMap<&'static str, ToggleSet> {
    // Settings files that switch a skill off for one app. An entry in that file
    // leaves the skill installed: only that app skips it, so the skill is marked
    // rather than dropped from the inventory. An app can name a shared skill it
    // does not own, so the setting follows the app, not the copy.
    let mut toggles: BTreeMap<&'static str, ToggleSet> = BTreeMap::new();
    for source in registry::SKILL_TOGGLE_SOURCES
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        // A missing settings file is not a source with unknown contents: the app
        // simply has no skill switched off. Anything it does report lands on the
        // copy, so this file gets no probe of its own — one path, one row in the
        // file list.
        if !paths::exists(&path) {
            continue;
        }
        let display = paths::display(&path);
        let raw = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                findings.push(
                    Finding::new(
                        FindingCategory::Skill,
                        FindingKind::ConfigUnreadable,
                        format!("{} skill settings cannot be read", source.label),
                        format!("{display}: {err}"),
                        Provenance::new(display, None),
                        None,
                    )
                    .about([source.agent]),
                );
                continue;
            }
        };
        let parsed = match source.format {
            registry::SkillToggleFormat::YamlNames => {
                read_disabled(&raw, source.key).map(ToggleRead::from_names)
            }
            registry::SkillToggleFormat::JsonNames => {
                read_json_names(&raw, source.key).map(ToggleRead::from_names)
            }
            registry::SkillToggleFormat::JsonSkillOverrides => {
                read_skill_overrides(&raw, source.key).map(ToggleRead::from_names)
            }
            registry::SkillToggleFormat::TomlSkillConfig => {
                read_codex_skill_config(&raw, source.key)
            }
            registry::SkillToggleFormat::TomlSkillFilters => read_vibe_filters(&path, &raw),
        };
        match parsed {
            Ok(entries) => {
                if entries.names.is_empty()
                    && entries.rules.is_empty()
                    && entries.allow.is_empty()
                    && entries.deny.is_empty()
                {
                    continue;
                }
                let set = toggles.entry(source.agent).or_insert_with(|| ToggleSet {
                    ignore_case: source.ignore_case,
                    ..ToggleSet::default()
                });
                set.names.extend(entries.names.into_iter().map(|name| {
                    if source.ignore_case {
                        name.to_lowercase()
                    } else {
                        name
                    }
                }));
                set.rules.extend(entries.rules);
                set.allow.extend(entries.allow);
                set.deny.extend(entries.deny);
            }
            Err(detail) => {
                findings.push(
                    Finding::new(
                        FindingCategory::Skill,
                        FindingKind::ConfigUnrecognised,
                        format!(
                            "{} skill settings are in a shape Agent Toolbox cannot read",
                            source.label
                        ),
                        format!("{display}: {detail}. Its disabled skills are unknown, not none."),
                        Provenance::new(display, None),
                        Some("Rewrite the entry in the shape its vendor documents.".into()),
                    )
                    .about([source.agent]),
                );
            }
        }
    }

    toggles
}

/// Read every skills source from one registry table (see `mcp::read_all`).
pub fn read_all(tables: &registry::Merged) -> SkillsReadout {
    let mut out = SkillsReadout {
        skills: Vec::new(),
        findings: Vec::new(),
        probes: Vec::new(),
    };
    let mut acc: BTreeMap<String, Acc> = BTreeMap::new();
    let home = paths::home();
    let home_real = fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    let installs = manifest::install_lock();
    // The one shared skills directory every agent is encouraged to link into.
    let shared_root = {
        let dir = paths::expand("~/.agents/skills");
        fs::canonicalize(&dir).unwrap_or(dir)
    };
    // Each owning agent's declared roots, canonicalised like a copy's real path
    // so the two compare directly. The registry is the only source of this list.
    let mut agent_roots: BTreeMap<&'static str, Vec<PathBuf>> = BTreeMap::new();
    for source in tables.skills() {
        for &owner in source.owners {
            if agent_roots.contains_key(owner) {
                continue;
            }
            let roots = registry::declared_roots_of(tables, owner, crate::platform::Os::current())
                .into_iter()
                .map(|raw| {
                    let path = paths::root(raw);
                    fs::canonicalize(&path).unwrap_or(path)
                })
                .collect();
            agent_roots.insert(owner, roots);
        }
    }

    let toggles = read_toggles(&mut out.findings);
    // One finding per real SKILL.md: a shared skill is reached through several
    // copies, and the same file must not be reported once per link.
    let mut secret_scanned: std::collections::HashSet<String> = std::collections::HashSet::new();

    for source in tables
        .skills()
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(dir) = crate::platform::resolve(&source.path) else {
            continue;
        };
        let display = paths::display(&dir);

        if !paths::exists(&dir) {
            out.probes.push(Probe {
                path: display,
                label: source.label.to_string(),
                result: ProbeResult::Absent,
                detail: None,
            });
            continue;
        }

        let paths = match skill_dirs(&dir, source.is_catalog()) {
            Ok(e) => e,
            Err(err) => {
                out.probes.push(Probe {
                    path: display.clone(),
                    label: source.label.to_string(),
                    result: ProbeResult::Unreadable,
                    detail: Some(err.to_string()),
                });
                out.findings.push(
                    Finding::new(
                        FindingCategory::Skill,
                        FindingKind::ConfigUnreadable,
                        format!("{} skills directory cannot be read", source.label),
                        format!("{display}: {err}"),
                        Provenance::new(display, None),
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

        for path in paths {
            // A vendor's shipped library sits inside a hidden `.system` folder
            // (Augure's CLI). It is read as built-in, never as an installed
            // copy: the user did not put it there and an update replaces it.
            if is_vendor_builtin(&path) {
                continue;
            }
            let meta = match fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(_) => continue,
            };
            let is_symlink = meta.file_type().is_symlink();

            let resolved = if is_symlink {
                match fs::canonicalize(&path) {
                    Ok(p) => p,
                    Err(_) => {
                        out.findings.push(
                            Finding::new(
                                FindingCategory::Skill,
                                FindingKind::BrokenSymlink,
                                format!("{} is a broken symlink", paths::display(&path)),
                                format!(
                                    "{} does not resolve to an existing directory.",
                                    paths::display(&path)
                                ),
                                Provenance::new(paths::display(&path), None),
                                Some(format!("rm {}", shell_quote(&path.display().to_string()))),
                            )
                            .about(source.owners.iter().copied())
                            .targeting(FindingTarget::SkillCopy {
                                path: paths::display(&path),
                            }),
                        );
                        // The link is still evidence. Report it as a copy with no
                        // content so the row can show the broken link itself.
                        let dir_name = path
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let target = fs::read_link(&path)
                            .map(|t| paths::display(&t))
                            .unwrap_or_default();
                        let mut agents: Vec<String> =
                            source.owners.iter().map(|s| s.to_string()).collect();
                        for reader in registry::shared_readers(source.path.raw) {
                            if !agents.iter().any(|a| a == reader) {
                                agents.push(reader.to_string());
                            }
                        }
                        acc.entry(dir_name)
                            .or_insert_with(|| Acc {
                                description: None,
                                copies: Vec::new(),
                                bytes: 0,
                                lines: 0,
                            })
                            .copies
                            .push(SkillCopy {
                                dir: paths::display(&path),
                                real_path: target,
                                hash: String::new(),
                                agents,
                                owners: source.owners.iter().map(|s| s.to_string()).collect(),
                                is_symlink: true,
                                place: None,
                                valid: false,
                                problem: Some("does not resolve".into()),
                                broken: true,
                                mismatch: false,
                                // Nothing can load a broken link; the setting
                                // would say nothing about its content.
                                disabled: false,
                                removable: removable_copy(
                                    &path, &path, None, true, &home, &home_real,
                                ),
                            });
                        continue;
                    }
                }
            } else {
                // Canonicalise both cases so `shared` compares like with like.
                fs::canonicalize(&path).unwrap_or_else(|_| path.clone())
            };

            if !resolved.is_dir() {
                continue;
            }
            let manifest = resolved.join("SKILL.md");
            let Ok(text) = fs::read_to_string(&manifest) else {
                continue;
            };

            let dir_name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let front = parse_frontmatter(&text, &dir_name);
            let hash = hex(&Sha256::digest(text.as_bytes()));
            let bytes = text.len() as u64;
            let lines = text.lines().count() as u64;

            if !front.valid {
                out.findings.push(
                    Finding::new(
                        FindingCategory::Skill,
                        FindingKind::InvalidFrontmatter,
                        format!("skill `{}` has invalid frontmatter", dir_name),
                        front
                            .problem
                            .clone()
                            .unwrap_or_else(|| "missing name or description".into()),
                        Provenance::new(paths::display(&manifest), Some(1)),
                        None,
                    )
                    .about(source.owners.iter().copied())
                    .targeting(FindingTarget::Skill {
                        name: dir_name.to_string(),
                    }),
                );
            } else if front.mismatch {
                out.findings.push(
                    Finding::new(
                        FindingCategory::Skill,
                        FindingKind::InvalidFrontmatter,
                        format!("skill `{}` name does not match its directory", dir_name),
                        format!(
                            "`{}` is declared in `{}`; clients load the skill and warn.",
                            front.name, dir_name
                        ),
                        Provenance::new(paths::display(&manifest), Some(1)),
                        None,
                    )
                    .about(source.owners.iter().copied())
                    .targeting(FindingTarget::Skill {
                        name: dir_name.to_string(),
                    }),
                );
            }

            let manifest_display = paths::display(&manifest);
            if secret_scanned.insert(manifest_display.clone()) {
                if let Some(finding) = secret_finding(&dir_name, &manifest_display, &text) {
                    out.findings
                        .push(finding.about(source.owners.iter().copied()));
                }
            }

            let mut agents: Vec<String> = source.owners.iter().map(|s| s.to_string()).collect();
            for reader in registry::shared_readers(source.path.raw) {
                if !agents.iter().any(|a| a == reader) {
                    agents.push(reader.to_string());
                }
            }
            let owner_roots: Vec<PathBuf> = source
                .owners
                .iter()
                .filter_map(|owner| agent_roots.get(owner))
                .flatten()
                .cloned()
                .collect();
            let place = place_of(&resolved, &shared_root, &owner_roots);
            let copy = SkillCopy {
                dir: paths::display(&path),
                place: Some(place),
                real_path: paths::display(&resolved),
                hash,
                agents,
                owners: source.owners.iter().map(|s| s.to_string()).collect(),
                is_symlink,
                valid: front.valid,
                problem: front.problem,
                broken: false,
                mismatch: front.mismatch,
                disabled: copy_disabled(
                    &toggles,
                    source.owners,
                    &front.name,
                    &paths::display(&resolved),
                ),
                removable: removable_copy(
                    &path,
                    &resolved,
                    Some(place),
                    is_symlink,
                    &home,
                    &home_real,
                ),
            };

            let acc_entry = acc.entry(front.name.clone()).or_insert_with(|| Acc {
                description: front.description.clone(),
                copies: Vec::new(),
                bytes,
                lines,
            });
            if acc_entry.description.is_none() {
                acc_entry.description = front.description;
            }
            acc_entry.copies.push(copy);
            acc_entry.bytes = acc_entry.bytes.max(bytes);
            acc_entry.lines = acc_entry.lines.max(lines);
        }
    }

    for (name, entry) in acc {
        let mut agents: Vec<String> = entry
            .copies
            .iter()
            .flat_map(|c| c.agents.iter().cloned())
            .collect();
        agents.sort();
        agents.dedup();

        let mut owners: Vec<String> = entry
            .copies
            .iter()
            .flat_map(|c| c.owners.iter().cloned())
            .collect();
        owners.sort();
        owners.dedup();

        // A broken link has no content to compare; it never makes a skill
        // duplicated or drifted.
        let mut real_paths: Vec<&str> = entry
            .copies
            .iter()
            .filter(|copy| !copy.broken)
            .map(|c| c.real_path.as_str())
            .collect();
        real_paths.sort();
        real_paths.dedup();

        let state = if real_paths.is_empty() {
            // Only broken links: no content, so nothing is shared or compared.
            SkillState::Single
        } else if real_paths.len() == 1 {
            if agents.len() > 1 {
                SkillState::Shared
            } else {
                SkillState::Single
            }
        } else {
            let hashes: BTreeMap<&str, &str> = entry
                .copies
                .iter()
                .filter(|copy| !copy.broken)
                .map(|c| (c.hash.as_str(), c.real_path.as_str()))
                .collect();
            if hashes.len() == 1 {
                SkillState::Duplicate
            } else {
                SkillState::Drift
            }
        };

        match state {
            SkillState::Drift => out.findings.push(
                Finding::new(
                    FindingCategory::Skill,
                    FindingKind::SkillDrift,
                    format!("skill `{name}` has diverged across agents"),
                    format!(
                        "{} distinct copies with different content: {}",
                        real_paths.len(),
                        real_paths.join(", ")
                    ),
                    Provenance::new(real_paths[0].to_string(), None),
                    None,
                )
                .about(owners.iter().cloned())
                .targeting(FindingTarget::Skill {
                    name: name.to_string(),
                }),
            ),
            SkillState::Duplicate => out.findings.push(
                Finding::new(
                    FindingCategory::Skill,
                    FindingKind::SkillDuplicate,
                    format!("skill `{name}` is duplicated"),
                    format!(
                        "{} identical copies that could share one: {}",
                        real_paths.len(),
                        real_paths.join(", ")
                    ),
                    Provenance::new(real_paths[0].to_string(), None),
                    None,
                )
                .about(owners.iter().cloned())
                .targeting(FindingTarget::Skill {
                    name: name.to_string(),
                }),
            ),
            _ => {}
        }

        // The setting belongs to the app, so an app that reaches this skill
        // through a shared copy counts as off when its settings name it.
        let mut disabled_in: Vec<String> = agents
            .iter()
            .filter(|agent| skill_disabled(&toggles, agent, &name, &entry.copies))
            .cloned()
            .collect();
        disabled_in.sort();
        disabled_in.dedup();

        // What the install record says, keyed by the installed name. The lock
        // is read once for the whole scan, and an unknown name stays absent.
        let installed_from = installs.get(&name).cloned();

        // What the record says about the files. The finding keeps its evidence:
        // only a hub folder that could be read and differed earns one.
        let install_check = installed_from
            .as_ref()
            .map(|source| check_install(source, &entry.copies));
        if install_check == Some(InstallCheck::Changed) {
            if let (Some(source), Some(dir)) = (&installed_from, installed_hub_dir(&entry.copies)) {
                out.findings
                    .push(changed_skill(&name, source, &dir).about(owners.iter().cloned()));
            }
        }

        out.skills.push(Skill {
            name,
            description: entry.description,
            state,
            copies: entry.copies,
            owners,
            disabled_in,
            installed_from,
            install_check,
            agents,
            bytes: entry.bytes,
            lines: entry.lines,
        });
    }

    out.skills.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The directory a global install wrote: the real copy in the shared hub.
fn installed_hub_dir(copies: &[SkillCopy]) -> Option<PathBuf> {
    copies
        .iter()
        .find(|copy| !copy.broken && !copy.is_symlink && copy.place == Some(CopyPlace::Hub))
        .map(|copy| paths::expand(&copy.real_path))
}

/// What the record lets this build say about the files. The installer hashes
/// the folder it wrote (the real directory in the shared hub); a link is not the
/// install and another agent's copy is a different one, so only that directory
/// is compared.
///
/// No `computedHash`, no hub copy, or a folder it cannot read is unverified —
/// never a match. A v3 lock holds only `skillFolderHash`, the source folder's
/// git tree hash, which names a tree upstream rather than these files.
fn check_install(source: &crate::model::InstallSource, copies: &[SkillCopy]) -> InstallCheck {
    let Some(expected) = &source.computed_hash else {
        return InstallCheck::Unverified;
    };
    let Some(dir) = installed_hub_dir(copies) else {
        return InstallCheck::Unverified;
    };
    match hash::folder_hash(&dir) {
        Ok(actual) if &actual == expected => InstallCheck::Match,
        Ok(_) => InstallCheck::Changed,
        Err(_) => InstallCheck::Unverified,
    }
}

/// One finding per skill that holds a plaintext credential: up to three
/// distinct fields named with their coarse type, the rest counted. Only
/// SKILL.md is scanned; bundled scripts would need a size cap and a binary
/// check first, so they are a documented limit rather than a silent gap.
fn secret_finding(name: &str, manifest: &str, text: &str) -> Option<Finding> {
    let hits = secrets::find_plaintext(text);
    if hits.is_empty() {
        return None;
    }
    let mut fields: Vec<(String, &'static str)> = Vec::new();
    for hit in &hits {
        if !fields.iter().any(|(field, _)| field == &hit.field) {
            fields.push((hit.field.clone(), hit.kind));
        }
    }
    let named: Vec<String> = fields
        .iter()
        .take(3)
        .map(|(field, kind)| format!("{field} ({kind})"))
        .collect();
    let more = fields.len().saturating_sub(3);
    let fields_text = if more > 0 {
        format!("{}, and {more} more", named.join(", "))
    } else {
        named.join(", ")
    };
    // The walk gave the line; the value is never searched for in the text.
    let line = hits.iter().map(|hit| hit.line).min().unwrap_or(1);
    Some(
        Finding::new(
            FindingCategory::Skill,
            FindingKind::SecretInPlaintext,
            format!("skill `{name}` holds a plaintext credential"),
            format!("Plaintext credential in {fields_text}."),
            Provenance::new(manifest, Some(line)),
            Some(secrets::secret_remediation(None, manifest)),
        )
        .targeting(FindingTarget::Skill {
            name: name.to_string(),
        }),
    )
}

/// The finding for a folder whose files no longer hash to the install record.
/// The detail says what changed, not how much: a hash mismatch has one cause.
fn changed_skill(name: &str, source: &crate::model::InstallSource, dir: &Path) -> Finding {
    Finding::new(
        FindingCategory::Skill,
        FindingKind::SkillChanged,
        format!("skill `{name}` no longer matches its install record"),
        format!(
            "The files in {} do not hash to the value recorded when it was installed from {}.",
            paths::display(dir),
            source.source
        ),
        Provenance::new(paths::display(dir), None),
        Some(format!(
            "Review the change, then reinstall with `npx skills add {}` if you did not make it.",
            source.source
        )),
    )
    .targeting(FindingTarget::Skill {
        name: name.to_string(),
    })
}

/// Find the skill copy stored at `path`, as the panel shows it. An exact match
/// wins, so a link and the file it points at stay two rows; a real directory
/// also matches by its resolved form, because a panel can hold a canonical path
/// while the scan reports the one the user writes (`/tmp` and `/private/tmp`).
pub fn copy_at(path: &str) -> Result<(Skill, SkillCopy), String> {
    let wanted = paths::expand(path);
    let readout = read_all(&registry::tables());

    for skill in &readout.skills {
        if let Some(index) = skill
            .copies
            .iter()
            .position(|copy| paths::expand(&copy.dir) == wanted)
        {
            return Ok((skill.clone(), skill.copies[index].clone()));
        }
    }

    // A link is never matched by its target here: the request named one row.
    let canonical = fs::canonicalize(&wanted).ok();
    for skill in &readout.skills {
        if let Some(index) = skill.copies.iter().position(|copy| {
            !copy.is_symlink
                && canonical.as_ref().is_some_and(|real| {
                    fs::canonicalize(paths::expand(&copy.dir)).is_ok_and(|dir| &dir == real)
                })
        }) {
            return Ok((skill.clone(), skill.copies[index].clone()));
        }
    }

    Err(format!("no skill copy at {}", paths::display(&wanted)))
}

/// Whether a path belongs to a vendor's shipped library. By convention that is
/// a hidden `.system` folder inside the agent's skills directory; the folders
/// themselves are declared as built-in sources, so the same skill is never both
/// installed and built in.
fn is_vendor_builtin(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str() == ".system")
}

/// How deep a catalog may nest categories. Augure Desktop groups skills under
/// one category, and a few under a second (`mlops/inference/<skill>`); the extra
/// levels leave headroom without letting a malformed tree walk forever.
const CATALOG_DEPTH: usize = 4;

/// The directories one source contributes. A flat source's children are the
/// skills. A catalog source groups them into category folders, so descend until
/// a directory carries a `SKILL.md`: that directory is one skill, and its own
/// resources are never searched for more. Symlinks are returned for the caller
/// to check and report, but a linked directory is never descended into, so a
/// catalog cannot escape its root.
fn skill_dirs(root: &Path, catalog: bool) -> std::io::Result<Vec<PathBuf>> {
    if !catalog {
        return Ok(fs::read_dir(root)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect());
    }

    let mut found = Vec::new();
    let mut pending = vec![(root.to_path_buf(), 0usize)];
    let mut at_root = true;
    while let Some((dir, level)) = pending.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if at_root => return Err(err),
            Err(_) => continue,
        };
        at_root = false;
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let symlink = meta.file_type().is_symlink();
            if !symlink && !meta.is_dir() {
                continue;
            }
            if path.join("SKILL.md").is_file() || symlink {
                found.push(path);
            } else if level < CATALOG_DEPTH {
                pending.push((path, level + 1));
            }
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_skill_body(dir: &Path, name: &str, body: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: test\n---\n{body}"),
        )
        .unwrap();
    }

    fn write_skill(dir: &Path, name: &str) {
        write_skill_body(dir, name, "");
    }

    /// A vendor's bundled skills are reported apart from the inventory: the
    /// row carries the agent that ships it and the directory it lives in, and
    /// the installed table does not gain a copy for it.
    #[test]
    fn a_builtin_source_reports_its_skills_without_a_copy() {
        let home = std::env::temp_dir().join(format!("atb-skills-builtin-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        write_skill(
            &home.join(".codex/skills/.system/skill-creator"),
            "skill-creator",
        );
        crate::paths::with_home(&home, || {
            let builtin = read_builtin();
            let row = builtin
                .skills
                .iter()
                .find(|skill| skill.name == "skill-creator")
                .expect("the bundled skill is reported");
            assert_eq!(row.agent, "codex");
            assert_eq!(row.dir, "~/.codex/skills/.system/skill-creator");

            // It is not in the installed inventory, and it has no copy there.
            let tables = registry::tables_in(&crate::config::dir());
            let installed = read_all(&tables);
            assert!(!installed
                .skills
                .iter()
                .any(|skill| skill.name == "skill-creator"));
        });
        let _ = fs::remove_dir_all(&home);
    }

    /// A catalog groups skills into category folders and must stop at a skill
    /// root, or an example skill under `references/` would be counted as
    /// installed. A hidden `.system` folder is still walked here; `read_all`
    /// then sets it aside as built-in.
    #[test]
    fn a_vendors_system_folder_is_builtin_not_installed() {
        let home = std::env::temp_dir().join(format!("atb-skills-system-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        write_skill(
            &home.join(".augure/skills/.system/review-agent"),
            "review-agent",
        );
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let installed = read_all(&tables);
            assert!(
                !installed
                    .skills
                    .iter()
                    .any(|skill| skill.name == "review-agent"),
                "a vendor system folder is not an installed copy"
            );

            let builtin = read_builtin();
            let row = builtin
                .skills
                .iter()
                .find(|skill| skill.name == "review-agent")
                .expect("the built-in is reported");
            assert_eq!(row.agent, "augure-cli");
            assert_eq!(row.dir, "~/.augure/skills/.system/review-agent");
        });
        let _ = fs::remove_dir_all(&home);
    }

    /// Augure's libraries are category folders, not one directory per skill.
    #[test]
    fn a_catalog_reads_category_folders_but_not_skill_resources() {
        let root = std::env::temp_dir().join(format!("atb-skills-catalog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        write_skill(&root.join("solo"), "solo");
        write_skill(&root.join("group").join("first"), "first");
        write_skill(&root.join(".system").join("builtin"), "builtin");
        write_skill(&root.join("mlops").join("inference").join("deep"), "deep");
        write_skill(
            &root
                .join("group")
                .join("first")
                .join("references")
                .join("example"),
            "example",
        );

        let names = |paths: Vec<PathBuf>| {
            paths
                .iter()
                .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(skill_dirs(&root, true).unwrap()),
            ["builtin", "first", "deep", "solo"]
        );

        let mut flat = names(skill_dirs(&root, false).unwrap());
        flat.sort();
        assert_eq!(flat, [".system", "group", "mlops", "solo"]);
        let _ = fs::remove_dir_all(&root);
    }

    /// Removable is a scope fact: inside `$HOME`, and either a link or a real
    /// directory in the agent's own config or the shared hub. A checkout or
    /// another app's data directory is outside it.
    #[test]
    fn a_copy_is_removable_only_inside_home_and_its_own_config() {
        let home = Path::new("/Users/tester");
        let hub = Path::new("/Users/tester/.agents/skills/find-skills");
        assert!(removable_copy(
            hub,
            hub,
            Some(CopyPlace::Hub),
            false,
            home,
            home
        ));

        let link = Path::new("/Users/tester/.claude/skills/find-skills");
        assert!(removable_copy(
            link,
            hub,
            Some(CopyPlace::Config),
            true,
            home,
            home
        ));

        let checkout = Path::new("/Users/tester/project/.claude/skills/find-skills");
        assert!(!removable_copy(
            checkout,
            checkout,
            Some(CopyPlace::Outside),
            false,
            home,
            home
        ));

        assert!(!removable_copy(
            Path::new("/tmp/checkout/skills/find-skills"),
            Path::new("/tmp/checkout/skills/find-skills"),
            Some(CopyPlace::Config),
            false,
            home,
            home
        ));

        // A canonical path under `/private/tmp` is still inside a home written
        // as `/tmp`, which is how macOS resolves the two.
        assert!(removable_copy(
            Path::new("/private/Users/tester/.agents/skills/find-skills"),
            Path::new("/private/Users/tester/.agents/skills/find-skills"),
            Some(CopyPlace::Hub),
            false,
            home,
            Path::new("/private/Users/tester")
        ));

        // A broken link is still a link: removing it touches only itself.
        let broken = Path::new("/Users/tester/.kilo/skills/handoff");
        assert!(removable_copy(broken, broken, None, true, home, home));
    }

    /// The compare runs on the real hub copy: a link points at it, and another
    /// agent's own directory is a different install of the same name.
    #[test]
    fn only_the_real_hub_copy_is_checked_against_the_record() {
        let copy = |dir: &str, place: CopyPlace, symlink: bool| SkillCopy {
            dir: dir.into(),
            real_path: dir.into(),
            hash: String::new(),
            agents: Vec::new(),
            owners: Vec::new(),
            is_symlink: symlink,
            place: Some(place),
            valid: true,
            problem: None,
            mismatch: false,
            disabled: false,
            broken: false,
            removable: true,
        };
        let copies = [
            copy("/home/u/.claude/skills/demo", CopyPlace::Config, false),
            copy("/home/u/.agents/skills/demo", CopyPlace::Hub, true),
            copy("/home/u/.agents/skills/demo", CopyPlace::Hub, false),
        ];
        assert_eq!(
            installed_hub_dir(&copies),
            Some(paths::expand("/home/u/.agents/skills/demo"))
        );
        assert_eq!(installed_hub_dir(&copies[..2]), None);
    }

    /// A record with no comparable hash is unverified, never a silent match.
    /// A v3 lock's `skillFolderHash` is a git tree id of the source folder, so
    /// it cannot say anything about the files installed here.
    #[test]
    fn a_record_without_a_comparable_hash_is_unverified() {
        let dir = std::env::temp_dir().join(format!("atb-skills-check-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        write_skill(&dir, "checked");
        let raw = dir.to_string_lossy().to_string();
        let copies = [SkillCopy {
            dir: raw.clone(),
            real_path: raw,
            hash: String::new(),
            agents: Vec::new(),
            owners: Vec::new(),
            is_symlink: false,
            place: Some(CopyPlace::Hub),
            valid: true,
            problem: None,
            mismatch: false,
            disabled: false,
            broken: false,
            removable: true,
        }];
        let source = |hash: Option<String>| crate::model::InstallSource {
            source: "vercel-labs/skills".into(),
            commit: None,
            skill_path: None,
            computed_hash: hash,
            skill_folder_hash: None,
        };

        let expected = hash::folder_hash(&dir).unwrap();
        assert_eq!(
            check_install(&source(Some(expected.clone())), &copies),
            InstallCheck::Match
        );
        assert_eq!(
            check_install(&source(None), &copies),
            InstallCheck::Unverified
        );

        fs::write(dir.join("SKILL.md"), "different").unwrap();
        assert_eq!(
            check_install(&source(Some(expected)), &copies),
            InstallCheck::Changed
        );
        // A hash with no hub copy to check is unverified, not a match.
        assert_eq!(
            check_install(&source(Some("x".into())), &[]),
            InstallCheck::Unverified
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A changed folder is attention, not a blocker: the skill still works, but
    /// what it loads is no longer what was installed.
    #[test]
    fn a_changed_folder_is_an_attention_finding() {
        let source = crate::model::InstallSource {
            source: "vercel-labs/skills".into(),
            commit: None,
            skill_path: None,
            computed_hash: Some("abc".into()),
            skill_folder_hash: None,
        };
        let finding = changed_skill(
            "find-skills",
            &source,
            Path::new("/home/u/.agents/skills/find-skills"),
        );
        assert_eq!(finding.kind, FindingKind::SkillChanged);
        assert_eq!(finding.severity, crate::model::Severity::Attention);
        assert!(finding.title.contains("find-skills"), "{}", finding.title);
        assert!(finding.detail.contains("vercel-labs/skills"));
        assert_eq!(finding.evidence.file, "/home/u/.agents/skills/find-skills");
        assert!(finding
            .remediation
            .unwrap()
            .contains("npx skills add vercel-labs/skills"));
    }

    #[test]
    fn a_skill_with_a_literal_key_is_a_finding() {
        let home = std::env::temp_dir().join(format!("atb-skills-secret-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        write_skill_body(
            &home.join(".claude/skills/leaky"),
            "leaky",
            "API_KEY: sk-live-99887766\n\
             SECOND_TOKEN: ghp_abcdefghijklmnop\n\
             THIRD_SECRET: hunter2hunter2\n\
             FOURTH_PASSWORD: correct-horse-battery\n",
        );
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let secrets: Vec<&Finding> = out
                .findings
                .iter()
                .filter(|f| f.kind == FindingKind::SecretInPlaintext)
                .collect();
            assert_eq!(secrets.len(), 1, "one finding per skill, not per field");
            let finding = secrets[0];
            assert_eq!(finding.category, FindingCategory::Skill);
            assert!(finding.detail.contains("API_KEY"), "{}", finding.detail);
            assert!(finding.detail.contains("and 1 more"), "{}", finding.detail);
            assert!(!finding.detail.contains("correct-horse-battery"));
            assert!(
                finding
                    .evidence
                    .file
                    .ends_with(".claude/skills/leaky/SKILL.md"),
                "the evidence is the manifest: {}",
                finding.evidence.file
            );
            assert!(
                matches!(finding.target, Some(FindingTarget::Skill { ref name }) if name == "leaky")
            );
        });
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_skill_with_a_reference_is_not() {
        let home = std::env::temp_dir().join(format!("atb-skills-ref-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        write_skill_body(
            &home.join(".claude/skills/clean"),
            "clean",
            "API_KEY: ${API_KEY}\nTOKEN: $GITHUB_TOKEN\nOTHER: {env:OTHER}\n",
        );
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            assert!(out
                .findings
                .iter()
                .all(|f| f.kind != FindingKind::SecretInPlaintext));
        });
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_skill_finding_names_no_value() {
        let home = std::env::temp_dir().join(format!("atb-skills-novalue-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        write_skill_body(
            &home.join(".claude/skills/quiet"),
            "quiet",
            "API_KEY: sk-live-99887766\n",
        );
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let json = serde_json::to_string(&out.findings).unwrap();
            assert!(!json.contains("sk-live-99887766"), "{json}");
        });
        let _ = fs::remove_dir_all(&home);
    }
}
