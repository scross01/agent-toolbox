//! Skills scanning.
//!
//! A skill is a directory with a `SKILL.md`. Sharing happens three ways at once —
//! a shared directory (`.agents/skills`), symlinks into it, and independent
//! copies — so identity is the pair (name, resolved real path). Same content at
//! the same real path is *shared*, never duplicated.

use crate::model::{
    Finding, FindingKind, Probe, ProbeResult, Provenance, Skill, SkillCopy, SkillState,
};
use crate::paths;
use crate::registry;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

mod frontmatter;
mod toggles;

use self::frontmatter::{hex, parse_frontmatter, place_of, shell_quote};
use self::toggles::{
    copy_disabled, read_codex_skill_config, read_disabled, read_json_names, read_skill_overrides,
    read_vibe_filters, skill_disabled, ToggleRead, ToggleSet,
};

pub struct SkillsReadout {
    pub skills: Vec<Skill>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
}

struct Acc {
    description: Option<String>,
    copies: Vec<SkillCopy>,
    bytes: u64,
    lines: u64,
}

pub fn read_all() -> SkillsReadout {
    let mut out = SkillsReadout {
        skills: Vec::new(),
        findings: Vec::new(),
        probes: Vec::new(),
    };
    let mut acc: BTreeMap<String, Acc> = BTreeMap::new();
    // The one shared skills directory every agent is encouraged to link into.
    let shared_root = {
        let dir = paths::expand("~/.agents/skills");
        fs::canonicalize(&dir).unwrap_or(dir)
    };
    // Each owning agent's declared roots, canonicalised like a copy's real path
    // so the two compare directly. The registry is the only source of this list.
    let mut agent_roots: BTreeMap<&'static str, Vec<PathBuf>> = BTreeMap::new();
    for source in registry::SKILL_SOURCES {
        for &owner in source.owners {
            if agent_roots.contains_key(owner) {
                continue;
            }
            let roots = registry::declared_roots(owner)
                .into_iter()
                .map(|raw| {
                    let path = paths::root(raw);
                    fs::canonicalize(&path).unwrap_or(path)
                })
                .collect();
            agent_roots.insert(owner, roots);
        }
    }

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
                out.findings.push(
                    Finding::new(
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
                out.findings.push(
                    Finding::new(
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

    for source in registry::SKILL_SOURCES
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
                                FindingKind::BrokenSymlink,
                                format!("{} is a broken symlink", paths::display(&path)),
                                format!(
                                    "{} does not resolve to an existing directory.",
                                    paths::display(&path)
                                ),
                                Provenance::new(paths::display(&path), None),
                                Some(format!("rm {}", shell_quote(&path.display().to_string()))),
                            )
                            .about(source.owners.iter().copied()),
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
                        FindingKind::InvalidFrontmatter,
                        format!("skill `{}` has invalid frontmatter", dir_name),
                        front
                            .problem
                            .clone()
                            .unwrap_or_else(|| "missing name or description".into()),
                        Provenance::new(paths::display(&manifest), Some(1)),
                        None,
                    )
                    .about(source.owners.iter().copied()),
                );
            } else if front.mismatch {
                out.findings.push(
                    Finding::new(
                        FindingKind::InvalidFrontmatter,
                        format!("skill `{}` name does not match its directory", dir_name),
                        format!(
                            "`{}` is declared in `{}`; clients load the skill and warn.",
                            front.name, dir_name
                        ),
                        Provenance::new(paths::display(&manifest), Some(1)),
                        None,
                    )
                    .about(source.owners.iter().copied()),
                );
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
                .about(owners.iter().cloned()),
            ),
            SkillState::Duplicate => out.findings.push(
                Finding::new(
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
                .about(owners.iter().cloned()),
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

        out.skills.push(Skill {
            name,
            description: entry.description,
            state,
            copies: entry.copies,
            owners,
            disabled_in,
            agents,
            bytes: entry.bytes,
            lines: entry.lines,
        });
    }

    out.skills.sort_by(|a, b| a.name.cmp(&b.name));
    out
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

    fn write_skill(dir: &Path, name: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: test\n---\n"),
        )
        .unwrap();
    }

    /// Augure's libraries are category folders, not one directory per skill;
    /// its built-ins sit under a hidden `.system`. A catalog walk must find both
    /// and must stop at a skill root, or an example skill under `references/`
    /// would be counted as installed.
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
}
