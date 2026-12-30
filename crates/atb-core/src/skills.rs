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
mod size;
mod toggles;
pub mod verify;

pub use manifest::SkillManifest;
pub use manifest::read as read_manifest;
pub use verify::{InstallVerification, VerifyState, verify, verify_all};

use self::frontmatter::{hex, parse_frontmatter, place_of, shell_quote};
use self::toggles::{
    ToggleRead, ToggleSet, builtin_disabled, copy_disabled, read_codex_skill_config, read_disabled,
    read_enabled_hubs, read_hub_switches, read_json_names, read_off_paths, read_skill_overrides,
    read_vibe_filters, skill_disabled,
};

/// Free text copied from a SKILL.md is not trusted to be safe in an export.
/// The scan already raises the file's plaintext credentials as a blocker; a
/// description that itself holds one is replaced rather than echoed into
/// every snapshot and `atb snapshot` export.
fn safe_text(text: &str) -> String {
    if secrets::find_plaintext(text).is_empty() {
        text.to_string()
    } else {
        secrets::REDACTED.to_string()
    }
}

#[derive(Default)]
pub struct SkillsReadout {
    pub skills: Vec<Skill>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
}

#[derive(Default)]
pub struct BuiltInReadout {
    pub skills: Vec<BuiltInSkill>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
}

/// What a one-skill view needs: the name the scan keys by, the copy the
/// request named, and the shared-hub directory the install record is checked
/// against. Deliberately not a `Skill`: a subset read cannot know every copy,
/// so it must not look like a full row.
#[derive(Debug, Clone)]
pub struct SkillSheet {
    pub name: String,
    pub copy: SkillCopy,
    /// The real hub directory for this skill, if one exists.
    pub hub: Option<PathBuf>,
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
    // A vendor's own settings file switches its built-ins off, and it is the
    // file the installed reader reads. Its findings are left to that reader: one
    // unreadable settings file is one finding per scan, not two.
    read_builtin_toggled(&read_toggles(&mut Vec::new()))
}

fn read_builtin_toggled(toggles: &BTreeMap<&'static str, ToggleSet>) -> BuiltInReadout {
    let mut out = BuiltInReadout {
        skills: Vec::new(),
        findings: Vec::new(),
        probes: Vec::new(),
    };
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
        let Some(agent) = source.owners.first() else {
            continue;
        };
        match builtin_children(&dir, agent, toggles) {
            Ok(skills) => {
                out.probes.push(Probe {
                    path: display,
                    label: source.label.to_string(),
                    result: ProbeResult::Found,
                    detail: None,
                });
                out.skills.extend(skills);
            }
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
            }
        }
    }
    out.skills
        .sort_by(|a, b| a.agent.cmp(&b.agent).then_with(|| a.name.cmp(&b.name)));
    out
}

/// One built-in source's skills: every direct child holding a readable
/// `SKILL.md`. The read stays flat by design: a category folder is a source of
/// its own and is never descended into here.
fn builtin_children(
    dir: &Path,
    agent: &str,
    toggles: &BTreeMap<&'static str, ToggleSet>,
) -> std::io::Result<Vec<BuiltInSkill>> {
    let mut children: Vec<PathBuf> = fs::read_dir(dir)?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    children.sort();
    let mut out = Vec::new();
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
        out.push(BuiltInSkill {
            name: front.name.clone(),
            // The snapshot is an export; a credential-shaped description is
            // replaced, not echoed (the finding still names the file).
            description: front.description.map(|text| safe_text(&text)),
            agent: agent.to_string(),
            dir: dir.clone(),
            disabled: builtin_disabled(toggles, agent, &front.name, &dir),
            bytes: text.len() as u64,
            lines: text.lines().count() as u64,
        });
    }
    Ok(out)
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
    read_toggles_in(registry::SKILL_TOGGLE_SOURCES, findings)
}

