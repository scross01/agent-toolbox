//! One scan: agents, MCP, skills, findings, counters.
//!
//! `scan` reads the filesystem only. The shells call `scan_with_usage`, which
//! adds one bounded Agents View probe so rows, totals and usage-dependent
//! findings come from the same answer.

use crate::detect;
use crate::extensions::{self, ExtensionReadout};
use crate::findings;
use crate::mcp::McpReadout;
use crate::model::{
    Agent, AgentRole, Concern, Counters, Finding, FindingCategory, FindingKind, FindingTarget,
    IgnoredFinding, InstallState, Probe, ProbeResult, Provenance, Snapshot, Surface, UsageState,
};
use crate::paths;
use crate::providers::ProviderReadout;
use crate::skills::SkillsReadout;
use crate::{mcp, providers, skills};
use std::collections::HashSet;
use std::time::Instant;

/// Which surfaces one scan reads. A command declares what it prints; the
/// full product snapshot is `ALL`. Bit flags keep it dependency-free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadScope(u8);

impl ReadScope {
    pub const NONE: Self = Self(0);
    pub const MCP: Self = Self(1);
    pub const SKILLS: Self = Self(2);
    pub const PROVIDERS: Self = Self(4);
    pub const PLUGINS: Self = Self(8);
    pub const HOOKS: Self = Self(16);
    pub const ALL: Self =
        Self(Self::MCP.0 | Self::SKILLS.0 | Self::PROVIDERS.0 | Self::PLUGINS.0 | Self::HOOKS.0);

    const fn has(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }
}

pub fn scan() -> Snapshot {
    scan_impl(None, ReadScope::ALL)
}

/// A scan of the named surfaces only. The listing commands call this; the
/// full product snapshot keeps `scan()`.
pub fn scan_scoped(scope: ReadScope) -> Snapshot {
    scan_impl(None, scope)
}

/// A scan that also carries usage: the shell snapshot and `atb doctor` call
/// this. `atb usage` reads only usage.
pub fn scan_with_usage(usage: UsageState) -> Snapshot {
    scan_impl(Some(usage), ReadScope::ALL)
}

fn scan_impl(usage: Option<UsageState>, scope: ReadScope) -> Snapshot {
    let started = Instant::now();
    // A user may have corrected the registry since the last scan; Rescan picks
    // the file up without a restart.
    crate::registry::reload();
    // One table for the whole scan: a reload on another thread must not leave
    // the agent list from one version and the MCP rows from another.
    let tables = crate::registry::tables();

    scan_with(tables, usage, started, scope)
}

/// One scan against a chosen home and its own registry overlay. The test uses a
/// scratch directory and a table built from it; neither the process table nor
/// the real home is touched.
#[cfg(test)]
pub(crate) fn scan_in(home: &std::path::Path) -> Snapshot {
    scan_in_with(home, ReadScope::ALL)
}

/// The same seam with an explicit read scope, so a test can prove a scoped scan
/// reads no surface it was not asked for.
#[cfg(test)]
pub(crate) fn scan_in_with(home: &std::path::Path, scope: ReadScope) -> Snapshot {
    let started = Instant::now();
    crate::paths::with_home(home, || {
        let tables = crate::registry::tables_in(&crate::config::dir());
        scan_with(tables, None, started, scope)
    })
}

fn scan_with(
    tables: std::sync::Arc<crate::registry::Merged>,
    usage: Option<UsageState>,
    started: Instant,
    scope: ReadScope,
) -> Snapshot {
    finish(&tables, read_parts(&tables, scope), usage, started)
}

/// The shell's snapshot: one bounded Agents View probe, overlapped with the
/// file readers instead of paid before them.
pub fn scan_with_usage_live() -> Snapshot {
    // A user may have corrected the registry since the last scan; pick the
    // file up without a restart, as the sequential scan does.
    crate::registry::reload();
    let tables = crate::registry::tables();
    let started = Instant::now();
    std::thread::scope(|threads| {
        let probe = threads.spawn(crate::usage::fetch);
        let parts = read_parts(&tables, ReadScope::ALL);
        let usage = probe.join().expect("the usage probe");
        finish(&tables, parts, Some(usage), started)
    })
}

/// Everything a scan reads from disk before its findings are assembled: the
/// file readers and the ignore store.
fn read_parts(
    tables: &std::sync::Arc<crate::registry::Merged>,
    scope: ReadScope,
) -> (Readouts, Ignores) {
    // A test may have chosen a home for this thread (the scan seam is
    // thread-local) and a spawned reader does not inherit it; carry it across.
    #[cfg(test)]
    let home = crate::paths::home_opt();
    #[cfg(test)]
    let home = home.as_deref();
    #[cfg(not(test))]
    let home: Option<&std::path::Path> = None;
    // The readers touch mostly disjoint files, so they run concurrently: each
    // gets its own file cache (the cross-reader dedupe is the documented cost)
    // and a reader the scope did not ask for is not spawned at all.
    let (mcp_readout, (skills_readout, builtin_readout), provider_readout, extension_readout) =
        std::thread::scope(|threads| {
            let mcp = scope.has(ReadScope::MCP).then(|| {
                threads.spawn(|| {
                    in_home(home, || {
                        timed("mcp", || {
                            mcp::read_all_with(tables, &crate::cache::FileCache::default())
                        })
                    })
                })
            });
            let skills = scope.has(ReadScope::SKILLS).then(|| {
                threads.spawn(|| in_home(home, || timed("skills", || skills::read_skills(tables))))
            });
            let providers = scope.has(ReadScope::PROVIDERS).then(|| {
                threads.spawn(|| {
                    in_home(home, || {
                        timed("providers", || {
                            providers::read_all_with(tables, &crate::cache::FileCache::default())
                        })
                    })
                })
            });
            let plugins = scope.has(ReadScope::PLUGINS).then(|| {
                threads.spawn(|| {
                    in_home(home, || {
                        timed("plugins", || {
                            extensions::read_plugins_with(
                                tables,
                                &crate::cache::FileCache::default(),
                            )
                        })
                    })
                })
            });
            let hooks = scope.has(ReadScope::HOOKS).then(|| {
                threads.spawn(|| {
                    in_home(home, || {
                        timed("hooks", || {
                            extensions::read_hooks_with(tables, &crate::cache::FileCache::default())
                        })
                    })
                })
            });
            (
                mcp.map(|handle| handle.join().expect("the mcp reader"))
                    .unwrap_or_default(),
                skills
                    .map(|handle| handle.join().expect("the skills reader"))
                    .unwrap_or_default(),
                providers
                    .map(|handle| handle.join().expect("the providers reader"))
                    .unwrap_or_default(),
                ExtensionReadout {
                    plugins: plugins
                        .map(|handle| handle.join().expect("the plugins reader"))
                        .unwrap_or_default(),
                    hooks: hooks
                        .map(|handle| handle.join().expect("the hooks reader"))
                        .unwrap_or_default(),
                },
            )
        });
    // The user's ignore list is read once, before findings are assembled. A
    // store that cannot be read suppresses nothing and becomes a probe.
    let ignores = match crate::ignore::load() {
        Ok(entries) => Ignores {
            entries,
            problem: None,
        },
        Err(error) => Ignores {
            entries: Vec::new(),
            problem: Some(error),
        },
    };

    (
        Readouts {
            mcp: mcp_readout,
            skills: skills_readout,
            builtin: builtin_readout,
            providers: provider_readout,
            extensions: extension_readout,
        },
        ignores,
    )
}

/// An installed harness with zero recorded sessions is worth a note. An
/// orchestrator's sessions are recorded under the hosted harnesses it launches,
/// so its own zero is not evidence of disuse.
fn unused_candidate(agent: &Agent) -> bool {
    agent.state == InstallState::Installed
        && agent.sessions == Some(0)
        && !agent.roles.contains(&AgentRole::Orchestrator)
}

/// Fold the readers' output into the snapshot: detection, then assembly. One
/// function for both entry points, so the live and the ready path cannot
/// diverge on a usage-dependent finding.
fn finish(
    tables: &std::sync::Arc<crate::registry::Merged>,
    (readouts, ignores): (Readouts, Ignores),
    usage: Option<UsageState>,
    started: Instant,
) -> Snapshot {
    let mut agents = detect::detect_all(tables, usage.as_ref());
    let mut host_findings = Vec::new();
    for agent in agents.iter_mut() {
        if let Some(harness) = tables.agents().iter().find(|h| h.id == agent.id)
            && let Some(readout) = crate::registry::host_sources::read(harness)
        {
            agent.hosts = readout.hosts;
            host_findings.extend(readout.findings);
        }
    }
    assemble(
        agents,
        readouts,
        ignores,
        // The overlay's refusals travel with the scan so one finding explains
        // each edit that did not apply.
        tables.problems().to_vec(),
        host_findings,
        usage,
        started,
    )
}

/// One reader, with its wall time printed when `ATB_SCAN_TRACE` is set. A
/// diagnostic for the measurement, not product output.
fn timed<T>(label: &str, read: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let value = read();
    if std::env::var_os("ATB_SCAN_TRACE").is_some() {
        eprintln!("scan {label}: {} ms", started.elapsed().as_millis());
    }
    value
}

/// Run one reader against the home this thread was given. In a test build the
/// whole-scan seam hands a scratch home to the scanning thread only, so a
/// spawned reader re-enters it here; a shipped build has no seam and reads the
/// process environment as usual.
fn in_home<T>(home: Option<&std::path::Path>, read: impl FnOnce() -> T) -> T {
    #[cfg(test)]
    if let Some(home) = home {
        return crate::paths::with_home(home, read);
    }
    #[cfg(not(test))]
    let _ = home;
    read()
}

/// The user's ignore list, read from disk before findings are assembled.
struct Ignores {
    entries: Vec<IgnoredFinding>,
    /// Why the store could not be read. It becomes an unreadable probe; no
    /// finding is ignored, so a typo can never suppress one.
    problem: Option<String>,
}

/// The readers' output, grouped so `assemble` takes the scan's parts rather
/// than a growing argument list.
struct Readouts {
    mcp: McpReadout,
    skills: SkillsReadout,
    builtin: skills::BuiltInReadout,
    providers: ProviderReadout,
    extensions: ExtensionReadout,
}

