//! Skills scanning.
//!
//! A skill is a directory with a `SKILL.md`. Sharing happens three ways at once —
//! a shared directory (`.agents/skills`), symlinks into it, and independent
//! copies — so identity is the pair (name, resolved real path). Same content at
//! the same real path is *shared*, never duplicated.

use crate::jsonc;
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

/// What one settings file says: the names it switches off, Codex's ordered
/// rules (which name a skill or a path), and Vibe's pattern lists.
#[derive(Default)]
struct ToggleRead {
    names: BTreeSet<String>,
    rules: Vec<ToggleRule>,
    allow: Vec<Pattern>,
    deny: Vec<Pattern>,
}

/// One Mistral Vibe skill filter: an exact name, a glob (`*`, `?`, `[...]`), or
/// a `re:` regex. Vibe matches the filter against the skill's name.
enum Pattern {
    Exact(String),
    Glob(String),
    Regex(regex::Regex),
}

impl Pattern {
    fn parse(raw: &str) -> Result<Pattern, String> {
        if let Some(body) = raw.strip_prefix("re:") {
            return regex::Regex::new(body)
                .map(Pattern::Regex)
                .map_err(|e| format!("`{raw}` is not a valid regex: {e}"));
        }
        if raw.contains(['*', '?', '[']) {
            return Ok(Pattern::Glob(raw.to_string()));
        }
        Ok(Pattern::Exact(raw.to_string()))
    }

    fn matches(&self, name: &str) -> bool {
        match self {
            Pattern::Exact(want) => want == name,
            Pattern::Glob(glob) => glob_match(glob, name),
            Pattern::Regex(re) => re.is_match(name),
        }
    }
}

fn glob_match(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    glob_here(&pattern, &name)
}

fn glob_here(pattern: &[char], name: &[char]) -> bool {
    let Some(&first) = pattern.first() else {
        return name.is_empty();
    };
    match first {
        '*' => (0..=name.len()).any(|i| glob_here(&pattern[1..], &name[i..])),
        '?' => !name.is_empty() && glob_here(&pattern[1..], &name[1..]),
        '[' => {
            if name.is_empty() {
                return false;
            }
            let Some((matched, used)) = class_match(pattern, name[0]) else {
                // An unterminated class is a literal `[`.
                return name[0] == '[' && glob_here(&pattern[1..], &name[1..]);
            };
            matched && glob_here(&pattern[used..], &name[1..])
        }
        other => name.first() == Some(&other) && glob_here(&pattern[1..], &name[1..]),
    }
}

/// A `[...]` class at the start of `pattern`: does `c` match it, and how many
/// characters does the class use? `None` means the class never closes.
fn class_match(pattern: &[char], c: char) -> Option<(bool, usize)> {
    let close = pattern.iter().position(|&ch| ch == ']')?;
    if close == 1 {
        return Some((false, close + 1));
    }
    let mut negated = false;
    let mut i = 1;
    if pattern[1] == '!' || pattern[1] == '^' {
        negated = true;
        i = 2;
    }
    let mut hit = false;
    while i < close {
        if i + 2 < close && pattern[i + 1] == '-' {
            if pattern[i] <= c && c <= pattern[i + 2] {
                hit = true;
            }
            i += 3;
        } else {
            if c == pattern[i] {
                hit = true;
            }
            i += 1;
        }
    }
    Some((hit != negated, close + 1))
}

impl ToggleRead {
    fn from_names(names: BTreeSet<String>) -> Self {
        Self {
            names,
            ..Self::default()
        }
    }
}

/// One Codex `[[skills.config]]` table. The app applies the tables in order, so
/// the last one that matches a skill decides whether it is on or off.
struct ToggleRule {
    name: Option<String>,
    /// The copy directory the table names, canonicalised like a copy's
    /// provenance.
    path: Option<String>,
    enabled: bool,
}

