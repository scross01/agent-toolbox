//! One scan: agents, MCP, skills, findings, counters.
//!
//! Usage is deliberately not part of a scan. Reading it costs a daemon
//! round-trip, so only the callers that display it ask for it.

use crate::detect;
use crate::findings;
use crate::mcp::McpReadout;
use crate::model::{
    Agent, Counters, Finding, FindingKind, InstallState, Provenance, Severity, Snapshot, Surface,
    UsageState,
};
use crate::skills::SkillsReadout;
use crate::{mcp, skills};
use std::collections::HashSet;
use std::time::Instant;

pub fn scan() -> Snapshot {
    scan_impl(None)
}

/// A scan that also carries usage, for `atb usage` and `atb doctor`.
pub fn scan_with_usage(usage: UsageState) -> Snapshot {
    scan_impl(Some(usage))
}

fn scan_impl(usage: Option<UsageState>) -> Snapshot {
    let started = Instant::now();
    // A user may have corrected the registry since the last scan; Rescan picks
    // the file up without a restart.
    crate::registry::reload();

    let mut agents = detect::detect_all(usage.as_ref());

    let mut mcp_readout = mcp::read_all();
    let mut skills_readout = skills::read_all();

    forget_readers_that_are_absent(&agents, &mut mcp_readout, &mut skills_readout);

    for agent in agents.iter_mut() {
        agent.mcp_servers = mcp_readout
            .servers
            .iter()
            .filter(|s| s.agent == agent.id && !s.shared)
            .count();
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

    if matches!(usage.as_ref(), Some(usage) if usage.available) {
        for agent in agents.iter() {
            if agent.state == InstallState::Installed && agent.sessions == Some(0) {
                findings.push(
                    Finding::new(
                        FindingKind::UnusedAgent,
                        format!("{} is installed but has no recorded sessions", agent.name),
                        "No sessions appear in Agents View for this agent.",
                        Provenance::new(
                            agent.binary.clone().unwrap_or_else(|| agent.name.clone()),
                            None,
                        ),
                        None,
                    )
                    .about([agent.id.clone()]),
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
        {
            if let Some(missing) = agent.roots.first() {
                findings.push(
                    Finding::new(
                        FindingKind::PathAbsent,
                        format!("{} has no config at {}", agent.name, missing.path),
                        "The agent is installed but this registry path does not exist.",
                        Provenance::new(missing.path.clone(), None),
                        None,
                    )
                    .about([agent.id.clone()]),
                );
            }
        }
    }

    findings::sort(&mut findings);

    let blockers = findings
        .iter()
        .filter(|f| f.severity == Severity::Blocker)
        .count();
    let attention = findings
        .iter()
        .filter(|f| f.severity == Severity::Attention)
        .count();
    let notes = findings
        .iter()
        .filter(|f| f.severity == Severity::Note)
        .count();

    let mut probes = mcp_readout.probes;
    probes.extend(skills_readout.probes);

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
        mcp_servers: {
            let mut names: Vec<&str> = mcp_readout
                .servers
                .iter()
                .map(|s| s.name.as_str())
                .collect();
            names.sort_unstable();
            names.dedup();
            names.len()
        },
        mcp_declarations: mcp_readout.servers.len(),
        skills: skills_readout.skills.len(),
        findings: findings.len(),
        blockers,
        attention,
        notes,
    };

    Snapshot {
        schema: 1,
        generated_at: iso_now(),
        host: hostname(),
        duration_ms: started.elapsed().as_millis(),
        counters,
        agents,
        mcp: mcp_readout.servers,
        skills: skills_readout.skills,
        findings,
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
    std::process::Command::new("hostname")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "this machine".to_string())
}

/// ISO-8601 UTC, computed without a date dependency.
pub fn iso_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant's civil_from_days.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AgentKind, CopyPlace, McpServer, Skill, SkillCopy, SkillState, Transport};
    use std::collections::BTreeMap;

    fn agent(id: &str, state: InstallState) -> Agent {
        Agent {
            id: id.into(),
            name: id.into(),
            kind: AgentKind::Cli,
            discontinued: false,
            state,
            binary: None,
            roots: Vec::new(),
            surfaces: Vec::new(),
            mcp_servers: 0,
            skills: 0,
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
            agent: agent.into(),
            shared,
            transport: Transport::Stdio,
            command: None,
            args: Vec::new(),
            env: BTreeMap::new(),
            url: None,
            headers: BTreeMap::new(),
            enabled: true,
            source: Provenance::new("~/.agents/mcp.json", None),
            snippet: "{\n  \"shared-server\": {}\n}".into(),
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
}