/// Fold the readers' output into one snapshot. Separate from the readers so the
/// counting, the absent-agent rule and the finding merge can be tested without
/// touching the disk.
fn assemble(
    mut agents: Vec<Agent>,
    readouts: Readouts,
    ignores: Ignores,
    registry_problems: Vec<crate::registry::OverlayProblem>,
    host_findings: Vec<Finding>,
    usage: Option<UsageState>,
    started: Instant,
) -> Snapshot {
    let Readouts {
        mcp: mut mcp_readout,
        skills: mut skills_readout,
        builtin: builtin_readout,
        providers: provider_readout,
        extensions:
            ExtensionReadout {
                plugins: plugin_readout,
                hooks: hook_readout,
            },
    } = readouts;
    forget_readers_that_are_absent(&agents, &mut mcp_readout, &mut skills_readout);

    for agent in agents.iter_mut() {
        agent.mcp_servers = mcp_readout.own_count(&agent.id);
        agent.model_providers = provider_readout.own_count(&agent.id);
        agent.mcp_shared = mcp_readout
            .servers
            .iter()
            .filter(|s| s.agent == agent.id && s.shared)
            .count();
        agent.skills = skills_readout
            .skills
            .iter()
            .filter(|s| s.owners.contains(&agent.id))
            .count();
        agent.plugins = plugin_readout.own_count(&agent.id);
        agent.hooks = hook_readout.own_count(&agent.id);
        agent.skills_shared = skills_readout
            .skills
            .iter()
            .filter(|s| s.agents.contains(&agent.id) && !s.owners.contains(&agent.id))
            .count();
        if let Some(entry) = usage
            .as_ref()
            .and_then(|usage| usage.by_agent.get(&agent.id))
        {
            agent.last_used = entry.last_used.clone();
        }
    }

    let mut findings: Vec<Finding> = Vec::new();
    findings.extend(mcp_readout.findings);
    findings.extend(skills_readout.findings);
    findings.extend(builtin_readout.findings);
    findings.extend(provider_readout.findings);
    findings.extend(plugin_readout.findings);
    findings.extend(hook_readout.findings);
    findings.extend(host_findings);

    // The registry overlay's own report: an edit that did not apply is a
    // finding, not a silent fallback to the built-ins.
    let registry_file = crate::config::dir().join("registry.toml");
    for problem in &registry_problems {
        let (kind, title) = match problem.kind {
            crate::registry::ProblemKind::Unparseable => (
                FindingKind::RegistryUnparseable,
                "registry.toml could not be read",
            ),
            crate::registry::ProblemKind::EntryRefused => (
                FindingKind::RegistryEntryRefused,
                "a registry.toml entry was refused",
            ),
        };
        findings.push(Finding::new(
            FindingCategory::Agent,
            kind,
            title,
            problem.message.clone(),
            Provenance::new(
                paths::display(&registry_file),
                problem.line.map(|line| line as u32),
            )
            .with_path(registry_file.display().to_string()),
            Some("Fix or remove the entry in ~/.config/agent-toolbox/registry.toml.".into()),
        ));
    }

    if matches!(usage.as_ref(), Some(usage) if usage.available) {
        for agent in agents.iter() {
            if unused_candidate(agent) {
                findings.push(
                    Finding::new(
                        FindingCategory::Agent,
                        FindingKind::UnusedAgent,
                        format!("{} is installed but has no recorded sessions", agent.name),
                        "No sessions appear in Agents View for this agent.",
                        Provenance::new(
                            agent.binary.clone().unwrap_or_else(|| agent.name.clone()),
                            None,
                        ),
                        None,
                    )
                    .about([agent.id.clone()])
                    .targeting(FindingTarget::Agent {
                        id: agent.id.clone(),
                    }),
                );
            }
        }
    }

    // A detected agent whose every configured root is absent is worth stating.
    // One stale path next to a live one is not: the agent does have config.
    for agent in agents.iter() {
        if agent.state == InstallState::Installed
            && !agent.roots.is_empty()
            && agent.roots.iter().all(|r| !r.exists)
            && let Some(missing) = agent.roots.first()
        {
            findings.push(
                Finding::new(
                    FindingCategory::Agent,
                    FindingKind::PathAbsent,
                    format!("{} has no config at {}", agent.name, missing.path),
                    "The agent is installed but this registry path does not exist.",
                    Provenance::new(missing.path.clone(), None),
                    None,
                )
                .about([agent.id.clone()])
                .targeting(FindingTarget::Agent {
                    id: agent.id.clone(),
                }),
            );
        }
    }

    findings::finalize(&mut findings);

    // After finalize: an ignore keys on the stable id the merge assigned.
    crate::ignore::apply(&mut findings, &ignores.entries);

    let count = |wanted: Option<Concern>| {
        findings
            .iter()
            .filter(|finding| !finding.ignored)
            .filter(|finding| wanted.is_none_or(|concern| finding.concern == concern))
            .count()
    };
    let broken = count(Some(Concern::Broken));
    let credentials = count(Some(Concern::Credentials));
    let attention = count(Some(Concern::Attention));
    let notes = count(Some(Concern::Note));
    let active = count(None);

    let mut probes = mcp_readout.probes;
    probes.extend(skills_readout.probes);
    probes.extend(provider_readout.probes);
    probes.extend(plugin_readout.probes);
    probes.extend(hook_readout.probes);
    if let Some(detail) = ignores.problem {
        probes.push(Probe {
            path: paths::display(&crate::ignore::path()),
            label: "Ignored findings".into(),
            result: ProbeResult::Unreadable,
            detail: Some(detail),
        });
    }

    let counters = Counters {
        agents: agents.len(),
        agents_installed: agents
            .iter()
            .filter(|a| a.state == InstallState::Installed)
            .count(),
        agents_cli: agents
            .iter()
            .filter(|a| {
                a.surfaces
                    .iter()
                    .any(|s| s.surface == Surface::Cli && s.state == InstallState::Installed)
            })
            .count(),
        agents_desktop: agents
            .iter()
            .filter(|a| {
                a.surfaces.iter().any(|s| {
                    matches!(s.surface, Surface::Desktop | Surface::Ide)
                        && s.state == InstallState::Installed
                })
            })
            .count(),
        agents_orchestrators: agents
            .iter()
            .filter(|a| a.roles.contains(&AgentRole::Orchestrator))
            .count(),
        mcp_servers: {
            let mut ids: Vec<&str> = mcp_readout.servers.iter().map(|s| s.id.as_str()).collect();
            ids.sort_unstable();
            ids.dedup();
            ids.len()
        },
        mcp_declarations: mcp_readout.servers.len(),
        model_providers: provider_readout.providers.len(),
        provider_declarations: provider_readout.declarations.len(),
        skills: skills_readout.skills.len(),
        findings: active,
        ignored: findings.len() - active,
        broken,
        credentials,
        attention,
        notes,
    };

    Snapshot {
        schema: 1,
        generated_at: crate::time::iso_now(),
        host: hostname(),
        duration_ms: started.elapsed().as_millis(),
        counters,
        agents,
        mcp: mcp_readout.servers,
        providers: provider_readout.providers,
        skills: skills_readout.skills,
        built_in_skills: builtin_readout.skills,
        plugins: plugin_readout.plugins,
        hooks: hook_readout.hooks,
        findings,
        ignored_findings: ignores.entries,
        probes,
        usage,
    }
}

/// A row that is not installed loads nothing. Its shared MCP servers and its
/// skill readers come from other agents' files, which it would load only if it
/// were there, so the scan drops them before counting. The CLI, the desktop app
/// and the interface then all show the same zero.
fn forget_readers_that_are_absent(
    agents: &[Agent],
    mcp: &mut McpReadout,
    skills: &mut SkillsReadout,
) {
    let absent: HashSet<&str> = agents
        .iter()
        .filter(|agent| agent.state == InstallState::NotFound)
        .map(|agent| agent.id.as_str())
        .collect();
    mcp.servers
        .retain(|server| !(server.shared && absent.contains(server.agent.as_str())));
    for skill in skills.skills.iter_mut() {
        skill.agents.retain(|id| !absent.contains(id.as_str()));
        for copy in skill.copies.iter_mut() {
            copy.agents.retain(|id| !absent.contains(id.as_str()));
        }
    }
}

