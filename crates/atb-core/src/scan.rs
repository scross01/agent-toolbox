//! One scan: agents, MCP, skills, findings, counters.
//!
//! Usage is deliberately not part of a scan. Reading it costs a daemon
//! round-trip, so only the callers that display it ask for it.

use crate::detect;
use crate::findings;
use crate::model::{
    Counters, Finding, FindingKind, InstallState, Provenance, Severity, Snapshot, Surface,
    UsageState,
};
use crate::paths;
use crate::{mcp, skills};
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

    let mut agents = detect::detect_all(usage.as_ref());

    let mcp_readout = mcp::read_all();
    let skills_readout = skills::read_all();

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

pub fn data_dir_display() -> String {
    paths::display(&paths::home().join(".agent-toolbox"))
}