impl ToggleRule {
    fn matches(&self, name: &str, dirs: &[&str]) -> bool {
        self.name.as_deref() == Some(name)
            || self
                .path
                .as_deref()
                .is_some_and(|path| dirs.contains(&path))
    }
}

/// One agent's off-switches: names, matched as written or in any letter case
/// where the app does that, ordered rules (Codex), and pattern lists (Vibe).
#[derive(Default)]
struct ToggleSet {
    names: BTreeSet<String>,
    rules: Vec<ToggleRule>,
    allow: Vec<Pattern>,
    deny: Vec<Pattern>,
    ignore_case: bool,
}

impl ToggleSet {
    fn names(&self, name: &str) -> bool {
        self.names.contains(name) || (self.ignore_case && self.names.contains(&name.to_lowercase()))
    }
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

/// The names an app's settings list as switched off. A missing key means the app
/// has no opinion; a key in another shape is an error, so an unreadable setting
/// is reported as unknown rather than as "everything is on".
fn read_disabled(raw: &str, key: &str) -> Result<BTreeSet<String>, String> {
    let value: serde_json::Value = serde_yaml_ng::from_str(raw).map_err(|e| e.to_string())?;
    names_from_value(jsonc::dotted_get(&value, key)?, key)
}

/// The names a JSON settings file lists as switched off. A missing key is no
/// opinion; a key in another shape is unknown, so an unreadable setting is
/// reported as unknown rather than as "everything is on".
fn read_json_names(raw: &str, key: &str) -> Result<BTreeSet<String>, String> {
    let value = jsonc::parse_jsonc(raw)?;
    names_from_value(jsonc::dotted_get(&value, key)?, key)
}

/// The names in the value a dotted key reached: null is "no opinion", a list is
/// the names, anything else is unknown.
fn names_from_value(
    value: Option<&serde_json::Value>,
    key: &str,
) -> Result<BTreeSet<String>, String> {
    let Some(value) = value else {
        return Ok(BTreeSet::new());
    };
    match value {
        serde_json::Value::Null => Ok(BTreeSet::new()),
        serde_json::Value::Array(items) => {
            let mut names = BTreeSet::new();
            for item in items {
                let Some(name) = item.as_str() else {
                    return Err(format!("`{key}` is present but not a list of skill names"));
                };
                names.insert(name.to_string());
            }
            Ok(names)
        }
        _ => Err(format!("`{key}` is present but not a list of skill names")),
    }
}

/// Claude Code's `skillOverrides` maps a skill name to a visibility word. Only
/// `off` removes the skill; `on`, `name-only` and `user-invocable-only` keep it
/// reachable. A word outside the documented set is unknown, not "on".
fn read_skill_overrides(raw: &str, key: &str) -> Result<BTreeSet<String>, String> {
    let value = jsonc::parse_jsonc(raw)?;
    let Some(root) = value.as_object() else {
        return Err(format!("`{key}` is not under a mapping"));
    };
    let Some(overrides) = root.get(key) else {
        return Ok(BTreeSet::new());
    };
    let Some(overrides) = overrides.as_object() else {
        return Err(format!(
            "`{key}` is present but not a mapping of skill names"
        ));
    };
    let mut off = BTreeSet::new();
    for (name, word) in overrides {
        let Some(word) = word.as_str() else {
            return Err(format!("`{key}.{name}` is not a visibility word"));
        };
        match word {
            "off" => {
                off.insert(name.clone());
            }
            "on" | "name-only" | "user-invocable-only" => {}
            other => {
                return Err(format!(
                    "`{key}.{name}` is `{other}`, which is not a known visibility word"
                ))
            }
        }
    }
    Ok(off)
}

/// Codex names a skill by its `SKILL.md` or by its directory. Both resolve to
/// the copy directory the scan reports, canonicalised and displayed the same
/// way.
fn toggle_dir(raw: &str) -> String {
    let expanded = paths::expand(raw);
    let resolved = fs::canonicalize(&expanded).unwrap_or(expanded);
    let dir = if resolved.file_name().is_some_and(|name| name == "SKILL.md") {
        resolved.parent().map(Path::to_path_buf).unwrap_or(resolved)
    } else {
        resolved
    };
    paths::display(&dir)
}

/// Vibe's two skill lists. A missing key stays apart from an empty list,
/// because an agent file that sets `enabled_skills = []` overrides a global
/// allow-list while a file that omits the key inherits it.
#[derive(Default)]
struct VibeLists {
    allow: Option<Vec<Pattern>>,
    deny: Option<Vec<Pattern>>,
}

impl VibeLists {
    fn into_toggle_read(self) -> ToggleRead {
        ToggleRead {
            allow: self.allow.unwrap_or_default(),
            deny: self.deny.unwrap_or_default(),
            ..ToggleRead::default()
        }
    }

