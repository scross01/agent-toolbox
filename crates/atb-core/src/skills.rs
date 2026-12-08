//! Skills scanning.
//!
//! A skill is a directory with a `SKILL.md`. Sharing happens three ways at once —
//! a shared directory (`.agents/skills`), symlinks into it, and independent
//! copies — so identity is the pair (name, resolved real path). Same content at
//! the same real path is *shared*, never duplicated.

use crate::model::{
    CopyPlace, Finding, FindingKind, Probe, ProbeResult, Provenance, Skill, SkillCopy, SkillState,
};
use crate::paths;
use crate::registry;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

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

    // Settings files that switch a skill off for one app. A name in that list
    // leaves the skill installed: only that app skips it, so the copy is marked
    // rather than dropped from the inventory.
    let mut disabled_names: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
    let mut disabled_paths: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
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
            registry::SkillToggleFormat::YamlNames => read_disabled(&raw, source.key),
            registry::SkillToggleFormat::TomlSkillConfig => {
                read_codex_skill_config(&raw, source.key)
            }
        };
        match parsed {
            Ok(entries) => {
                if !entries.is_empty() {
                    match source.format {
                        registry::SkillToggleFormat::YamlNames => {
                            disabled_names.insert(source.agent, entries);
                        }
                        registry::SkillToggleFormat::TomlSkillConfig => {
                            // Codex names the file, so both the directory and
                            // its `SKILL.md` match the copy the scan found.
                            let keys: BTreeSet<String> = entries
                                .iter()
                                .flat_map(|path| toggle_path_keys(path))
                                .collect();
                            disabled_paths.insert(source.agent, keys);
                        }
                    }
                }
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
                    &disabled_names,
                    &disabled_paths,
                    source.owners,
                    &front.name,
                    &paths::display(&manifest),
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

        let mut disabled_in: Vec<String> = entry
            .copies
            .iter()
            .filter(|copy| copy.disabled)
            .flat_map(|copy| copy.owners.iter().cloned())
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

/// The names an app's settings list as switched off. A missing key means the app
/// has no opinion; a key in another shape is an error, so an unreadable setting
/// is reported as unknown rather than as "everything is on".
fn read_disabled(raw: &str, key: &str) -> Result<BTreeSet<String>, String> {
    let value: serde_json::Value = serde_yaml_ng::from_str(raw).map_err(|e| e.to_string())?;
    let mut current = &value;
    for part in key.split('.') {
        match current.get(part) {
            Some(next) => current = next,
            None => return Ok(BTreeSet::new()),
        }
    }
    let wrong = || format!("`{key}` is present but not a list of skill names");
    match current {
        serde_json::Value::Null => Ok(BTreeSet::new()),
        serde_json::Value::Array(items) => {
            let mut names = BTreeSet::new();
            for item in items {
                let Some(name) = item.as_str() else {
                    return Err(wrong());
                };
                names.insert(name.to_string());
            }
            Ok(names)
        }
        _ => Err(wrong()),
    }
}

/// Codex names a skill by the path of its `SKILL.md`; a directory path works too.
/// Both spellings are kept, resolved and displayed the way a copy's provenance
/// is, so the comparison is with the copy the scan actually found.
fn toggle_path_keys(raw: &str) -> Vec<String> {
    let expanded = paths::expand(raw);
    let resolved = fs::canonicalize(&expanded).unwrap_or(expanded);
    let dir = if resolved.file_name().is_some_and(|name| name == "SKILL.md") {
        resolved.parent().map(Path::to_path_buf).unwrap_or(resolved)
    } else {
        resolved
    };
    let mut keys = vec![paths::display(&dir)];
    let manifest = paths::display(&dir.join("SKILL.md"));
    if !keys.contains(&manifest) {
        keys.push(manifest);
    }
    keys
}

/// Codex's `[[skills.config]]`: each table names a skill by path and switches it
/// off unless `enabled` is true or absent. A table without a path, or the key in
/// another shape, is unknown rather than "nothing is switched off".
fn read_codex_skill_config(raw: &str, key: &str) -> Result<BTreeSet<String>, String> {
    let doc: toml_edit::DocumentMut = raw
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    let (head, tail) = key.split_once('.').unwrap_or((key, ""));
    let Some(top) = doc.get(head) else {
        return Ok(BTreeSet::new());
    };
    let wrong = || format!("`{key}` is present but not a list of skill settings");
    let Some(table) = top.as_table_like() else {
        return Err(wrong());
    };
    let Some(item) = table.get(tail) else {
        return Ok(BTreeSet::new());
    };
    let Some(entries) = item.as_array_of_tables() else {
        return Err(wrong());
    };

    let mut disabled = BTreeSet::new();
    for entry in entries.iter() {
        let Some(path) = entry.get("path").and_then(|item| item.as_str()) else {
            return Err(format!("an entry in `{key}` has no `path`"));
        };
        let enabled = entry
            .get("enabled")
            .and_then(|item| item.as_bool())
            .unwrap_or(true);
        if !enabled {
            disabled.insert(path.to_string());
        }
    }
    Ok(disabled)
}

/// A copy is off only when its own app lists it: Augure by name, Codex by the
/// path of the `SKILL.md`. Another agent's copy of the same skill stays on,
/// because the setting lives in the owning app.
fn copy_disabled(
    names: &BTreeMap<&'static str, BTreeSet<String>>,
    paths_by_agent: &BTreeMap<&'static str, BTreeSet<String>>,
    owners: &[&str],
    name: &str,
    manifest: &str,
) -> bool {
    owners.iter().any(|owner| {
        names.get(owner).is_some_and(|set| set.contains(name))
            || paths_by_agent
                .get(owner)
                .is_some_and(|set| set.contains(manifest))
    })
}

/// Where a copy's resolved directory sits: in the shared hub, inside one of the
/// owning agent's declared roots, or anywhere else. The one rule the copy stamp
/// reads, so the interface cannot derive a different answer from a different
/// source.
fn place_of(resolved: &Path, shared_root: &Path, owner_roots: &[PathBuf]) -> CopyPlace {
    if resolved.starts_with(shared_root) {
        CopyPlace::Hub
    } else if owner_roots.iter().any(|root| resolved.starts_with(root)) {
        CopyPlace::Config
    } else {
        CopyPlace::Outside
    }
}

/// What a SKILL.md's frontmatter says, and whether it is usable as written.
struct Frontmatter {
    name: String,
    description: Option<String>,
    /// A description is present, so clients load the skill.
    valid: bool,
    /// `name` disagrees with the directory. The spec forbids it, but clients
    /// load the skill and warn, so it is not an invalid copy.
    mismatch: bool,
    problem: Option<String>,
}

fn parse_frontmatter(text: &str, dir_name: &str) -> Frontmatter {
    let mut name = dir_name.to_string();
    let mut description = None;
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text);

    if !trimmed.starts_with("---") {
        return Frontmatter {
            name,
            description,
            valid: false,
            mismatch: false,
            problem: Some("no frontmatter block".into()),
        };
    }
    let rest = &trimmed[3..];
    let Some(end) = rest.find("\n---") else {
        return Frontmatter {
            name,
            description,
            valid: false,
            mismatch: false,
            problem: Some("unterminated frontmatter".into()),
        };
    };
    let block = &rest[..end];

    for line in block.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches('"').trim_matches('\'').trim();
        match key.trim() {
            "name" if !value.is_empty() => name = value.to_string(),
            "description" if !value.is_empty() => description = Some(value.to_string()),
            _ => {}
        }
    }

    let mismatch = name != dir_name;
    let valid = description.is_some();
    let problem = if !valid {
        Some("missing description".into())
    } else if mismatch {
        Some(format!(
            "name `{name}` does not match its directory `{dir_name}`"
        ))
    } else {
        None
    };
    Frontmatter {
        name,
        description,
        valid,
        mismatch,
        problem,
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn shell_quote(s: &str) -> String {
    if s.chars().all(|c| c.is_alphanumeric() || "/._-".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

pub fn manifest_path(real: &Path) -> std::path::PathBuf {
    real.join("SKILL.md")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_place_follows_its_owner_roots() {
        let hub = PathBuf::from("/home/u/.agents/skills");
        let roots = [PathBuf::from(
            "/home/u/Library/Application Support/CherryStudio",
        )];
        let place = |path: &str| place_of(Path::new(path), &hub, &roots);
        assert_eq!(place("/home/u/.agents/skills/demo"), CopyPlace::Hub);
        assert_eq!(
            place("/home/u/Library/Application Support/CherryStudio/Data/Skills/demo"),
            CopyPlace::Config
        );
        assert_eq!(place("/Users/someone/checkout/demo"), CopyPlace::Outside);
        // A sibling with a shared prefix is not inside the root.
        assert_eq!(
            place("/home/u/Library/Application Support/CherryStudioOther/demo"),
            CopyPlace::Outside
        );
    }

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

    /// Augure Desktop keeps the off-switch beside the skills, not in them:
    /// `skills.disabled` names the skills it skips, and a copy stays installed.
    #[test]
    fn a_toggle_list_names_the_disabled_skills() {
        let raw = "skills:\n  disabled:\n    - openhue\n    - codex\n";
        let names = read_disabled(raw, "skills.disabled").expect("a list of names");
        assert_eq!(
            names.iter().map(String::as_str).collect::<Vec<_>>(),
            ["codex", "openhue"]
        );

        // No key, or an empty one, means the app has no opinion.
        assert!(read_disabled("model: {}\n", "skills.disabled")
            .unwrap()
            .is_empty());
        assert!(read_disabled("skills:\n  disabled:\n", "skills.disabled")
            .unwrap()
            .is_empty());

        // A present key of another shape is unknown, not "all on".
        assert!(read_disabled("skills:\n  disabled: true\n", "skills.disabled").is_err());
    }

    /// The setting belongs to the app that owns the copy: another agent's copy
    /// of the same name is not switched off by it.
    #[test]
    fn only_the_owning_apps_copy_is_disabled() {
        let mut names: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
        names.insert("augure-desktop", BTreeSet::from(["openhue".to_string()]));
        let none = BTreeMap::new();
        assert!(copy_disabled(
            &names,
            &none,
            &["augure-desktop"],
            "openhue",
            ""
        ));
        assert!(!copy_disabled(&names, &none, &["claude"], "openhue", ""));
        assert!(!copy_disabled(
            &names,
            &none,
            &["augure-desktop"],
            "other",
            ""
        ));
    }

    /// Codex switches a skill off by the path of its `SKILL.md`, so the match is
    /// against the copy's own manifest, not a name two agents could share.
    #[test]
    fn a_codex_switch_off_is_keyed_by_path() {
        let raw = r#"
[[skills.config]]
path = "/Users/u/.codex/skills/demo/SKILL.md"
enabled = false

[[skills.config]]
path = "/Users/u/.agents/skills/other/SKILL.md"
enabled = true

[[skills.config]]
path = "/Users/u/.codex/skills/implied/SKILL.md"
"#;
        let paths = read_codex_skill_config(raw, "skills.config").expect("array of tables");
        assert_eq!(
            paths.iter().map(String::as_str).collect::<Vec<_>>(),
            ["/Users/u/.codex/skills/demo/SKILL.md"],
            "only `enabled = false` switches a skill off; a path-only table stays on"
        );

        // No key is no opinion; a key in another shape, or an entry with no
        // path, is unknown rather than "nothing switched off".
        assert!(read_codex_skill_config("model = \"x\"\n", "skills.config")
            .unwrap()
            .is_empty());
        assert!(read_codex_skill_config("skills = \"x\"\n", "skills.config").is_err());
        assert!(
            read_codex_skill_config("[[skills.config]]\nenabled = false\n", "skills.config")
                .is_err()
        );

        let mut by_path: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
        by_path.insert(
            "codex",
            BTreeSet::from(["~/.codex/skills/demo/SKILL.md".to_string()]),
        );
        let none = BTreeMap::new();
        assert!(copy_disabled(
            &none,
            &by_path,
            &["codex"],
            "demo",
            "~/.codex/skills/demo/SKILL.md"
        ));
        assert!(!copy_disabled(
            &none,
            &by_path,
            &["codex"],
            "demo",
            "~/.agents/skills/demo/SKILL.md"
        ));
    }

    #[test]
    fn frontmatter_is_parsed() {
        let text = "---\nname: demo\ndescription: \"Does a thing\"\n---\n\nbody\n";
        let front = parse_frontmatter(text, "demo");
        assert_eq!(front.name, "demo");
        assert_eq!(front.description.as_deref(), Some("Does a thing"));
        assert!(front.valid, "{:?}", front.problem);
        assert!(!front.mismatch);
        assert!(front.problem.is_none());
    }

    #[test]
    fn name_mismatch_loads_with_a_marker() {
        let text = "---\nname: other\ndescription: x\n---\n";
        let front = parse_frontmatter(text, "demo");
        // Clients load a mismatched name with a warning, so the copy stays valid.
        assert!(front.valid);
        assert!(front.mismatch);
        assert!(front.problem.unwrap().contains("does not match"));
    }

    #[test]
    fn missing_description_is_invalid() {
        let front = parse_frontmatter("---\nname: demo\n---\n", "demo");
        assert!(!front.valid);
        assert!(!front.mismatch);
        assert_eq!(front.problem.as_deref(), Some("missing description"));
    }

    #[test]
    fn missing_frontmatter_is_invalid() {
        let front = parse_frontmatter("# just markdown\n", "demo");
        assert!(!front.valid);
        assert!(!front.mismatch);
    }
}