pub fn hostname() -> String {
    static HOST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HOST.get_or_init(|| {
        std::process::Command::new("hostname")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "this machine".to_string())
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::{HookReadout, PluginReadout};
    use crate::model::{
        AgentKind, CopyPlace, McpServer, Severity, Skill, SkillCopy, SkillState, Transport,
    };
    use crate::platform::Os;
    use std::collections::BTreeMap;

    fn agent(id: &str, state: InstallState) -> Agent {
        Agent {
            id: id.into(),
            name: id.into(),
            kind: AgentKind::Cli,
            discontinued: false,
            roles: vec![AgentRole::Harness],
            hosts: None,
            no_own_counts: Vec::new(),
            state,
            binary: None,
            roots: Vec::new(),
            surfaces: Vec::new(),
            mcp_servers: Some(0),
            model_providers: None,
            skills: 0,
            plugins: None,
            hooks: None,
            mcp_shared: 0,
            skills_shared: 0,
            last_used: None,
            sessions: None,
            tokens: None,
            cost_usd: None,
        }
    }

    fn server(agent: &str, shared: bool) -> McpServer {
        McpServer {
            name: "shared-server".into(),
            id: "stdio:test-shared-server".into(),
            display_name: "shared-server".into(),
            subtitle: "shared-server".into(),
            agent: agent.into(),
            shared,
            transport: Transport::Stdio,
            command: None,
            args: Vec::new(),
            env: BTreeMap::new(),
            url: None,
            headers: BTreeMap::new(),
            enabled: true,
            divergent: Vec::new(),
            app: None,
            source: Provenance::new("~/.agents/mcp.json", None),
            snippet: "{\n  \"shared-server\": {}\n}".into(),
            normalised: None,
            redacted: Vec::new(),
            read_only: false,
            writable: false,
        }
    }

    fn skill(readers: &[&str]) -> Skill {
        let ids: Vec<String> = readers.iter().map(|id| id.to_string()).collect();
        Skill {
            name: "shared-skill".into(),
            description: None,
            state: SkillState::Shared,
            copies: vec![SkillCopy {
                dir: "~/.agents/skills/shared-skill".into(),
                real_path: "~/.agents/skills/shared-skill".into(),
                hash: "abc".into(),
                bytes: Some(1),
                agents: ids.clone(),
                owners: Vec::new(),
                is_symlink: false,
                place: Some(CopyPlace::Hub),
                valid: true,
                problem: None,
                mismatch: false,
                disabled: false,
                broken: false,
                removable: true,
            }],
            agents: ids,
            owners: Vec::new(),
            disabled_in: Vec::new(),
            installed_from: None,
            install_check: None,
            bytes: 1,
            lines: 1,
        }
    }

    /// The fixture home the scan seams read: Claude's own MCP file with one
    /// server, a Freebuff approval sidecar that names no server, and one skill.
    fn fixture_home(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let skill_dir = root.join(".claude/skills/fixture-skill");
        std::fs::create_dir_all(&skill_dir).expect("fixture directories");
        std::fs::write(
            root.join(".claude.json"),
            r#"{"mcpServers":{"fixture-mcp":{"command":"fixture-bin","args":["--flag"]}}}"#,
        )
        .expect("the fixture server config");
        std::fs::create_dir_all(root.join(".freebuff")).expect("the sidecar directory");
        std::fs::write(
            root.join(".freebuff/mcp.json"),
            r#"{"servers":{"fixture-id":{"configKey":"sandbox","enabled":true}}}"#,
        )
        .expect("the fixture approval sidecar");
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: fixture-skill\ndescription: The scan test reads this one.\n---\n\n# Fixture\n",
        )
        .expect("the fixture skill");
        root
    }

    #[test]
    fn a_whole_scan_reads_only_the_fixture_home() {
        let root = fixture_home("home");

        let snap = scan_in(&root);
        std::fs::remove_dir_all(&root).ok();

        // Every row must come from the fixture home. A row from the developer's
        // own machine would mean the seam leaked.
        assert!(
            snap.mcp.iter().all(|row| row.source.file.starts_with("~/")),
            "a row came from outside the fixture: {:?}",
            snap.mcp
                .iter()
                .map(|row| &row.source.file)
                .collect::<Vec<_>>()
        );
        let names: Vec<&str> = {
            let mut names: Vec<&str> = snap.mcp.iter().map(|row| row.name.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            names
        };
        assert_eq!(names, ["fixture-mcp"]);

        let row = snap
            .mcp
            .iter()
            .find(|row| row.agent == "claude")
            .expect("claude reads its own file");
        assert_eq!(row.source.file, "~/.claude.json");
        assert_eq!(row.command.as_deref(), Some("fixture-bin"));
        assert_eq!(row.args, vec!["--flag".to_string()]);

        let claude = snap
            .agents
            .iter()
            .find(|agent| agent.id == "claude")
            .expect("the agent row");
        assert_eq!(claude.mcp_servers, Some(1));
        assert_eq!(claude.skills, 1);

        let freebuff = snap
            .agents
            .iter()
            .find(|agent| agent.id == "freebuff")
            .expect("the Freebuff row");
        // The sidecar's approval entry is not a server: no row, and the count
        // is zero rather than one.
        assert_eq!(freebuff.mcp_servers, Some(0));
        assert!(
            snap.mcp
                .iter()
                .all(|row| row.source.file != "~/.freebuff/mcp.json")
        );

        let found = snap
            .skills
            .iter()
            .find(|skill| skill.name == "fixture-skill")
            .expect("the fixture skill");
        assert!(found.owners.contains(&"claude".to_string()));
        assert_eq!(snap.counters.skills, 1);
        assert_eq!(snap.counters.mcp_declarations, snap.mcp.len());
    }

    /// A scan reads only the running platform's path; the other two Desktop
    /// paths are pinned by the registry test and run in their own platform CI.
    #[test]
    fn a_whole_scan_reads_the_current_platforms_claude_desktop_config() {
        let relative = match crate::platform::Os::current() {
            crate::platform::Os::Macos => {
                "Library/Application Support/Claude/claude_desktop_config.json"
            }
            crate::platform::Os::Linux => ".config/Claude/claude_desktop_config.json",
            crate::platform::Os::Windows => "AppData/Roaming/Claude/claude_desktop_config.json",
        };
        let root = std::env::temp_dir().join(format!(
            "atb-scan-claude-desktop-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).expect("the Claude Desktop directory");
        std::fs::write(
            &path,
            r#"{"mcpServers":{"desktop-server":{"command":"desktop-runner","args":["--flag"],"env":{"DESKTOP_TOKEN":"sk-fixture-desktop-99001122"}}}}"#,
        )
        .expect("the Claude Desktop MCP config");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let row = snap
            .mcp
            .iter()
            .find(|row| row.name == "desktop-server")
            .expect("the Claude Desktop server row");
        assert_eq!(row.agent, "claude");
        assert!(!row.shared);
        assert!(row.source.file.ends_with(relative), "{}", row.source.file);
        assert!(row.source.file.starts_with("~/"), "{}", row.source.file);
        let claude = snap
            .agents
            .iter()
            .find(|agent| agent.id == "claude")
            .expect("the claude row");
        assert_eq!(claude.mcp_servers, Some(1));

        let finding = snap
            .findings
            .iter()
            .find(|finding| finding.kind == FindingKind::SecretInPlaintext)
            .expect("a plaintext secret finding");
        let remediation = finding.remediation.as_deref().unwrap_or_default();
        assert!(!remediation.contains("${"), "{remediation}");
        assert!(
            remediation.contains("Desktop Extension") || remediation.contains("keychain"),
            "{remediation}"
        );

        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(!serialized.contains("sk-fixture-desktop-99001122"));
        assert!(
            snap.mcp.iter().all(|row| row.source.file.starts_with("~/")),
            "a row came from outside the fixture: {:?}",
            snap.mcp
                .iter()
                .map(|row| &row.source.file)
                .collect::<Vec<_>>()
        );
    }

    /// One scratch home with a FreeMilk integration whose URL carries a
    /// credential, a FreeMilk skill of its own and a skill in the shared hub:
    /// the row, its provenance, the owned skill and the redaction all come out
    /// of one scan, and the token reaches nothing serialised. FreeMilk's
    /// registry paths are macOS-only, so the overlay declares a root and the
    /// sources under plain home paths. Its reach into the hub is asserted in
    /// the skills tests rather than here: a scan drops the readers of an agent
    /// it cannot find, and on Linux FreeMilk is not installed.
    #[test]
    fn a_whole_scan_reads_freemilk_integrations_and_skills_without_leaking_a_secret() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-freemilk-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let config = crate::paths::with_home(&root, crate::config::dir);
        std::fs::create_dir_all(&config).expect("the config directory");
        std::fs::write(
            config.join("registry.toml"),
            "[[agents]]\nid = \"freemilk\"\nname = \"FreeMilk\"\nroots = [\"~/.freemilk\"]\n\
             [[mcp]]\npath = \"~/.freemilk/integrations.json\"\nformat = \"freemilk_json\"\nkey = \"\"\nowners = [\"freemilk\"]\n\
             [[skills]]\npath = \"~/.freemilk/PCSkills\"\nowners = [\"freemilk\"]\n",
        )
        .expect("the overlay");
        let integrations = root.join(".freemilk/integrations.json");
        std::fs::create_dir_all(integrations.parent().unwrap()).expect("the FreeMilk directory");
        std::fs::write(
            &integrations,
            r#"[ { "id": "1", "name": "Linear", "isOn": true,
                 "kind": { "mcp": { "server": { "url": "https://user:sk-fixture-freemilk-11223344@mcp.example.invalid/mcp" } } } } ]"#,
        )
        .expect("the FreeMilk integrations file");
        let own_skill = root.join(".freemilk/PCSkills/demo");
        std::fs::create_dir_all(&own_skill).expect("the FreeMilk skill directory");
        std::fs::write(
            own_skill.join("SKILL.md"),
            "---\nname: demo\ndescription: FreeMilk fixture\n---\n# Demo\n",
        )
        .expect("the FreeMilk skill");
        let hub_skill = root.join(".agents/skills/shared-demo");
        std::fs::create_dir_all(&hub_skill).expect("the shared hub skill directory");
        std::fs::write(
            hub_skill.join("SKILL.md"),
            "---\nname: shared-demo\ndescription: shared fixture\n---\n# Shared\n",
        )
        .expect("the shared hub skill");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let freemilk = snap
            .agents
            .iter()
            .find(|agent| agent.id == "freemilk")
            .expect("the FreeMilk agent row");
        assert_eq!(freemilk.mcp_servers, Some(1));
        assert_eq!(freemilk.skills, 1, "the copy FreeMilk owns");

        let row = snap
            .mcp
            .iter()
            .find(|row| row.agent == "freemilk")
            .expect("the FreeMilk MCP row");
        assert_eq!(row.name, "Linear");
        assert!(!row.shared);
        assert_eq!(row.source.file, "~/.freemilk/integrations.json");
        assert!(row.source.line.is_some());
        assert!(!row.writable);
        assert!(row.redacted.is_empty());

        let demo = snap
            .skills
            .iter()
            .find(|skill| skill.name == "demo")
            .expect("the FreeMilk skill");
        assert!(demo.owners.iter().any(|agent| agent == "freemilk"));
        assert!(
            demo.copies
                .iter()
                .any(|copy| copy.dir.contains(".freemilk/PCSkills"))
        );
        let shared = snap
            .skills
            .iter()
            .find(|skill| skill.name == "shared-demo")
            .expect("the shared hub skill");
        assert!(
            shared.owners.is_empty(),
            "a hub skill belongs to no agent: {:?}",
            shared.owners
        );

        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(
            !serialized.contains("sk-fixture-freemilk-11223344"),
            "the fixture token reached the snapshot"
        );
    }

    #[test]
    fn a_whole_scan_reads_zero_defaults_overrides_and_no_secret() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-zero-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".config/zero")).expect("the Zero directory");
        std::fs::write(
            root.join(".config/zero/config.json"),
            r#"{
                "activeProvider": "main",
                "providers": [
                    { "name": "main", "baseURL": "https://api.example.com/v1", "authHeaderValue": "sk-fixture-zero-provider-99887766" }
                ],
                "mcp": { "servers": {
                    "probe": { "type": "stdio", "command": "echo", "args": ["hi"] },
                    "remote": { "type": "http", "url": "https://mcp.example.com/mcp", "headers": { "Authorization": "Bearer sk-fixture-zero-header-99887766" } }
                } }
            }"#,
        )
        .expect("the Zero config");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let rows: Vec<&crate::model::McpServer> =
            snap.mcp.iter().filter(|row| row.agent == "zero").collect();
        assert_eq!(rows.len(), 4, "{:?}", rows);
        let by_name = |name: &str| {
            rows.iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("missing {name}"))
        };
        assert!(by_name("exa").enabled);
        assert_eq!(by_name("exa").source.file, "~/.config/zero/config.json");
        assert!(!by_name("aimlapi").enabled);
        assert!(by_name("probe").enabled);
        assert!(by_name("remote").enabled);
        assert!(
            snap.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::SecretInPlaintext),
            "{:?}",
            snap.findings
        );
        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(
            !serialized.contains("sk-fixture-zero-provider-99887766"),
            "a Zero provider secret reached the snapshot"
        );
        assert!(
            !serialized.contains("sk-fixture-zero-header-99887766"),
            "a Zero header secret reached the snapshot"
        );
    }

    #[test]
    fn a_whole_scan_reads_zero_defaults_without_a_config_file() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-zero-absent-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".config/zero")).expect("the Zero root");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let rows: Vec<&crate::model::McpServer> =
            snap.mcp.iter().filter(|row| row.agent == "zero").collect();
        assert_eq!(rows.len(), 2, "{:?}", rows);
        let exa = rows.iter().find(|row| row.name == "exa").expect("exa");
        assert!(exa.enabled);
        assert_eq!(exa.url.as_deref(), Some("https://mcp.exa.ai/mcp"));
        let aimlapi = rows
            .iter()
            .find(|row| row.name == "aimlapi")
            .expect("aimlapi");
        assert!(!aimlapi.enabled);
        assert!(
            snap.agents.iter().any(|agent| agent.id == "zero"),
            "Zero is detected from its root"
        );
    }

    #[test]
    fn a_whole_scan_reads_cody_hocon_without_leaking_a_secret() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-cody-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".sourcegraph")).expect("the Cody directory");
        std::fs::write(
            root.join(".sourcegraph/cody_settings.json"),
            r#"
// Cody settings
cody.mcpServers {
  demo {
    command = "run"
    env { API_KEY = "sk-fixture-token-99887766" }
  }
}
"#,
        )
        .expect("the Cody settings file");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let cody = snap
            .agents
            .iter()
            .find(|agent| agent.id == "cody")
            .expect("the cody agent row");
        assert_eq!(cody.mcp_servers, Some(1));
        assert_eq!(cody.model_providers, None);
        let row = snap
            .mcp
            .iter()
            .find(|row| row.agent == "cody")
            .expect("the Cody MCP row");
        assert_eq!(row.source.file, "~/.sourcegraph/cody_settings.json");
        assert!(
            snap.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::SecretInPlaintext),
            "{:?}",
            snap.findings
        );
        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(
            !serialized.contains("sk-fixture-token-99887766"),
            "the fixture token reached the snapshot"
        );
    }

    #[test]
    fn a_whole_scan_attributes_t3_userdata_to_t3code_without_leaking_a_secret() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-t3code-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".t3/userdata/secrets")).expect("the T3 directory");
        std::fs::write(root.join(".t3/userdata/secrets/synthetic"), "opaque")
            .expect("the opaque secret fixture");
        std::fs::write(
            root.join(".t3/userdata/settings.json"),
            r#"{
  "mcpServers": {
    "supabase": {
      "enabled": true,
      "transport": {
        "type": "stdio",
        "command": "npx",
        "args": ["-y", "supabase-mcp"],
        "env": [{ "name": "SUPABASE_TOKEN", "value": "sk-fixture-token-99887766", "sensitive": true }]
      }
    },
    "linear": {
      "enabled": false,
      "url": "https://mcp.linear.app/mcp",
      "headers": { "X-Workspace": "${LINEAR_WORKSPACE}" }
    }
  }
}"#,
        )
        .expect("the T3 settings file");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let t3 = snap
            .agents
            .iter()
            .find(|agent| agent.id == "t3code")
            .expect("the t3code agent row");
        assert_eq!(t3.name, "T3 Code");
        assert_eq!(t3.mcp_servers, Some(2));
        let rows: Vec<_> = snap
            .mcp
            .iter()
            .filter(|row| row.agent == "t3code")
            .collect();
        assert_eq!(rows.len(), 2, "{:?}", snap.mcp);
        assert!(
            rows.iter()
                .all(|row| row.source.file == "~/.t3/userdata/settings.json")
        );
        assert!(!rows.iter().any(|row| row.name == "synthetic"));
        assert!(
            snap.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::SecretInPlaintext),
            "{:?}",
            snap.findings
        );
        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(
            !serialized.contains("sk-fixture-token-99887766"),
            "the fixture token reached the snapshot"
        );
    }

    #[test]
    fn a_whole_scan_reads_paseo_config_without_shared_skill_attribution_or_leaking_a_secret() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-paseo-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".paseo")).expect("the Paseo directory");
        std::fs::write(
            root.join(".paseo/config.json"),
            r#"{
  "pluginsEnabled": true,
  "pluginRegistries": {
    "https://plugins.example": { "authorization": "sk-fixture-token-99887766" }
  },
  "plugins": {
    "fixture-plugin": { "source": "directory", "path": "/tmp/fixture-plugin" }
  }
}"#,
        )
        .expect("the Paseo config");
        let skill_dir = root.join(".agents/skills/fixture-skill");
        std::fs::create_dir_all(&skill_dir).expect("the shared skill directory");
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: fixture-skill\ndescription: The scan test reads this one.\n---\n\n# Fixture\n",
        )
        .expect("the shared skill");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let paseo = snap
            .agents
            .iter()
            .find(|agent| agent.id == "paseo")
            .expect("the paseo agent row");
        assert_eq!(paseo.plugins, Some(1));
        assert_eq!(paseo.model_providers, None);
        let plugin = snap
            .plugins
            .iter()
            .find(|plugin| plugin.agent == "paseo")
            .expect("the Paseo plugin row");
        assert_eq!(plugin.source.file, "~/.paseo/config.json");
        // Paseo installs bundled skills into this hub for hosted agents; it does
        // not read user skills there, so it must not be attributed to the row.
        let skill = snap
            .skills
            .iter()
            .find(|skill| skill.name == "fixture-skill")
            .expect("the shared skill");
        assert!(
            !skill.agents.contains(&"paseo".to_string()),
            "paseo is not a reader of the skill: {:?}",
            skill.agents
        );
        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(
            !serialized.contains("sk-fixture-token-99887766"),
            "the fixture token reached the snapshot"
        );
    }

    #[test]
    fn malformed_paseo_config_is_a_finding_and_unknown_plugins() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-paseo-bad-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".paseo")).expect("the Paseo directory");
        std::fs::write(root.join(".paseo/config.json"), r#"{ "plugins": "#)
            .expect("the malformed Paseo config");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let paseo = snap
            .agents
            .iter()
            .find(|agent| agent.id == "paseo")
            .expect("the paseo agent row");
        assert_eq!(paseo.plugins, None);
        assert!(
            snap.findings.iter().any(|finding| {
                finding.kind == FindingKind::ConfigUnparseable
                    && finding.severity == Severity::Blocker
                    && finding.evidence.file == "~/.paseo/config.json"
            }),
            "{:?}",
            snap.findings
        );
    }

    /// A scoped scan reads exactly the surface it names: the full scan's rows
    /// where scoped, nothing elsewhere, and detection in every case.
    #[test]
    fn a_scoped_scan_reads_only_its_surface() {
        let root = fixture_home("scoped");

        let full = scan_in(&root);

        let mcp = scan_in_with(&root, ReadScope::MCP);
        assert_eq!(mcp.mcp.len(), full.mcp.len());
        assert_eq!(
            serde_json::to_value(&mcp.mcp).expect("the MCP rows serialise"),
            serde_json::to_value(&full.mcp).expect("the MCP rows serialise"),
        );
        assert!(mcp.skills.is_empty() && mcp.built_in_skills.is_empty());
        assert!(mcp.providers.is_empty() && mcp.plugins.is_empty() && mcp.hooks.is_empty());

        let skills = scan_in_with(&root, ReadScope::SKILLS);
        assert_eq!(
            serde_json::to_value(&skills.skills).expect("the skill rows serialise"),
            serde_json::to_value(&full.skills).expect("the skill rows serialise"),
        );
        assert_eq!(
            serde_json::to_value(&skills.built_in_skills).expect("the built-in rows serialise"),
            serde_json::to_value(&full.built_in_skills).expect("the built-in rows serialise"),
        );
        assert!(skills.mcp.is_empty());

        let none = scan_in_with(&root, ReadScope::NONE);
        assert!(!none.agents.is_empty(), "detection still runs");
        assert!(
            none.mcp.is_empty()
                && none.skills.is_empty()
                && none.built_in_skills.is_empty()
                && none.providers.is_empty()
                && none.plugins.is_empty()
                && none.hooks.is_empty(),
            "a NONE scan read a surface"
        );

        std::fs::remove_dir_all(&root).ok();
    }

    /// Scheduling must not change the answer: a concurrent scan serialises to
    /// the same snapshot fields as the same readers run one after another.
    #[test]
    fn concurrent_readers_produce_the_same_snapshot() {
        let root = fixture_home("concurrent");
        std::fs::write(
            root.join(".claude/settings.json"),
            r#"{"enabledPlugins":{"fixture-plugin@marketplace":true},"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo fixture"}]}]}}"#,
        )
        .expect("the fixture settings");
        std::fs::create_dir_all(root.join(".codex")).expect("the codex directory");
        std::fs::write(
            root.join(".codex/config.toml"),
            "model_provider = \"corp\"\nmodel = \"corp-1\"\n\n[model_providers.corp]\nname = \"Corp\"\nbase_url = \"https://llm.corp.example/v1/\"\nwire_api = \"chat\"\n",
        )
        .expect("the fixture provider config");

        // The pre-099 shape: every reader on this thread, sharing one cache.
        let sequential = crate::paths::with_home(&root, || {
            let tables = crate::registry::tables_in(&crate::config::dir());
            let files = crate::cache::FileCache::default();
            let agents = detect::detect_all(&tables, None);
            let (skills, builtin) = skills::read_skills(&tables);
            assemble(
                agents,
                Readouts {
                    mcp: mcp::read_all_with(&tables, &files),
                    skills,
                    builtin,
                    providers: providers::read_all_with(&tables, &files),
                    extensions: ExtensionReadout {
                        plugins: extensions::read_plugins_with(&tables, &files),
                        hooks: extensions::read_hooks_with(&tables, &files),
                    },
                },
                Ignores {
                    entries: Vec::new(),
                    problem: None,
                },
                tables.problems().to_vec(),
                Vec::new(),
                None,
                Instant::now(),
            )
        });

        let concurrent = scan_in(&root);
        std::fs::remove_dir_all(&root).ok();

        // The pure data, not the clock: duration_ms and generated_at differ.
        let fields = |snap: &Snapshot| {
            serde_json::json!({
                "mcp": snap.mcp,
                "skills": snap.skills,
                "built_in_skills": snap.built_in_skills,
                "providers": snap.providers,
                "plugins": snap.plugins,
                "hooks": snap.hooks,
                "findings": snap.findings,
            })
        };
        assert_eq!(fields(&concurrent), fields(&sequential));
    }

    #[test]
    fn a_whole_scan_reads_plugins_and_hooks_from_the_fixture_home() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-extensions-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".claude")).expect("claude dir");
        std::fs::write(
            root.join(".claude/settings.json"),
            r#"{"enabledPlugins":{"fixture-plugin@marketplace":true},"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo sk-test-only"}]}]}}"#,
        )
        .expect("claude settings");
        std::fs::create_dir_all(root.join(".codex")).expect("codex dir");
        std::fs::write(
            root.join(".codex/config.toml"),
            "[plugins.\"pdf@openai-bundled\"]\nenabled = true\n",
        )
        .expect("codex config");

        let snap = scan_in(&root);
        std::fs::remove_dir_all(&root).ok();

        assert!(
            snap.plugins
                .iter()
                .all(|row| row.source.file.starts_with("~/")),
            "a plugin row came from outside the fixture home"
        );
        assert!(
            snap.hooks
                .iter()
                .all(|row| row.source.file.starts_with("~/")),
            "a hook row came from outside the fixture home"
        );

        let claude = snap
            .agents
            .iter()
            .find(|agent| agent.id == "claude")
            .expect("the Claude row");
        assert_eq!(claude.plugins, Some(1));
        assert_eq!(claude.hooks, Some(1));

        let codex = snap
            .agents
            .iter()
            .find(|agent| agent.id == "codex")
            .expect("the Codex row");
        assert_eq!(codex.plugins, Some(1));
        assert_eq!(codex.hooks, Some(0));

        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(
            !serialized.contains("sk-test-only"),
            "the fixture token leaked"
        );
    }

    /// Copilot CLI and the GitHub Copilot app share `~/.copilot` and
    /// `~/.agents/skills`; the app's shipped skills stay built-in rows.
    #[test]
    fn a_whole_scan_reads_copilot_cli_and_app_config() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-copilot-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".copilot")).expect("copilot dir");
        // Canonicalise so a symlinked temp root (`/var` → `/private/var` on
        // macOS) matches the canonical paths real skill copies carry.
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        std::fs::write(
            root.join(".copilot/mcp-config.json"),
            r#"{"mcpServers":{"context7":{"url":"https://context7.example.invalid/mcp","headers":{"Authorization":"Bearer sk-test-copilot-mcp"}}}}"#,
        )
        .expect("copilot mcp");
        let shared = root.join(".agents/skills/shared-skill");
        std::fs::create_dir_all(&shared).expect("shared skill dir");
        std::fs::write(
            shared.join("SKILL.md"),
            "---\nname: shared-skill\ndescription: shared fixture\n---\nAPI_KEY: sk-test-copilot-skill\n",
        )
        .expect("shared skill");
        let app_rel = match Os::current() {
            Os::Linux => ".local/share/com.github.githubapp/app-skills/af",
            Os::Macos => "Library/Application Support/com.github.githubapp/app-skills/af",
            Os::Windows => "AppData/Roaming/com.github.githubapp/app-skills/af",
        };
        let builtin = root.join(app_rel);
        std::fs::create_dir_all(&builtin).expect("app builtin dir");
        std::fs::write(
            builtin.join("SKILL.md"),
            "---\nname: af\ndescription: app bundled fixture\n---\n# AF\n",
        )
        .expect("app builtin");

        let snap = scan_in(&root);
        std::fs::remove_dir_all(&root).ok();

        let copilot = snap
            .agents
            .iter()
            .find(|agent| agent.id == "copilot")
            .expect("the Copilot row");
        assert_eq!(copilot.mcp_servers, Some(1));

        let mcp = snap
            .mcp
            .iter()
            .find(|row| row.name == "context7")
            .expect("the shared context7 server");
        assert_eq!(mcp.agent, "copilot");
        assert_eq!(mcp.source.file, "~/.copilot/mcp-config.json");

        let builtin_row = snap
            .built_in_skills
            .iter()
            .find(|skill| skill.name == "af")
            .expect("the app built-in");
        assert_eq!(builtin_row.agent, "copilot");
        assert!(
            builtin_row
                .dir
                .contains("com.github.githubapp/app-skills/af")
        );
        assert!(
            !snap.skills.iter().any(|skill| skill.name == "af"),
            "the app built-in must not be an installed copy"
        );

        let shared = snap
            .skills
            .iter()
            .find(|skill| skill.name == "shared-skill")
            .expect("the shared skill");
        assert!(shared.agents.iter().any(|agent| agent == "copilot"));

        assert!(snap.mcp.iter().all(|row| row.source.file.starts_with("~/")));
        assert!(snap.skills.iter().all(|skill| {
            skill
                .copies
                .iter()
                .all(|copy| copy.dir.starts_with("~/") && copy.real_path.starts_with("~/"))
        }));
        // A built-in source may now sit outside $HOME (FreeMilk's library is
        // inside its app bundle), so the home check is Copilot's own rows.
        assert!(
            snap.built_in_skills
                .iter()
                .filter(|skill| skill.agent == "copilot")
                .all(|skill| skill.dir.starts_with("~/"))
        );

        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(!serialized.contains("sk-test-copilot-mcp"));
        assert!(!serialized.contains("sk-test-copilot-skill"));
    }

    /// The shared Copilot store and VS Code's installed.json are both read,
    /// and a fixture token in a plugin name is redacted before serialization.
    #[test]
    fn a_whole_scan_reads_copilot_and_vscode_plugin_stores() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-plugins-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".copilot/installed-plugins/acme/demo"))
            .expect("copilot plugin dir");
        std::fs::write(
            root.join(".copilot/installed-plugins/acme/demo/plugin.json"),
            "{}",
        )
        .expect("copilot plugin manifest");
        std::fs::create_dir_all(root.join(".vscode/agent-plugins")).expect("vscode plugin dir");
        std::fs::write(
            root.join(".vscode/agent-plugins/installed.json"),
            r#"{"version":1,"installed":[{"name":"sk-test-vscode-plugin","pluginUri":"file:///nowhere/sk-test-vscode-plugin","marketplace":"fixture-market"}]}"#,
        )
        .expect("vscode installed manifest");

        let snap = scan_in(&root);
        std::fs::remove_dir_all(&root).ok();

        let copilot = snap
            .plugins
            .iter()
            .find(|row| row.agent == "copilot")
            .expect("the Copilot plugin row");
        assert_eq!(copilot.name, "demo");
        assert_eq!(copilot.marketplace.as_deref(), Some("acme"));
        let vscode = snap
            .plugins
            .iter()
            .find(|row| row.agent == "vscode")
            .expect("the VS Code plugin row");
        assert_eq!(vscode.marketplace.as_deref(), Some("fixture-market"));

        for id in ["copilot", "vscode"] {
            let agent = snap
                .agents
                .iter()
                .find(|agent| agent.id == id)
                .expect("the agent row");
            assert_eq!(agent.plugins, Some(1), "{id}");
        }
        assert!(
            snap.plugins
                .iter()
                .all(|row| row.source.file.starts_with("~/")),
            "a plugin row came from outside the fixture home"
        );
        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(!serialized.contains("sk-test-vscode-plugin"));
    }

    /// Two agents declaring one endpoint in two spellings are configured
    /// with one provider: the normalised endpoint is the identifier, and
    /// the grouping happens once, in the core.
    #[test]
    fn a_whole_scan_groups_providers_by_endpoint() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-providers-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".codex")).expect("codex dir");
        std::fs::write(
            root.join(".codex/config.toml"),
            "model_provider = \"corp\"\nmodel = \"corp-1\"\n\n[model_providers.corp]\nname = \"Corp\"\nbase_url = \"https://llm.corp.example/v1/\"\nwire_api = \"chat\"\nenv_key = \"CORP_KEY\"\n",
        )
        .expect("codex provider config");
        std::fs::create_dir_all(root.join(".config/opencode")).expect("opencode dir");
        std::fs::write(
            root.join(".config/opencode/opencode.json"),
            r#"{"provider":{"corp":{"name":"Corp","npm":"@ai-sdk/openai-compatible","options":{"baseURL":"https://LLM.corp.example:443/v1/chat/completions","apiKey":"{env:CORP_KEY}"},"models":{"corp-1":{}}}},"model":"corp/corp-1"}"#,
        )
        .expect("opencode provider config");

        let snap = scan_in(&root);
        std::fs::remove_dir_all(&root).ok();

        assert_eq!(snap.counters.model_providers, 1, "{:?}", snap.providers);
        assert_eq!(snap.counters.provider_declarations, 2);
        let provider = &snap.providers[0];
        assert_eq!(
            provider.endpoint.as_deref(),
            Some("https://llm.corp.example")
        );
        assert_eq!(provider.agents, ["codex", "opencode"]);
        for id in ["codex", "opencode"] {
            let agent = snap
                .agents
                .iter()
                .find(|agent| agent.id == id)
                .expect("the agent row");
            assert_eq!(agent.model_providers, Some(1), "{id}");
        }
        // The env template is a reference, not a plaintext credential.
        assert!(
            !snap
                .findings
                .iter()
                .any(|f| f.kind == FindingKind::SecretInPlaintext && f.title.contains("Corp")),
            "{:?}",
            snap.findings
        );
    }

    /// gptme's config declarations merge before its credentials store, so the
    /// row keeps the local override as its source and the stored key only
    /// fills the auth it did not declare. One provider, one declaration.
    #[test]
    fn a_whole_scan_merges_gptme_config_and_credentials() {
        use crate::model::ProviderAuth;
        let root = std::env::temp_dir().join(format!(
            "atb-scan-gptme-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".config/gptme")).expect("gptme dir");
        std::fs::write(
            root.join(".config/gptme/config.toml"),
            "[models]\ndefault = \"vllm-local/llama3.1-8b\"\n\n[[providers]]\nname = \"vllm-local\"\nbase_url = \"https://vllm.example/v1\"\n",
        )
        .expect("gptme base config");
        std::fs::write(
            root.join(".config/gptme/config.local.toml"),
            "[[providers]]\nname = \"vllm-local\"\nbase_url = \"http://localhost:8000/v1\"\n",
        )
        .expect("gptme local config");
        std::fs::write(
            root.join(".config/gptme/credentials.toml"),
            "[providers]\nvllm-local = \"sk-fixture-token-99887766\"\n",
        )
        .expect("gptme credentials");

        let snap = scan_in(&root);
        std::fs::remove_dir_all(&root).ok();

        let providers: Vec<_> = snap
            .providers
            .iter()
            .filter(|provider| provider.agents.iter().any(|agent| agent == "gptme"))
            .collect();
        assert_eq!(providers.len(), 1, "{:?}", snap.providers);
        assert_eq!(
            providers[0].endpoint.as_deref(),
            Some("http://localhost:8000")
        );
        assert_eq!(
            providers[0].declarations.len(),
            1,
            "{:?}",
            providers[0].declarations
        );
        let decl = &providers[0].declarations[0];
        assert_eq!(
            decl.source.file, "~/.config/gptme/config.local.toml",
            "the config declaration, not the credentials store, is the row's source"
        );
        assert_eq!(decl.auth, ProviderAuth::ApiKey);
        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(
            !serialized.contains("sk-fixture-token-99887766"),
            "{serialized}"
        );
    }

    /// `config.runtime.toml` is declared as a provider source: a key only it
    /// sets still produces the row and the plaintext-credential finding.
    #[test]
    fn a_whole_scan_reads_gptme_runtime_defaults() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-gptme-runtime-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".config/gptme")).expect("gptme dir");
        std::fs::write(
            root.join(".config/gptme/config.runtime.toml"),
            "[env]\nOPENROUTER_API_KEY = \"sk-fixture-token-99887766\"\n",
        )
        .expect("gptme runtime config");

        let snap = scan_in(&root);
        std::fs::remove_dir_all(&root).ok();

        let providers: Vec<_> = snap
            .providers
            .iter()
            .filter(|provider| provider.agents.iter().any(|agent| agent == "gptme"))
            .collect();
        assert_eq!(providers.len(), 1, "{:?}", snap.providers);
        assert_eq!(
            providers[0].endpoint.as_deref(),
            Some("https://openrouter.ai/api")
        );
        assert!(
            snap.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::SecretInPlaintext),
            "{:?}",
            snap.findings
        );
        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(
            !serialized.contains("sk-fixture-token-99887766"),
            "{serialized}"
        );
    }

    /// gptme's `[mcp] enabled` defaults to false and gates all of its MCP
    /// rows. The strongest user layer that declares it wins (local over main
    /// over runtime), and a per-server `enabled = true` cannot open the gate.
    #[test]
    fn a_whole_scan_applies_gptme_mcp_global_switch() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-gptme-mcp-gate-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".config/gptme")).expect("gptme dir");
        std::fs::create_dir_all(root.join(".cursor")).expect("cursor dir");
        std::fs::write(
            root.join(".cursor/mcp.json"),
            r#"{"mcpServers":{"shared":{"command":"run"}}}"#,
        )
        .expect("cursor mcp");
        let servers = "[[mcp.servers]]\nname = \"time\"\nenabled = true\ncommand = \"uvx\"\nargs = [\"mcp-server-time\"]\n";
        std::fs::write(root.join(".config/gptme/config.toml"), servers).expect("main config");

        let enabled = |snap: &crate::model::Snapshot, name: &str, shared: bool| {
            snap.mcp
                .iter()
                .find(|row| row.agent == "gptme" && row.name == name && row.shared == shared)
                .unwrap_or_else(|| panic!("gptme {name} row (shared={shared})"))
                .enabled
        };

        let snap = scan_in(&root);
        assert!(!enabled(&snap, "time", false), "default gate is off");
        assert!(
            !enabled(&snap, "shared", true),
            "imported servers obey the gate"
        );

        std::fs::write(
            root.join(".config/gptme/config.toml"),
            format!("[mcp]\nenabled = true\n\n{servers}"),
        )
        .expect("gate on");
        let snap = scan_in(&root);
        assert!(enabled(&snap, "time", false));
        assert!(enabled(&snap, "shared", true));

        std::fs::write(
            root.join(".config/gptme/config.local.toml"),
            "[mcp]\nauto_start = true\n",
        )
        .expect("local without gate");
        let snap = scan_in(&root);
        assert!(
            enabled(&snap, "time", false),
            "an undeclared local gate inherits main"
        );

        std::fs::write(
            root.join(".config/gptme/config.local.toml"),
            "[mcp]\nenabled = false\n",
        )
        .expect("local gate off");
        let snap = scan_in(&root);
        assert!(!enabled(&snap, "time", false), "local overrides main");

        std::fs::remove_file(root.join(".config/gptme/config.local.toml")).ok();
        std::fs::write(root.join(".config/gptme/config.toml"), servers).expect("main again");
        std::fs::write(
            root.join(".config/gptme/config.runtime.toml"),
            "[mcp]\nenabled = true\n",
        )
        .expect("runtime gate on");
        let snap = scan_in(&root);
        assert!(
            enabled(&snap, "time", false),
            "runtime supplies a default gate"
        );

        std::fs::write(
            root.join(".config/gptme/config.toml"),
            format!("[mcp]\nenabled = false\n\n{servers}"),
        )
        .expect("main overrides runtime");
        let snap = scan_in(&root);
        assert!(!enabled(&snap, "time", false), "main overrides runtime");

        std::fs::remove_dir_all(&root).ok();
    }

    /// OpenCode V2 nests servers under `mcp.servers`, with `timeout` beside
    /// them. The wrapper and the timeout setting are not servers.
    #[test]
    fn a_whole_scan_reads_opencode_mcp_under_servers() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-opencode-mcp-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".config/opencode")).expect("opencode dir");
        std::fs::write(
            root.join(".config/opencode/opencode.json"),
            r#"{"mcp":{"timeout":{"catalog":30000},"servers":{"chrome-devtools":{"type":"local","command":["npx","-y","chrome-devtools-mcp@latest"],"disabled":true},"context7":{"type":"local","command":["npx","-y","@upstash/context7-mcp"]}}}}"#,
        )
        .expect("the V2 config");

        let snap = scan_in(&root);
        std::fs::remove_dir_all(&root).ok();

        let mut names: Vec<&str> = snap
            .mcp
            .iter()
            .filter(|row| row.agent == "opencode")
            .map(|row| row.name.as_str())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["chrome-devtools", "context7"]);

        let disabled = snap
            .mcp
            .iter()
            .find(|row| row.name == "chrome-devtools")
            .expect("the disabled server");
        assert!(!disabled.enabled, "`disabled` is the V2 switch");
    }

    /// OpenCode V2 still reads V1 files, where servers sit directly under `mcp`,
    /// and a file can mix V1 entries with V2's `servers` map and `timeout`.
    #[test]
    fn a_whole_scan_reads_opencode_v1_and_mixed_mcp() {
        let root = std::env::temp_dir().join(format!(
            "atb-scan-opencode-mcp-v1-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".config/opencode")).expect("opencode dir");
        std::fs::write(
            root.join(".config/opencode/opencode.json"),
            r#"{"mcp":{"brave-search":{"type":"local","command":["npx","-y","@modelcontextprotocol/server-brave-search"],"enabled":false},"context7":{"type":"remote","url":"https://mcp.context7.com/mcp"},"servers":{},"timeout":{"catalog":30000}}}"#,
        )
        .expect("the V1 config");

        let snap = scan_in(&root);
        std::fs::remove_dir_all(&root).ok();

        let mut names: Vec<&str> = snap
            .mcp
            .iter()
            .filter(|row| row.agent == "opencode")
            .map(|row| row.name.as_str())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["brave-search", "context7"]);

        let disabled = snap
            .mcp
            .iter()
            .find(|row| row.name == "brave-search")
            .expect("the disabled V1 server");
        assert!(!disabled.enabled, "`enabled: false` is the V1 switch");
        assert!(
            snap.mcp
                .iter()
                .all(|row| row.name != "servers" && row.name != "timeout"),
            "the wrapper and timeout setting are not servers"
        );
    }

    #[test]
    fn assembling_a_scan_sets_counts_and_drops_absent_reads() {
        let agents = vec![
            agent("a", InstallState::Installed),
            agent("gone", InstallState::NotFound),
        ];
        let mcp = McpReadout {
            servers: vec![server("a", false), server("gone", true)],
            findings: vec![
                Finding::new(
                    FindingCategory::Agent,
                    FindingKind::SecretInPlaintext,
                    "a: secret",
                    "d",
                    Provenance::new("~/.a", None),
                    None,
                )
                .about(["a"]),
            ],
            probes: Vec::new(),
            unknown: Vec::new(),
        };
        let skills = SkillsReadout {
            skills: vec![skill(&["a", "gone"])],
            findings: Vec::new(),
            probes: Vec::new(),
        };

        let snap = assemble(
            agents,
            Readouts {
                mcp,
                skills,
                builtin: skills::BuiltInReadout {
                    skills: Vec::new(),
                    findings: Vec::new(),
                    probes: Vec::new(),
                },
                providers: ProviderReadout {
                    providers: Vec::new(),
                    declarations: Vec::new(),
                    findings: Vec::new(),
                    probes: Vec::new(),
                    unknown: Vec::new(),
                },
                extensions: ExtensionReadout {
                    plugins: PluginReadout {
                        plugins: Vec::new(),
                        findings: Vec::new(),
                        probes: Vec::new(),
                        unknown: Vec::new(),
                    },
                    hooks: HookReadout {
                        hooks: Vec::new(),
                        findings: Vec::new(),
                        probes: Vec::new(),
                        unknown: Vec::new(),
                    },
                },
            },
            Ignores {
                entries: Vec::new(),
                problem: None,
            },
            Vec::new(),
            Vec::new(),
            None,
            Instant::now(),
        );

        assert_eq!(snap.agents[0].mcp_servers, Some(1));
        assert_eq!(snap.agents[0].mcp_shared, 0);
        assert_eq!(snap.agents[0].skills, 0, "the skill has no owner");
        assert_eq!(snap.agents[0].skills_shared, 1);
        assert_eq!(snap.mcp.len(), 1, "the absent agent's shared row is gone");
        assert_eq!(snap.skills[0].agents, ["a"]);
        assert_eq!(snap.counters.agents, 2);
        assert_eq!(snap.counters.mcp_declarations, 1);
        assert_eq!(snap.counters.skills, 1);
        assert_eq!(snap.counters.findings, 1);
        assert_eq!(snap.counters.credentials, 1);
        assert_eq!(snap.counters.broken, 0);
        assert_eq!(snap.generated_at.len(), 20);
    }

    /// Two aliases of one endpoint are one server in the counter and two
    /// declarations; `Agent.mcp_servers` still counts declarations.
    #[test]
    fn the_mcp_server_counter_counts_unique_identities_not_names() {
        let mut first = server("a", false);
        first.name = "Context7".into();
        second_alias(&mut first);
        let mut second = server("a", false);
        second.name = "context7".into();
        second_alias(&mut second);
        let agents = vec![agent("a", InstallState::Installed)];
        let mcp = McpReadout {
            servers: vec![first, second],
            findings: Vec::new(),
            probes: Vec::new(),
            unknown: Vec::new(),
        };
        let snap = assemble(
            agents,
            Readouts {
                mcp,
                skills: SkillsReadout {
                    skills: Vec::new(),
                    findings: Vec::new(),
                    probes: Vec::new(),
                },
                builtin: skills::BuiltInReadout {
                    skills: Vec::new(),
                    findings: Vec::new(),
                    probes: Vec::new(),
                },
                providers: ProviderReadout {
                    providers: Vec::new(),
                    declarations: Vec::new(),
                    findings: Vec::new(),
                    probes: Vec::new(),
                    unknown: Vec::new(),
                },
                extensions: ExtensionReadout {
                    plugins: PluginReadout {
                        plugins: Vec::new(),
                        findings: Vec::new(),
                        probes: Vec::new(),
                        unknown: Vec::new(),
                    },
                    hooks: HookReadout {
                        hooks: Vec::new(),
                        findings: Vec::new(),
                        probes: Vec::new(),
                        unknown: Vec::new(),
                    },
                },
            },
            Ignores {
                entries: Vec::new(),
                problem: None,
            },
            Vec::new(),
            Vec::new(),
            None,
            Instant::now(),
        );
        assert_eq!(snap.counters.mcp_servers, 1);
        assert_eq!(snap.counters.mcp_declarations, 2);
        assert_eq!(snap.agents[0].mcp_servers, Some(2));
    }

    /// Give a test row one shared identity, so two spellings name one server.
    fn second_alias(row: &mut McpServer) {
        row.id = "remote:alias".into();
    }

    #[test]
    fn an_absent_agent_keeps_no_shared_reads() {
        let agents = vec![
            agent("owner", InstallState::Installed),
            agent("reader", InstallState::ConfigOnly),
            agent("gone", InstallState::NotFound),
        ];
        let mut mcp = McpReadout {
            servers: vec![
                server("owner", false),
                server("reader", true),
                server("gone", true),
            ],
            findings: Vec::new(),
            probes: Vec::new(),
            unknown: Vec::new(),
        };
        let mut skills = SkillsReadout {
            skills: vec![skill(&["reader", "gone"])],
            findings: Vec::new(),
            probes: Vec::new(),
        };

        forget_readers_that_are_absent(&agents, &mut mcp, &mut skills);

        // Config only still loads the files it reads; not found loads none.
        let kept: Vec<&str> = mcp.servers.iter().map(|s| s.agent.as_str()).collect();
        assert_eq!(kept, ["owner", "reader"]);
        assert_eq!(skills.skills[0].agents, ["reader"]);
        assert_eq!(skills.skills[0].copies[0].agents, ["reader"]);
    }

    fn scratch_home(tag: &str) -> std::path::PathBuf {
        let home = std::env::temp_dir().join(format!(
            "atb-scan-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).expect("the scratch home");
        home
    }

    /// A persisted ignore is user intent, not a severity: the row keeps its
    /// severity, but the counters and the exit code no longer see it.
    #[test]
    fn an_ignored_finding_leaves_the_active_counts_and_exit_code() {
        let home = scratch_home("ignored");
        let skill = home.join(".claude/skills/leaky");
        std::fs::create_dir_all(&skill).expect("the skill directory");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: leaky\ndescription: A skill with one literal key.\n---\n\nAPI_KEY: sk-live-99887766\n",
        )
        .expect("the skill");

        let first = scan_in(&home);
        let secret = first
            .findings
            .iter()
            .find(|finding| finding.kind == FindingKind::SecretInPlaintext)
            .expect("the literal key is a finding");
        let id = secret.id.clone();
        assert_eq!(
            first.counters.credentials, 1,
            "the secret is the only blocker"
        );
        assert_eq!(first.counters.broken, 0);

        let store = home.join(".config/agent-toolbox/ignored.toml");
        std::fs::create_dir_all(store.parent().unwrap()).expect("the config directory");
        std::fs::write(
            &store,
            format!("[[ignored]]\nid = \"{id}\"\ntitle = \"ignored\"\nfile = \"\"\n"),
        )
        .expect("the ignore store");

        let second = scan_in(&home);

        let again = second
            .findings
            .iter()
            .find(|finding| finding.id == id)
            .expect("an ignored finding stays in the list");
        assert!(again.ignored);
        assert_eq!(
            again.severity,
            Severity::Blocker,
            "ignoring never changes the severity"
        );
        assert_eq!(second.counters.findings, first.counters.findings - 1);
        assert_eq!(second.counters.ignored, 1);
        assert_eq!(second.counters.credentials, 0);
        assert_eq!(second.exit_code(), 0);
        assert_eq!(second.ignored_findings[0].id, id);

        let _ = std::fs::remove_dir_all(&home);
    }

    /// A store that does not parse suppresses nothing: every finding stays
    /// active and the scan says the file was unreadable.
    #[test]
    fn a_malformed_ignore_store_is_an_unreadable_probe() {
        let home = scratch_home("malformed-ignore");
        let skill = home.join(".claude/skills/leaky");
        std::fs::create_dir_all(&skill).expect("the skill directory");
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: leaky\ndescription: A skill with one literal key.\n---\n\nAPI_KEY: sk-live-99887766\n",
        )
        .expect("the skill");
        let store = home.join(".config/agent-toolbox/ignored.toml");
        std::fs::create_dir_all(store.parent().unwrap()).expect("the config directory");
        std::fs::write(&store, "[[ignored\n").expect("the broken store");

        let snap = scan_in(&home);

        assert!(snap.findings.iter().all(|finding| !finding.ignored));
        assert!(snap.ignored_findings.is_empty());
        assert!(
            snap.probes
                .iter()
                .any(|probe| probe.label == "Ignored findings"
                    && probe.result == ProbeResult::Unreadable
                    && probe.detail.is_some())
        );

        let _ = std::fs::remove_dir_all(&home);
    }

    /// An overlay edit that did not apply is a finding, with its line: the
    /// user must not have to guess whether registry.toml was read.
    #[test]
    fn a_broken_registry_overlay_becomes_findings() {
        let home = std::env::temp_dir().join(format!(
            "atb-scan-registry-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        let dir = home.join(".config/agent-toolbox");
        std::fs::create_dir_all(&dir).expect("fixture directories");

        std::fs::write(dir.join("registry.toml"), "[[skills]\npath = ").expect("a broken overlay");
        let snap = scan_in(&home);
        let broken: Vec<&Finding> = snap
            .findings
            .iter()
            .filter(|finding| finding.kind == FindingKind::RegistryUnparseable)
            .collect();
        assert_eq!(broken.len(), 1, "one finding for one unreadable file");
        assert_eq!(broken[0].severity, Severity::Attention);
        assert!(broken[0].evidence.line.is_some(), "the line is named");

        std::fs::write(
            dir.join("registry.toml"),
            "[[skills]]\npath = \"/etc/skills\"\nowners = [\"claude\"]\n",
        )
        .expect("a refused overlay");
        let snap = scan_in(&home);
        let refused: Vec<&Finding> = snap
            .findings
            .iter()
            .filter(|finding| finding.kind == FindingKind::RegistryEntryRefused)
            .collect();
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].evidence.line, Some(1));

        std::fs::write(
            dir.join("registry.toml"),
            "[[usage_aliases]]\nfrom = \"x\"\nto = \"nobody\"\n",
        )
        .expect("a refused usage alias");
        let snap = scan_in(&home);
        let refused: Vec<&Finding> = snap
            .findings
            .iter()
            .filter(|finding| finding.kind == FindingKind::RegistryEntryRefused)
            .collect();
        assert_eq!(refused.len(), 1, "one finding for one refused alias");
        assert_eq!(refused[0].severity, Severity::Attention);
        assert_eq!(refused[0].evidence.line, Some(1));
        std::fs::remove_dir_all(&home).ok();
    }

    /// Both LM Studio apps share one home: the root mcp.json is attributed to
    /// both rows, Bionic's ng-mcp.json and provider file to Bionic alone, the
    /// user skill folder to LM Studio with Bionic as a reader, and the two
    /// built-in skill bundles are reported apart from installed skills.
    #[test]
    fn a_whole_scan_attributes_lmstudio_and_bionic_configs() {
        let home = scratch_home("lmstudio");
        std::fs::create_dir_all(home.join(".lmstudio/apps/bionic/.internal/skills/bionic-builtin"))
            .expect("bionic builtin dir");
        std::fs::create_dir_all(home.join(".lmstudio/.internal/skills/lm-builtin"))
            .expect("lmstudio builtin dir");
        std::fs::create_dir_all(home.join(".lmstudio/skills/user-skill")).expect("user skill dir");
        std::fs::write(
            home.join(".lmstudio/mcp.json"),
            r#"{"mcpServers":{"shared-lm":{"command":"npx","args":["shared-mcp"]}}}"#,
        )
        .expect("shared mcp.json");
        std::fs::write(
            home.join(".lmstudio/apps/bionic/.internal/ng-mcp.json"),
            r#"{"servers":[{"id":"1","name":"Exa","enabled":true,"connection":{"type":"streamableHttp","url":"https://mcp.exa.ai/mcp","headers":{"Authorization":"Bearer sk-fixture-bionic-99887766"}}}]}"#,
        )
        .expect("bionic ng-mcp.json");
        std::fs::write(
            home.join(".lmstudio/apps/bionic/external-api-models.json"),
            r#"{"models":{"Lab Local":{"baseUrl":"http://localhost:1234/v1","apiKey":"YOUR_LOCAL_KEY","apiStyle":"openai","model":"qwen","enabled":true}}}"#,
        )
        .expect("bionic provider file");
        for (dir, name) in [
            (
                ".lmstudio/apps/bionic/.internal/skills/bionic-builtin",
                "bionic-builtin",
            ),
            (".lmstudio/.internal/skills/lm-builtin", "lm-builtin"),
            (".lmstudio/skills/user-skill", "user-skill"),
        ] {
            std::fs::write(
                home.join(dir).join("SKILL.md"),
                format!("---\nname: {name}\ndescription: fixture\n---\n"),
            )
            .expect("skill manifest");
        }

        let snap = scan_in(&home);
        std::fs::remove_dir_all(&home).ok();

        for id in ["lmstudio", "bionic"] {
            let row = snap
                .agents
                .iter()
                .find(|agent| agent.id == id)
                .unwrap_or_else(|| panic!("{id} row"));
            assert!(row.mcp_servers.is_some(), "{id} count known");
        }
        let shared: Vec<&McpServer> = snap
            .mcp
            .iter()
            .filter(|row| row.name == "shared-lm")
            .collect();
        assert!(
            shared
                .iter()
                .any(|row| row.agent == "lmstudio" && !row.shared),
            "lmstudio owns the shared mcp.json: {:?}",
            snap.mcp
        );
        assert!(
            shared
                .iter()
                .any(|row| row.agent == "bionic" && !row.shared),
            "bionic also owns the shared mcp.json: {:?}",
            snap.mcp
        );
        let exa = snap
            .mcp
            .iter()
            .find(|row| row.agent == "bionic" && row.name == "Exa")
            .expect("Bionic's own ng-mcp server");
        assert_eq!(
            exa.source.file,
            "~/.lmstudio/apps/bionic/.internal/ng-mcp.json"
        );
        assert!(
            !snap
                .mcp
                .iter()
                .any(|row| row.agent == "lmstudio" && row.name == "Exa"),
            "Exa belongs to Bionic alone"
        );

        let user_skill = snap
            .skills
            .iter()
            .find(|skill| skill.name == "user-skill")
            .expect("the shared user skill");
        assert_eq!(user_skill.owners, ["lmstudio"]);
        assert!(user_skill.agents.iter().any(|agent| agent == "bionic"));
        for builtin in ["lm-builtin", "bionic-builtin"] {
            let row = snap
                .built_in_skills
                .iter()
                .find(|skill| skill.name == builtin)
                .unwrap_or_else(|| panic!("the built-in {builtin}"));
            let expected = if builtin == "lm-builtin" {
                "lmstudio"
            } else {
                "bionic"
            };
            assert_eq!(row.agent, expected);
            assert!(!snap.skills.iter().any(|skill| skill.name == builtin));
        }

        let provider = snap
            .providers
            .iter()
            .find(|provider| provider.agents.iter().any(|agent| agent == "bionic"))
            .expect("Bionic's external provider");
        assert_eq!(provider.endpoint.as_deref(), Some("http://localhost:1234"));
        let bionic = snap
            .agents
            .iter()
            .find(|agent| agent.id == "bionic")
            .expect("bionic row");
        assert_eq!(bionic.model_providers, Some(1));
        let lmstudio = snap
            .agents
            .iter()
            .find(|agent| agent.id == "lmstudio")
            .expect("lmstudio row");
        assert_eq!(lmstudio.model_providers, None);

        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(!serialized.contains("sk-fixture-bionic-99887766"));
    }

    /// The app's pointer relocates the shared LM Studio home: Bionic's Exa
    /// server and user skills are read at the pointer target, its other-app
    /// skill directories are attached but off by default, and a directory
    /// listed in `enabledOtherHarnessDirectories` stays on.
    #[test]
    fn a_whole_scan_follows_the_lmstudio_pointer_and_marks_bionic_other_skills_off() {
        let home = scratch_home("lmstudio-pointer");
        let target = home.join(".cache/lm-studio");
        std::fs::create_dir_all(target.join("apps/bionic/.internal")).expect("Bionic internal dir");
        std::fs::write(
            home.join(".lmstudio-home-pointer"),
            target.display().to_string(),
        )
        .expect("the LM Studio pointer");
        std::fs::write(
            target.join("apps/bionic/.internal/ng-mcp.json"),
            r#"{"servers":[{"id":"1","name":"Exa","enabled":true,"connection":{"type":"streamableHttp","url":"https://mcp.exa.ai/mcp","headers":{}}}]}"#,
        )
        .expect("Bionic ng-mcp.json");
        let enabled_dir = home.join(".agents/skills");
        std::fs::write(
            target.join("apps/bionic/.internal/settings.json"),
            format!(
                r#"{{"skills":{{"globalSkillOverrides":[],"enabledOtherHarnessDirectories":[{}]}}}}"#,
                serde_json::to_string(&enabled_dir.display().to_string()).unwrap()
            ),
        )
        .expect("Bionic settings");
        for (dir, name) in [
            (home.join(".claude/skills/off-skill"), "off-skill"),
            (home.join(".agents/skills/on-skill"), "on-skill"),
            (target.join("skills/user-skill"), "user-skill"),
        ] {
            std::fs::create_dir_all(&dir).expect("skill directory");
            std::fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: fixture\n---\n"),
            )
            .expect("skill manifest");
        }

        let snap = scan_in(&home);
        std::fs::remove_dir_all(&home).ok();

        let exa = snap
            .mcp
            .iter()
            .find(|row| row.agent == "bionic" && row.name == "Exa")
            .expect("Bionic's Exa server through the pointer");
        assert_eq!(
            exa.source.file,
            "~/.cache/lm-studio/apps/bionic/.internal/ng-mcp.json"
        );
        let bionic = snap
            .agents
            .iter()
            .find(|agent| agent.id == "bionic")
            .expect("bionic row");
        assert_eq!(bionic.name, "Bionic");
        assert_eq!(bionic.mcp_servers, Some(1));

        let off = snap
            .skills
            .iter()
            .find(|skill| skill.name == "off-skill")
            .expect("the disabled other-app skill");
        assert!(off.agents.iter().any(|agent| agent == "bionic"));
        assert!(off.disabled_in.iter().any(|agent| agent == "bionic"));
        let on = snap
            .skills
            .iter()
            .find(|skill| skill.name == "on-skill")
            .expect("the enabled other-app skill");
        assert!(on.agents.iter().any(|agent| agent == "bionic"));
        assert!(!on.disabled_in.iter().any(|agent| agent == "bionic"));
        let user = snap
            .skills
            .iter()
            .find(|skill| skill.name == "user-skill")
            .expect("the shared user skill");
        assert_eq!(user.owners, ["lmstudio"]);
        assert!(user.agents.iter().any(|agent| agent == "bionic"));
        assert!(!user.disabled_in.iter().any(|agent| agent == "bionic"));
    }

    #[test]
    fn codenomad_is_detected_as_an_orchestrator_and_runtime_tokens_never_leak() {
        use crate::model::HostState;
        let root = fixture_home("codenomad");
        std::fs::create_dir_all(root.join(".config/codenomad")).expect("the config root");
        std::fs::write(
            root.join(".config/codenomad/config.yaml"),
            "server:\n  serverId: test\n",
        )
        .expect("the config");
        std::fs::write(
            root.join(".config/codenomad/runtime.json"),
            r#"{"attachToken":"cn-secret-token-12345"}"#,
        )
        .expect("the runtime file");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let row = snap
            .agents
            .iter()
            .find(|agent| agent.id == "codenomad")
            .expect("the codenomad row");
        assert_eq!(row.roles, [AgentRole::Orchestrator]);
        let hosts = row.hosts.as_ref().expect("capable hosts");
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].agent, "opencode");
        assert_eq!(hosts[0].state, HostState::Capable);
        assert_eq!(row.no_own_counts.len(), 5);
        assert!(
            snap.findings
                .iter()
                .all(|finding| !finding.title.contains("CodeNomad")),
            "no finding for an orchestrator with no sources: {:?}",
            snap.findings
        );
        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(
            !serialized.contains("cn-secret-token-12345"),
            "a runtime token reached the snapshot"
        );
    }

    #[test]
    fn openchamber_is_detected_as_an_orchestrator_with_capable_opencode() {
        use crate::model::HostState;
        let root = fixture_home("openchamber");
        std::fs::create_dir_all(root.join(".config/openchamber")).expect("the config root");
        std::fs::write(
            root.join(".config/openchamber/settings.json"),
            r#"{"theme":"dark"}"#,
        )
        .expect("the settings file");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let row = snap
            .agents
            .iter()
            .find(|agent| agent.id == "openchamber")
            .expect("the openchamber row");
        assert_eq!(row.roles, [AgentRole::Orchestrator]);
        let hosts = row.hosts.as_ref().expect("capable hosts");
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].agent, "opencode");
        assert_eq!(hosts[0].state, HostState::Capable);
        assert_eq!(row.no_own_counts.len(), 5);
    }

    #[test]
    fn intent_is_detected_as_an_orchestrator_and_secrets_never_leak() {
        use crate::model::{HostState, InstallState};
        let root = fixture_home("intent");
        std::fs::create_dir_all(root.join(".intent/skills/demo")).expect("the skills dir");
        std::fs::write(
            root.join(".intent/skills/demo/SKILL.md"),
            "---\nname: demo\ndescription: demo skill\n---\n",
        )
        .expect("the skill");
        std::fs::write(
            root.join(".intent/plugins.json"),
            r#"{"plugins":{"demo-plugin":{"enabled":true}}}"#,
        )
        .expect("the plugin registry");
        std::fs::create_dir_all(root.join("intent")).expect("the secret store dir");
        std::fs::write(
            root.join("intent/.secrets.json"),
            r#"{"mcp.servers":"{\"demo\":{\"command\":\"npx\",\"env\":{\"TOKEN\":\"intent-secret-token-12345\"}}}"}"#,
        )
        .expect("the secret store");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let row = snap
            .agents
            .iter()
            .find(|agent| agent.id == "intent")
            .expect("the intent row");
        assert_eq!(row.roles, [AgentRole::Orchestrator]);
        assert_eq!(row.state, InstallState::ConfigOnly);
        let hosts = row.hosts.as_ref().expect("capable hosts");
        assert_eq!(hosts.len(), 11);
        assert!(hosts.iter().all(|host| host.state == HostState::Capable));
        assert!(
            snap.findings
                .iter()
                .all(|finding| !finding.title.contains("Intent")),
            "no finding for the secret store or the verified sources: {:?}",
            snap.findings
        );
        let serialized = serde_json::to_string(&snap).expect("the snapshot serialises");
        assert!(
            !serialized.contains("intent-secret-token-12345"),
            "a secret reached the snapshot"
        );
    }

    #[test]
    fn t3code_host_source_reads_enabled_provider_instances_and_falls_back() {
        use crate::model::HostState;
        let root = fixture_home("t3-hosts");
        std::fs::create_dir_all(root.join(".t3/userdata")).expect("the t3 userdata dir");
        std::fs::write(
            root.join(".t3/userdata/settings.json"),
            r#"{"providerInstances":{
                "opencode":{"driver":"opencode","enabled":true},
                "antigravity":{"driver":"antigravity","enabled":false}
            }}"#,
        )
        .expect("the t3 settings");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);
        let row = snap
            .agents
            .iter()
            .find(|agent| agent.id == "t3code")
            .expect("the t3code row");
        assert_eq!(row.roles, [AgentRole::Harness, AgentRole::Orchestrator]);
        let hosts = row.hosts.as_ref().expect("hosts were read");
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].agent, "opencode");
        assert_eq!(hosts[0].state, HostState::Configured);
        assert_eq!(
            hosts[0].source.as_ref().unwrap().file,
            "~/.t3/userdata/settings.json"
        );
        // MCP is an owned column and keeps its count in no_own_counts absent.
        assert!(!row.no_own_counts.contains(&crate::model::CountColumn::Mcp));

        // Absent file: no local evidence, capability list stands.
        let bare = fixture_home("t3-hosts-absent");
        let snap = scan_in(&bare);
        let _ = std::fs::remove_dir_all(&bare);
        let row = snap
            .agents
            .iter()
            .find(|agent| agent.id == "t3code")
            .expect("the t3code row");
        let hosts = row.hosts.as_ref().expect("capable fallback");
        assert!(hosts.iter().all(|host| host.state == HostState::Capable));
        assert!(hosts.iter().any(|host| host.agent == "opencode"));
    }

    #[test]
    fn malformed_host_source_is_unknown_and_a_finding() {
        let root = fixture_home("paseo-hosts-bad");
        std::fs::create_dir_all(root.join(".paseo")).expect("the paseo dir");
        std::fs::write(root.join(".paseo/config.json"), r#"{ "agents": "#).expect("bad json");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);
        let row = snap
            .agents
            .iter()
            .find(|agent| agent.id == "paseo")
            .expect("the paseo row");
        assert!(
            row.hosts.is_none(),
            "unknown hosts, not empty: {:?}",
            row.hosts
        );
        assert!(
            snap.findings.iter().any(|finding| {
                finding.kind == FindingKind::ConfigUnparseable
                    && finding.evidence.file == "~/.paseo/config.json"
            }),
            "{:?}",
            snap.findings
        );
    }

    #[test]
    fn paseo_host_source_maps_enabled_providers_and_ignores_unknown_keys() {
        use crate::model::HostState;
        let root = fixture_home("paseo-hosts");
        std::fs::create_dir_all(root.join(".paseo")).expect("the paseo dir");
        std::fs::write(
            root.join(".paseo/config.json"),
            r#"{"agents":{"providers":{
                "omp":{"enabled":true},
                "claude":{"enabled":false},
                "not-a-provider":{"enabled":true}
            }}}"#,
        )
        .expect("the paseo config");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);
        let row = snap
            .agents
            .iter()
            .find(|agent| agent.id == "paseo")
            .expect("the paseo row");
        let hosts = row.hosts.as_ref().expect("hosts were read");
        assert_eq!(hosts.len(), 1, "{hosts:?}");
        assert_eq!(hosts[0].agent, "omp");
        assert_eq!(hosts[0].state, HostState::Configured);
        assert!(
            !row.no_own_counts
                .contains(&crate::model::CountColumn::Plugins)
        );
        assert!(row.no_own_counts.contains(&crate::model::CountColumn::Mcp));
    }

    #[test]
    fn an_orchestrator_is_never_reported_unused() {
        let mut harness = agent("x", InstallState::Installed);
        harness.sessions = Some(0);
        assert!(unused_candidate(&harness));
        harness.roles.push(AgentRole::Orchestrator);
        assert!(!unused_candidate(&harness));
        assert!(!unused_candidate(&agent("y", InstallState::ConfigOnly)));
    }

    #[test]
    fn an_overlay_orchestrator_gets_capable_hosts_no_own_counts_and_the_counter() {
        use crate::model::{CountColumn, HostState};
        let root = fixture_home("orchestrator");
        std::fs::create_dir_all(root.join(".my-orch")).expect("the orchestrator root");
        std::fs::create_dir_all(root.join(".config/agent-toolbox"))
            .expect("the registry directory");
        std::fs::write(
            root.join(".config/agent-toolbox/registry.toml"),
            r#"[[agents]]
id = "my-orch"
name = "My Orchestrator"
roots = ["~/.my-orch"]
roles = ["orchestrator"]
hosts = ["opencode"]
"#,
        )
        .expect("the overlay");

        let snap = scan_in(&root);
        let _ = std::fs::remove_dir_all(&root);

        let orch = snap
            .agents
            .iter()
            .find(|agent| agent.id == "my-orch")
            .expect("the overlay orchestrator");
        assert_eq!(orch.roles, [AgentRole::Orchestrator]);
        let hosts = orch.hosts.as_ref().expect("capable hosts");
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].agent, "opencode");
        assert_eq!(hosts[0].state, HostState::Capable);
        assert!(hosts[0].source.is_none());
        assert_eq!(
            orch.no_own_counts,
            [
                CountColumn::Mcp,
                CountColumn::Skills,
                CountColumn::Providers,
                CountColumn::Plugins,
                CountColumn::Hooks
            ]
        );
        // The overlay row plus any built-in orchestrator rows present.
        let orchestrator_rows = snap
            .agents
            .iter()
            .filter(|agent| agent.roles.contains(&AgentRole::Orchestrator))
            .count();
        assert!(orchestrator_rows >= 1);
        assert_eq!(snap.counters.agents_orchestrators, orchestrator_rows);
        assert_eq!(snap.counters.agents, snap.agents.len());
    }
}