    /// Each list the default agent's file sets replaces the global one; a list
    /// it omits is inherited.
    fn overridden_by(self, agent: VibeLists) -> ToggleRead {
        ToggleRead {
            allow: agent.allow.or(self.allow).unwrap_or_default(),
            deny: agent.deny.or(self.deny).unwrap_or_default(),
            ..ToggleRead::default()
        }
    }
}

/// Mistral Vibe keeps `disabled_skills` and `enabled_skills` as top-level TOML
/// arrays of filters. A non-empty `enabled_skills` is an allow-list; otherwise
/// `disabled_skills` is the deny-list. A key in another shape, or a filter that
/// is not a valid regex, is unknown rather than "nothing is switched off".
fn parse_vibe_lists(raw: &str) -> Result<VibeLists, String> {
    let doc: toml_edit::DocumentMut = raw
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    let mut lists = VibeLists::default();
    for (key, allow) in [("enabled_skills", true), ("disabled_skills", false)] {
        let Some(item) = doc.get(key) else {
            continue;
        };
        let Some(list) = item.as_array() else {
            return Err(format!(
                "`{key}` is present but not a list of skill patterns"
            ));
        };
        let mut patterns = Vec::new();
        for value in list.iter() {
            let Some(raw) = value.as_str() else {
                return Err(format!("`{key}` holds a pattern that is not a string"));
            };
            patterns.push(Pattern::parse(raw)?);
        }
        if allow {
            lists.allow = Some(patterns);
        } else {
            lists.deny = Some(patterns);
        }
    }
    Ok(lists)
}

/// `config.toml` names the agent Vibe runs when `--agent` is not passed. An
/// agent file ignores this key, as Vibe does.
fn parse_default_agent(raw: &str) -> Result<Option<String>, String> {
    let doc: toml_edit::DocumentMut = raw
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    match doc.get("default_agent") {
        Some(item) => match item.as_str() {
            Some(name) => Ok(Some(name.to_string())),
            None => Err("`default_agent` is present but not an agent name".into()),
        },
        None => Ok(None),
    }
}

/// Vibe also lets the agent it runs by default override both lists in
/// `~/.vibe/agents/<default_agent>.toml`. That file is read, key by key, so a
/// deny list there does not leave the skill looking on when it is off. Another
/// named agent's file is not read: it would switch the skill off for the app
/// when only that agent skips it.
fn read_vibe_filters(config_path: &Path, raw: &str) -> Result<ToggleRead, String> {
    let global = parse_vibe_lists(raw)?;
    let configured = parse_default_agent(raw)?;
    let name = configured.as_deref().unwrap_or("default");
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!(
            "`default_agent` names `{name}`, which is not an agent file name"
        ));
    }
    let agent_path = config_path
        .parent()
        .unwrap_or(Path::new("."))
        .join("agents")
        .join(format!("{name}.toml"));
    if !paths::exists(&agent_path) {
        return Ok(global.into_toggle_read());
    }
    let display = paths::display(&agent_path);
    let text = fs::read_to_string(&agent_path).map_err(|e| format!("{display}: {e}"))?;
    let agent = parse_vibe_lists(&text).map_err(|e| format!("{display}: {e}"))?;
    Ok(global.overridden_by(agent))
}