/// The same read against a given source list: the registry's here, and a test's
/// own, so a switch file whose registry path is scoped to another platform can
/// still be read where the test runs.
fn read_toggles_in(
    sources: &[registry::SkillToggleSource],
    findings: &mut Vec<Finding>,
) -> BTreeMap<&'static str, ToggleSet> {
    // Settings files that switch a skill off for one app. An entry in that file
    // leaves the skill installed: only that app skips it, so the skill is marked
    // rather than dropped from the inventory. An app can name a shared skill it
    // does not own, so the setting follows the app, not the copy.
    let mut toggles: BTreeMap<&'static str, ToggleSet> = BTreeMap::new();
    for source in sources.iter().filter(|source| source.path.applies_here()) {
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        let missing = !paths::exists(&path);
        // A missing settings file is not a source with unknown contents: the app
        // simply has no skill switched off. Bionic's opt-in directory list is
        // the exception: its default is the empty list, so every other app's
        // skill directory is off when the file is absent too. Anything a switch
        // file reports lands on the copy, so it gets no probe of its own — one
        // path, one row in the file list.
        if missing && !matches!(source.format, registry::SkillToggleFormat::JsonEnabledHubs) {
            continue;
        }
        let display = paths::display(&path);
        let parsed = if missing {
            read_enabled_hubs("{}", source.key, source.hubs)
        } else {
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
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
            // A property list is read as bytes; every other format is text.
            let text = String::from_utf8(bytes.clone());
            match source.format {
                registry::SkillToggleFormat::PlistSwitches => read_hub_switches(&bytes, source.key),
                registry::SkillToggleFormat::JsonEnabledHubs => match &text {
                    Ok(raw) => read_enabled_hubs(raw, source.key, source.hubs),
                    Err(_) => Err("the file is not UTF-8 text".to_string()),
                },
                format => match &text {
                    Ok(raw) => match format {
                        registry::SkillToggleFormat::YamlNames => {
                            read_disabled(raw, source.key).map(ToggleRead::from_names)
                        }
                        registry::SkillToggleFormat::JsonNames => {
                            read_json_names(raw, source.key).map(ToggleRead::from_names)
                        }
                        registry::SkillToggleFormat::JsonSkillOverrides => {
                            read_skill_overrides(raw, source.key).map(ToggleRead::from_names)
                        }
                        registry::SkillToggleFormat::TomlSkillConfig => {
                            read_codex_skill_config(raw, source.key)
                        }
                        registry::SkillToggleFormat::TomlSkillFilters => {
                            read_vibe_filters(&path, raw)
                        }
                        registry::SkillToggleFormat::JsonOffPaths => {
                            read_off_paths(raw, source.key)
                        }
                        registry::SkillToggleFormat::PlistSwitches => {
                            unreachable!("read as bytes")
                        }
                        registry::SkillToggleFormat::JsonEnabledHubs => {
                            unreachable!("read above")
                        }
                    },
                    Err(_) => Err("the file is not UTF-8 text".to_string()),
                },
            }
        };
        match parsed {
            Ok(entries) => {
                if entries.names.is_empty()
                    && entries.rules.is_empty()
                    && entries.allow.is_empty()
                    && entries.deny.is_empty()
                    && entries.hubs.is_empty()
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
                set.hubs.extend(entries.hubs);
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

/// The one copy a scoped read is for, matched exactly or by its canonical form.
/// A panel can hold a canonical path while the scan reports the one the user
/// writes (`/tmp` and `/private/tmp`), so both forms are kept once here and
/// shared by the source and copy predicates.
struct Wanted {
    exact: PathBuf,
    canonical: Option<PathBuf>,
}

impl Wanted {
    fn new(path: &Path) -> Self {
        Self {
            exact: path.to_path_buf(),
            canonical: fs::canonicalize(path).ok(),
        }
    }

    /// Whether `path` is the requested copy: the same row, or the real
    /// directory a link resolves to.
    fn names(&self, path: &Path) -> bool {
        path == self.exact
            || self
                .canonical
                .as_ref()
                .is_some_and(|real| fs::canonicalize(path).is_ok_and(|path| &path == real))
    }

    /// Whether a source root can hold the answer: the requested copy, or the
    /// shared hub a link resolves into.
    fn holds(&self, root: &Path) -> bool {
        self.exact.starts_with(root)
            || self.canonical.as_ref().is_some_and(|real| {
                let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
                real.starts_with(root)
            })
    }
}

/// Read every skills source from one registry table (see `mcp::read_all`).
pub fn read_all(tables: &registry::Merged) -> SkillsReadout {
    let mut findings = Vec::new();
    let toggles = read_toggles(&mut findings);
    read_scoped(tables, None, &toggles, findings)
}

/// Both skills tables from one scan: the toggle settings files are read once,
/// not once per table.
pub fn read_skills(tables: &registry::Merged) -> (SkillsReadout, BuiltInReadout) {
    let mut findings = Vec::new();
    let toggles = read_toggles(&mut findings);
    (
        read_scoped(tables, None, &toggles, findings),
        read_builtin_toggled(&toggles),
    )
}

/// The same read, narrowed to the sources and copies that can answer for one
/// path: the copy it names (exactly or by canonical form) and the hub copy it
/// resolves into. Every other row is skipped before its manifest is read, so a
/// one-skill view does not pay for the whole inventory.
///
/// The toggle map and its findings are passed in: a scan reads them once for
/// both skills tables, and the findings keep their place in the list.
fn read_scoped(
    tables: &registry::Merged,
    only: Option<&Path>,
    toggles: &BTreeMap<&'static str, ToggleSet>,
    toggle_findings: Vec<Finding>,
) -> SkillsReadout {
    let wanted = only.map(Wanted::new);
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

    out.findings.extend(toggle_findings);
    // One finding per real SKILL.md: a shared skill is reached through several
    // copies, and the same file must not be reported once per link.
    let mut secret_scanned: std::collections::HashSet<String> = std::collections::HashSet::new();
    // One read and one hash per real manifest, however many links reach it.
    let mut manifests = ManifestCache::default();
    // A failed read is not cached, so remember what was already reported: a
    // shared unreadable SKILL.md is one finding, not one per link.
    let mut unreadable_manifests: std::collections::HashSet<PathBuf> =
        std::collections::HashSet::new();
    // One size per real folder: a hub skill linked into twenty agents is
    // walked once, and a link reads the same number as its target.
    let mut sizes: std::collections::HashMap<PathBuf, Option<u64>> =
        std::collections::HashMap::new();

    for source in tables
        .skills()
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(dir) = crate::platform::resolve(&source.path) else {
            continue;
        };
        // A scoped read keeps only the roots that can hold the requested copy
        // or the hub it resolves into.
        if wanted.as_ref().is_some_and(|wanted| !wanted.holds(&dir)) {
            continue;
        }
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
            // The source's other children are other skills: only the requested
            // copy and the hub copy it resolves into are read.
            if wanted.as_ref().is_some_and(|wanted| !wanted.names(&path)) {
                continue;
            }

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
                                // A broken link has no content: zero is a
                                // counted answer here, not an unknown one.
                                bytes: Some(0),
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
            let dir_name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let manifest = resolved.join("SKILL.md");
            let (text, hash) = match manifests.get(&manifest, || fs::read_to_string(&manifest).ok())
            {
                Some(read) => read,
                None => {
                    // The cache keeps no error, so ask the filesystem once
                    // more: a missing SKILL.md is not a skill, any other
                    // failure is evidence and must not disappear silently.
                    let reason = match fs::read(&manifest) {
                        // The bytes are not the inventory's to reinterpret:
                        // only the fact that they are not UTF-8 text is said.
                        Ok(_) => "SKILL.md is not readable as UTF-8 text".to_string(),
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(error) => error.to_string(),
                    };
                    if !unreadable_manifests.insert(manifest.clone()) {
                        continue;
                    }
                    out.probes.push(Probe {
                        path: paths::display(&manifest),
                        label: "Skill".into(),
                        result: ProbeResult::Unreadable,
                        detail: Some(reason.clone()),
                    });
                    out.findings.push(
                        Finding::new(
                            FindingCategory::Skill,
                            FindingKind::ConfigUnreadable,
                            format!("skill `{dir_name}` cannot be read"),
                            format!("{}: {reason}", paths::display(&manifest)),
                            Provenance::new(paths::display(&manifest), None),
                            None,
                        )
                        .about(source.owners.iter().copied())
                        .targeting(FindingTarget::SkillCopy {
                            path: paths::display(&path),
                        }),
                    );
                    continue;
                }
            };

            let front = parse_frontmatter(&text, &dir_name);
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
            if secret_scanned.insert(manifest_display.clone())
                && let Some(finding) = secret_finding(&dir_name, &manifest_display, &text)
            {
                out.findings
                    .push(finding.about(source.owners.iter().copied()));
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
                bytes: *sizes.entry(resolved.clone()).or_insert_with(|| {
                    match size::folder_size(&resolved) {
                        Ok(bytes) => Some(bytes),
                        Err(error) => {
                            out.probes.push(Probe {
                                path: paths::display(&resolved),
                                label: "Skill size".into(),
                                result: ProbeResult::Unreadable,
                                detail: Some(error.to_string()),
                            });
                            None
                        }
                    }
                }),
                agents,
                owners: source.owners.iter().map(|s| s.to_string()).collect(),
                is_symlink,
                valid: front.valid,
                problem: front.problem,
                broken: false,
                mismatch: front.mismatch,
                disabled: copy_disabled(
                    toggles,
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
                description: front.description.as_deref().map(safe_text),
                copies: Vec::new(),
                bytes,
                lines,
            });
            if acc_entry.description.is_none() {
                acc_entry.description = front.description.as_deref().map(safe_text);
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
            .filter(|agent| skill_disabled(toggles, agent, &name, &entry.copies))
            .cloned()
            .collect();
        disabled_in.sort();
        disabled_in.dedup();

        // What the install record says, keyed by the installed name. The lock
        // is read once for the whole scan, and an unknown name stays absent.
        let installed_from = installs.get(&name).cloned();

        // What the record says about the files. The finding keeps its evidence:
        // only a hub folder that could be read and differed earns one.
        let hub = installed_hub_dir(&entry.copies);
        let install_check = installed_from
            .as_ref()
            .map(|source| check_install(source, hub.as_deref()));
        if install_check == Some(InstallCheck::Changed)
            && let (Some(source), Some(dir)) = (&installed_from, hub.as_deref())
        {
            out.findings
                .push(changed_skill(&name, source, dir).about(owners.iter().cloned()));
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

/// The text and content hash of a resolved `SKILL.md`, keyed by its path: a
/// hub skill linked into twenty agents is read and hashed once per scan.
#[derive(Default)]
struct ManifestCache {
    entries: std::collections::HashMap<PathBuf, (std::sync::Arc<str>, String)>,
}

impl ManifestCache {
    fn get(
        &mut self,
        path: &Path,
        read: impl FnOnce() -> Option<String>,
    ) -> Option<(std::sync::Arc<str>, String)> {
        if let Some(found) = self.entries.get(path) {
            return Some(found.clone());
        }
        let text: std::sync::Arc<str> = read()?.into();
        let hash = copy_hash(&text);
        self.entries.insert(
            path.to_path_buf(),
            (std::sync::Arc::clone(&text), hash.clone()),
        );
        Some((text, hash))
    }
}

/// The content identity two copies are compared by. Line endings and runs of
/// whitespace are not a difference a reader would act on, so they are
/// normalised away: a Windows checkout or a reformatted copy of the same skill
/// is the same skill, not drift. Line structure is kept, so a real edit still
/// changes the hash.
fn copy_hash(text: &str) -> String {
    let comparable: String = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n");
    hex(&Sha256::digest(comparable.as_bytes()))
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
/// is compared. The caller picks it with `installed_hub_dir`.
///
/// No `computedHash`, no hub directory, or a folder it cannot read is
/// unverified — never a match. A v3 lock holds only `skillFolderHash`, the
/// source folder's git tree hash, which names a tree upstream rather than these
/// files.
fn check_install(source: &crate::model::InstallSource, hub: Option<&Path>) -> InstallCheck {
    let Some(expected) = &source.computed_hash else {
        return InstallCheck::Unverified;
    };
    let Some(dir) = hub else {
        return InstallCheck::Unverified;
    };
    match hash::folder_hash(dir) {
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
pub fn copy_at(path: &str) -> Result<(Skill, SkillCopy), crate::error::CoreError> {
    let wanted = paths::expand(path);
    let readout = read_all(&registry::tables());
    find_copy(&readout, &wanted)
}

fn find_copy(
    readout: &SkillsReadout,
    wanted: &Path,
) -> Result<(Skill, SkillCopy), crate::error::CoreError> {
    for skill in &readout.skills {
        if let Some(index) = skill
            .copies
            .iter()
            .position(|copy| paths::expand(&copy.dir).as_path() == wanted)
        {
            return Ok((skill.clone(), skill.copies[index].clone()));
        }
    }

    // A link is never matched by its target here: the request named one row.
    let canonical = fs::canonicalize(wanted).ok();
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

    Err(crate::error::CoreError::Refused(format!(
        "no skill copy at {}",
        paths::display(wanted)
    )))
}

/// The one-skill row for the sheet: the copy at `path` and the hub directory
/// its install record is checked against, read without scanning the rest of the
/// inventory. The answer is the same `copy_at` gives; only the work is smaller.
pub fn sheet_at(path: &str) -> Result<SkillSheet, crate::error::CoreError> {
    let wanted = paths::expand(path);
    let mut findings = Vec::new();
    let toggles = read_toggles(&mut findings);
    let readout = read_scoped(&registry::tables(), Some(&wanted), &toggles, findings);
    let (skill, copy) = find_copy(&readout, &wanted)?;
    let mut hub = installed_hub_dir(&skill.copies);
    // The hub is only consumed when an install record exists (`check_install`
    // and verify). A real copy can share its name with a hub skill the scoped
    // read never visits; with a record, pay for the full read so the sheet and
    // the panel cannot disagree. Without one the hub is unused: stay fast.
    if hub.is_none() && manifest::install_lock().contains_key(&skill.name) {
        hub = copy_at(path)
            .ok()
            .and_then(|(full, _copy)| installed_hub_dir(&full.copies));
    }
    Ok(SkillSheet {
        name: skill.name,
        copy,
        hub,
    })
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
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            // A hidden folder inside a catalog is vendor metadata, not an
            // installed skill. Hermes keeps archived skill versions under
            // `.archive/` (one folder per archived name, including its macOS,
            // Linux and Windows variants) beside `.curator_backups/`, `.hub/`
            // and `.locks/`. Augure's `.system/` is the one hidden folder that
            // holds skills; `read_all` reads those as built-in. Flat sources
            // are not filtered by this walk.
            if name.starts_with('.') && name != ".system" {
                continue;
            }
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
mod tests;