/// Codex's `[[skills.config]]`: each table names a skill by `name` or by the
/// path of its `SKILL.md` (a directory works too) and switches it off unless
/// `enabled` is true or absent. Tables are kept in order, because Codex applies
/// them in order and the last match wins. A table that names neither, or the
/// key in another shape, is unknown rather than "nothing is switched off".
fn read_codex_skill_config(raw: &str, key: &str) -> Result<ToggleRead, String> {
    let doc: toml_edit::DocumentMut = raw
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    let (head, tail) = key.split_once('.').unwrap_or((key, ""));
    let Some(top) = doc.get(head) else {
        return Ok(ToggleRead::default());
    };
    let wrong = || format!("`{key}` is present but not a list of skill settings");
    let Some(table) = top.as_table_like() else {
        return Err(wrong());
    };
    let Some(item) = table.get(tail) else {
        return Ok(ToggleRead::default());
    };
    let Some(entries) = item.as_array_of_tables() else {
        return Err(wrong());
    };

    let mut read = ToggleRead::default();
    for entry in entries.iter() {
        let path = entry.get("path").and_then(|item| item.as_str());
        let name = entry.get("name").and_then(|item| item.as_str());
        if path.is_none() && name.is_none() {
            return Err(format!("an entry in `{key}` has neither `name` nor `path`"));
        }
        let enabled = entry
            .get("enabled")
            .and_then(|item| item.as_bool())
            .unwrap_or(true);
        read.rules.push(ToggleRule {
            name: name.map(str::to_string),
            path: path.map(toggle_dir),
            enabled,
        });
    }
    Ok(read)
}

/// True when this agent's set switches the skill off. A non-empty allow-list is
/// the only setting that applies; then Codex's last matching rule; then the name
/// lists and deny patterns.
fn switches_off(set: &ToggleSet, name: &str, dirs: &[&str]) -> bool {
    if !set.allow.is_empty() {
        return !set.allow.iter().any(|pattern| pattern.matches(name));
    }
    if let Some(rule) = set.rules.iter().rev().find(|rule| rule.matches(name, dirs)) {
        return !rule.enabled;
    }
    set.names(name) || set.deny.iter().any(|pattern| pattern.matches(name))
}

/// The per-skill fact. The app need not own a copy, so a skill read from the
/// shared hub counts when the app's settings name it.
fn skill_disabled(
    toggles: &BTreeMap<&'static str, ToggleSet>,
    agent: &str,
    name: &str,
    copies: &[SkillCopy],
) -> bool {
    let dirs: Vec<&str> = copies
        .iter()
        .filter(|copy| !copy.broken)
        .map(|copy| copy.real_path.as_str())
        .collect();
    toggles
        .get(agent)
        .is_some_and(|set| switches_off(set, name, &dirs))
}

/// The copy stamp stays with the owning app: another agent's copy of the same
/// skill is not switched off by this app. The per-agent fact is `disabled_in`
/// on the skill.
fn copy_disabled(
    toggles: &BTreeMap<&'static str, ToggleSet>,
    owners: &[&str],
    name: &str,
    real_path: &str,
) -> bool {
    owners.iter().any(|owner| {
        toggles
            .get(owner)
            .is_some_and(|set| switches_off(set, name, &[real_path]))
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
        // A parent that is not a mapping is unknown too, exactly as in JSON.
        assert!(read_disabled("skills: true\n", "skills.disabled").is_err());
    }

    /// The two readers share one walker, so identical content gives an
    /// identical answer whichever format holds it.
    #[test]
    fn yaml_and_json_agree_on_a_dotted_key() {
        let yaml = read_disabled(
            "skills:\n  disabled:\n    - a\n    - b\n",
            "skills.disabled",
        );
        let json = read_json_names(r#"{"skills": {"disabled": ["a", "b"]}}"#, "skills.disabled");
        assert_eq!(yaml.unwrap(), json.unwrap());
        assert!(read_disabled("skills: true\n", "skills.disabled").is_err());
        assert!(read_json_names(r#"{"skills": true}"#, "skills.disabled").is_err());
    }

    fn toggles_for(agent: &'static str, names: &[&str]) -> BTreeMap<&'static str, ToggleSet> {
        let mut toggles = BTreeMap::new();
        toggles.insert(
            agent,
            ToggleSet {
                names: names.iter().map(|name| name.to_string()).collect(),
                ..ToggleSet::default()
            },
        );
        toggles
    }

    fn test_copy(real_path: &str, agents: &[&str], owners: &[&str]) -> SkillCopy {
        SkillCopy {
            dir: real_path.to_string(),
            real_path: real_path.to_string(),
            hash: String::new(),
            agents: agents.iter().map(|s| s.to_string()).collect(),
            owners: owners.iter().map(|s| s.to_string()).collect(),
            is_symlink: false,
            place: None,
            valid: true,
            problem: None,
            broken: false,
            mismatch: false,
            disabled: false,
        }
    }

    /// The copy stamp belongs to the app that owns the copy: another agent's
    /// copy of the same name is not switched off by it.
    #[test]
    fn a_copy_is_off_when_its_own_app_names_it() {
        let toggles = toggles_for("augure-desktop", &["openhue"]);
        assert!(copy_disabled(
            &toggles,
            &["augure-desktop"],
            "openhue",
            "~/.augure-desktop/skills/openhue"
        ));
        assert!(!copy_disabled(
            &toggles,
            &["claude"],
            "openhue",
            "~/.claude/skills/openhue"
        ));
        assert!(!copy_disabled(
            &toggles,
            &["augure-desktop"],
            "other",
            "~/.augure-desktop/skills/openhue"
        ));
    }

    /// A shared skill is off for the app that names it, even when the app only
    /// reads it from the hub and owns no copy.
    #[test]
    fn a_shared_skill_is_off_for_the_reader_that_names_it() {
        let toggles = toggles_for("gemini", &["demo"]);
        let copies = [
            test_copy("~/.agents/skills/demo", &["gemini", "claude"], &[]),
            test_copy("~/.claude/skills/demo", &["claude"], &["claude"]),
        ];
        let off: Vec<&str> = ["gemini", "claude"]
            .into_iter()
            .filter(|agent| skill_disabled(&toggles, agent, "demo", &copies))
            .collect();
        assert_eq!(off, ["gemini"]);
    }

    /// Copilot CLI and Qwen Code match a name in any letter case; the others do
    /// not.
    #[test]
    fn an_ignore_case_app_matches_any_spelling() {
        let toggles = BTreeMap::from([(
            "qwen",
            ToggleSet {
                names: BTreeSet::from(["demo".to_string()]),
                ignore_case: true,
                ..ToggleSet::default()
            },
        )]);
        assert!(skill_disabled(&toggles, "qwen", "Demo", &[]));
        let exact = toggles_for("gemini", &["demo"]);
        assert!(!skill_disabled(&exact, "gemini", "Demo", &[]));
    }

    /// Gemini, Qwen, Copilot and Crush list names in JSON. A missing key is no
    /// opinion; another shape is unknown, not "all on".
    #[test]
    fn a_json_list_names_the_disabled_skills() {
        let names = read_json_names(
            r#"{"skills": {"enabled": true, "disabled": ["openhue", "demo"]}}"#,
            "skills.disabled",
        )
        .expect("a list of names");
        assert_eq!(
            names.iter().map(String::as_str).collect::<Vec<_>>(),
            ["demo", "openhue"]
        );

        // Copilot's list is top-level, and its settings may carry comments.
        let names = read_json_names(
            "{\n  // a comment\n  \"disabledSkills\": [\"Demo\"]\n}\n",
            "disabledSkills",
        )
        .expect("JSONC is accepted");
        assert_eq!(
            names.iter().map(String::as_str).collect::<Vec<_>>(),
            ["Demo"]
        );

        // Crush nests the list under `options`.
        let names = read_json_names(
            r#"{"options": {"disabled_skills": ["demo"]}}"#,
            "options.disabled_skills",
        )
        .unwrap();
        assert_eq!(names.len(), 1);

        assert!(read_json_names(r#"{"skills": {}}"#, "skills.disabled")
            .unwrap()
            .is_empty());
        assert!(read_json_names(r#"{"skills": {"disabled": true}}"#, "skills.disabled").is_err());
        assert!(read_json_names(
            r#"{"skills": {"disabled": ["demo", 1]}}"#,
            "skills.disabled"
        )
        .is_err());
        assert!(read_json_names("[]", "skills.disabled").is_err());
    }

    /// Claude Code's `skillOverrides`: only `off` switches a skill off. A word
    /// outside the documented set is unknown, not "on".
    #[test]
    fn a_claude_override_switches_off_only_off() {
        let raw = r#"{"skillOverrides": {"demo": "off", "other": "on", "third": "name-only", "fourth": "user-invocable-only"}}"#;
        let names = read_skill_overrides(raw, "skillOverrides").expect("an object of words");
        assert_eq!(
            names.iter().map(String::as_str).collect::<Vec<_>>(),
            ["demo"]
        );

        assert!(
            read_skill_overrides(r#"{"skillOverrides": {}}"#, "skillOverrides")
                .unwrap()
                .is_empty()
        );
        assert!(read_skill_overrides(r#"{"skillOverrides": ["demo"]}"#, "skillOverrides").is_err());
        assert!(read_skill_overrides(
            r#"{"skillOverrides": {"demo": "hidden"}}"#,
            "skillOverrides"
        )
        .is_err());
        assert!(
            read_skill_overrides(r#"{"skillOverrides": {"demo": true}}"#, "skillOverrides")
                .is_err()
        );
    }

    /// Codex switches a skill off by its `name` or the path of its `SKILL.md`,
    /// so a name entry follows a hub copy Codex only reads, and a path stays
    /// with the copy it names.
    #[test]
    fn a_codex_switch_off_is_keyed_by_path_or_name() {
        let raw = r#"
[[skills.config]]
path = "/Users/u/.codex/skills/demo/SKILL.md"
enabled = false

[[skills.config]]
path = "/Users/u/.agents/skills/other/SKILL.md"
enabled = true

[[skills.config]]
name = "openhue"
enabled = false

[[skills.config]]
path = "/Users/u/.codex/skills/implied/SKILL.md"
"#;
        let read = read_codex_skill_config(raw, "skills.config").expect("array of tables");
        // Tables stay in order; only `enabled = false` switches a skill off.
        let states: Vec<bool> = read.rules.iter().map(|rule| rule.enabled).collect();
        assert_eq!(states, [false, true, false, true]);
        assert_eq!(
            read.rules[0].path.as_deref(),
            Some("/Users/u/.codex/skills/demo")
        );
        assert_eq!(read.rules[2].name.as_deref(), Some("openhue"));

        // No key is no opinion; a key in another shape, or an entry with
        // neither name nor path, is unknown rather than "nothing switched off".
        assert!(read_codex_skill_config("model = \"x\"\n", "skills.config")
            .unwrap()
            .names
            .is_empty());
        assert!(read_codex_skill_config("skills = \"x\"\n", "skills.config").is_err());
        assert!(
            read_codex_skill_config("[[skills.config]]\nenabled = false\n", "skills.config")
                .is_err()
        );

        let by_path = BTreeMap::from([(
            "codex",
            ToggleSet {
                rules: vec![ToggleRule {
                    name: None,
                    path: Some(toggle_dir("~/.codex/skills/demo/SKILL.md")),
                    enabled: false,
                }],
                ..ToggleSet::default()
            },
        )]);
        assert!(copy_disabled(
            &by_path,
            &["codex"],
            "demo",
            "~/.codex/skills/demo"
        ));
        assert!(!copy_disabled(
            &by_path,
            &["codex"],
            "demo",
            "~/.agents/skills/demo"
        ));

        // A name entry switches off a hub skill Codex only reads.
        let toggles = BTreeMap::from([(
            "codex",
            ToggleSet {
                rules: vec![ToggleRule {
                    name: Some("demo".to_string()),
                    path: None,
                    enabled: false,
                }],
                ..ToggleSet::default()
            },
        )]);
        let copies = [test_copy("~/.agents/skills/demo", &["codex"], &[])];
        assert!(skill_disabled(&toggles, "codex", "demo", &copies));
    }

    /// Codex applies the tables in order: an `enabled = true` rule after a
    /// disabled one reports the skill as on, by name and by path.
    #[test]
    fn the_last_codex_rule_wins() {
        let copy = test_copy("~/.codex/skills/demo", &["codex"], &["codex"]);
        let run = |raw: &str| {
            let read = read_codex_skill_config(raw, "skills.config").expect("array of tables");
            let toggles = BTreeMap::from([(
                "codex",
                ToggleSet {
                    rules: read.rules,
                    ..ToggleSet::default()
                },
            )]);
            skill_disabled(&toggles, "codex", "demo", std::slice::from_ref(&copy))
        };

        // By name: off then on is on; on then off is off.
        assert!(!run(
            "[[skills.config]]\nname = \"demo\"\nenabled = false\n\n[[skills.config]]\nname = \"demo\"\nenabled = true\n"
        ));
        assert!(run(
            "[[skills.config]]\nname = \"demo\"\nenabled = true\n\n[[skills.config]]\nname = \"demo\"\nenabled = false\n"
        ));

        // By path, the same way.
        assert!(!run(
            "[[skills.config]]\npath = \"~/.codex/skills/demo/SKILL.md\"\nenabled = false\n\n[[skills.config]]\npath = \"~/.codex/skills/demo/SKILL.md\"\nenabled = true\n"
        ));
        assert!(run(
            "[[skills.config]]\npath = \"~/.codex/skills/demo/SKILL.md\"\nenabled = true\n\n[[skills.config]]\npath = \"~/.codex/skills/demo/SKILL.md\"\nenabled = false\n"
        ));
    }

    /// Vibe's filters take three forms: exact names, globs and `re:` regexes.
    #[test]
    fn vibe_filters_match_exact_glob_and_regex() {
        let lists = parse_vibe_lists(
            "enabled_skills = [\"code-review\"]\ndisabled_skills = [\"test-*\", \"re:^pdf-[0-9]+$\"]\n",
        )
        .expect("pattern lists");
        let allow = lists.allow.expect("an allow-list");
        let deny = lists.deny.expect("a deny-list");
        assert!(allow[0].matches("code-review"));
        assert!(!allow[0].matches("code-review-extra"));
        assert!(deny[0].matches("test-unit"));
        assert!(!deny[0].matches("tests"));
        assert!(deny[1].matches("pdf-12"));
        assert!(!deny[1].matches("pdf-x"));
    }

    /// `enabled_skills` is an allow-list: every skill it does not name is off,
    /// and `disabled_skills` does not apply.
    #[test]
    fn a_vibe_allow_list_switches_off_every_other_skill() {
        let read = parse_vibe_lists(
            "enabled_skills = [\"code-review\", \"test-*\"]\ndisabled_skills = [\"code-review\"]\n",
        )
        .unwrap()
        .into_toggle_read();
        let toggles = BTreeMap::from([(
            "vibe",
            ToggleSet {
                allow: read.allow,
                deny: read.deny,
                ..ToggleSet::default()
            },
        )]);
        assert!(!skill_disabled(&toggles, "vibe", "test-unit", &[]));
        assert!(!skill_disabled(&toggles, "vibe", "code-review", &[]));
        assert!(skill_disabled(&toggles, "vibe", "notion", &[]));
    }

    /// `disabled_skills` is the deny-list when there is no allow-list.
    #[test]
    fn a_vibe_deny_pattern_switches_off_its_match() {
        let read = parse_vibe_lists("disabled_skills = [\"re:^pdf-\"]\n")
            .unwrap()
            .into_toggle_read();
        let toggles = BTreeMap::from([(
            "vibe",
            ToggleSet {
                deny: read.deny,
                ..ToggleSet::default()
            },
        )]);
        assert!(skill_disabled(&toggles, "vibe", "pdf-fill", &[]));
        assert!(!skill_disabled(&toggles, "vibe", "notion", &[]));
    }

    /// A wrong shape, a non-string filter or a bad regex is unknown, not "all
    /// on".
    #[test]
    fn a_bad_vibe_filter_is_unknown() {
        assert!(parse_vibe_lists("disabled_skills = \"demo\"\n").is_err());
        assert!(parse_vibe_lists("disabled_skills = [1]\n").is_err());
        assert!(parse_vibe_lists("disabled_skills = [\"re:(\"]\n").is_err());
        assert!(parse_default_agent("default_agent = [\"x\"]\n").is_err());
        assert!(parse_vibe_lists("theme = \"dark\"\n")
            .unwrap()
            .deny
            .is_none());
    }

    /// The agent Vibe runs by default can override the global lists; its deny
    /// list is read so the skill does not look on when that agent has it off.
    #[test]
    fn a_vibe_default_agent_overrides_the_global_filters() {
        let root = std::env::temp_dir().join(format!("atb-vibe-agent-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("agents")).unwrap();
        let config = root.join("config.toml");
        let agent_file = root.join("agents").join("reviewer.toml");

        // A deny list in the default agent's file is read even when the global
        // config switches nothing off.
        let config_text = "default_agent = \"reviewer\"\n";
        fs::write(&config, config_text).unwrap();
        fs::write(&agent_file, "disabled_skills = [\"notion\"]\n").unwrap();
        let read = read_vibe_filters(&config, config_text).unwrap();
        let toggles = BTreeMap::from([(
            "vibe",
            ToggleSet {
                allow: read.allow,
                deny: read.deny,
                ..ToggleSet::default()
            },
        )]);
        assert!(skill_disabled(&toggles, "vibe", "notion", &[]));
        assert!(!skill_disabled(&toggles, "vibe", "other", &[]));

        // The agent's `enabled_skills` replaces the global allow-list.
        let config_text = "default_agent = \"reviewer\"\nenabled_skills = [\"allowed\"]\n";
        fs::write(&config, config_text).unwrap();
        fs::write(&agent_file, "enabled_skills = [\"allowed\", \"notion\"]\n").unwrap();
        let read = read_vibe_filters(&config, config_text).unwrap();
        assert!(read.allow.iter().any(|pattern| pattern.matches("notion")));

        // An empty list in the agent's file overrides a global allow-list.
        fs::write(&agent_file, "enabled_skills = []\n").unwrap();
        let read = read_vibe_filters(&config, config_text).unwrap();
        assert!(read.allow.is_empty());

        // A file Vibe does not run by default is not read.
        fs::write(
            root.join("agents").join("other.toml"),
            "enabled_skills = [\"other\"]\n",
        )
        .unwrap();
        fs::write(&config, "enabled_skills = [\"allowed\"]\n").unwrap();
        let read = read_vibe_filters(&config, "enabled_skills = [\"allowed\"]\n").unwrap();
        assert!(read.allow.iter().any(|pattern| pattern.matches("allowed")));

        // An agent name that is a path is refused, not followed.
        let escaped = "default_agent = \"../other\"\n";
        assert!(read_vibe_filters(&config, escaped).is_err());

        let _ = fs::remove_dir_all(&root);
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
