//! Built-in readers that turn an orchestrator's own config or state into
//! configured hosted agents. The overlay never declares a host source.

use super::Harness;
use crate::model::{
    Finding, FindingCategory, FindingKind, HostFormat, HostState, HostedAgent, Probe, ProbeResult,
    Provenance,
};
use crate::paths;
use crate::platform::Os;
use serde_json::Value;

/// What one harness's host sources yielded. `hosts: None` means a source
/// exists but could not be read: unknown, never empty.
pub struct HostReadout {
    pub hosts: Option<Vec<HostedAgent>>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
}

/// Read every declared host source for one harness. `None` when the harness
/// declares none.
pub fn read(harness: &Harness) -> Option<HostReadout> {
    if harness.host_sources.is_empty() {
        return None;
    }
    let mut hosts = Vec::new();
    let mut findings = Vec::new();
    let mut probes = Vec::new();
    let mut unreadable = false;
    let mut any_found = false;
    for source in harness.host_sources {
        if !source.path.applies_to(Os::current()) {
            continue;
        }
        let path = paths::root(source.path.raw);
        let display = paths::display(&path);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                probes.push(Probe {
                    path: display,
                    label: harness.name.to_string(),
                    result: ProbeResult::Absent,
                    detail: Some("host source file absent".into()),
                });
                continue;
            }
            Err(error) => {
                unreadable = true;
                probes.push(Probe {
                    path: display.clone(),
                    label: harness.name.to_string(),
                    result: ProbeResult::Unreadable,
                    detail: Some(error.to_string()),
                });
                findings.push(
                    Finding::new(
                        FindingCategory::Agent,
                        FindingKind::ConfigUnreadable,
                        format!("{} host configuration cannot be read", harness.name),
                        format!("{display}: {error}. Its hosted agents are unknown, not none."),
                        Provenance::new(display.clone(), None)
                            .with_path(path.display().to_string()),
                        None,
                    )
                    .about([harness.id]),
                );
                continue;
            }
        };
        any_found = true;
        let value: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(error) => {
                unreadable = true;
                probes.push(Probe {
                    path: display.clone(),
                    label: harness.name.to_string(),
                    result: ProbeResult::Unreadable,
                    detail: Some(error.to_string()),
                });
                findings.push(
                    Finding::new(
                        FindingCategory::Agent,
                        FindingKind::ConfigUnparseable,
                        format!("{} host configuration is malformed", harness.name),
                        format!("{display}: {error}. Its hosted agents are unknown, not none."),
                        Provenance::new(display.clone(), Some(error.line() as u32))
                            .with_path(path.display().to_string()),
                        None,
                    )
                    .about([harness.id]),
                );
                continue;
            }
        };
        let mut configured: Vec<HostedAgent> = Vec::new();
        for (key, enabled) in provider_entries(&value, source.format) {
            let Some(agent) = host_id(source.format, &key) else {
                continue;
            };
            if !enabled || configured.iter().any(|entry| entry.agent == agent) {
                continue;
            }
            configured.push(HostedAgent {
                agent: agent.to_string(),
                state: HostState::Configured,
                source: Some(
                    Provenance::new(display.clone(), None).with_path(path.display().to_string()),
                ),
            });
        }
        probes.push(Probe {
            path: display,
            label: harness.name.to_string(),
            result: ProbeResult::Found,
            detail: Some(format!("{} hosted agent(s) configured", configured.len())),
        });
        hosts.extend(configured);
    }
    if unreadable {
        return Some(HostReadout {
            hosts: None,
            findings,
            probes,
        });
    }
    if !any_found {
        // No local evidence: the declared capability list stands, no finding.
        return Some(HostReadout {
            hosts: Some(capable(harness)),
            findings,
            probes,
        });
    }
    Some(HostReadout {
        hosts: Some(hosts),
        findings,
        probes,
    })
}

/// The capability list from vendor docs, as `Capable` entries.
pub fn capable(harness: &Harness) -> Vec<HostedAgent> {
    harness
        .hosts
        .iter()
        .map(|id| HostedAgent {
            agent: (*id).to_string(),
            state: HostState::Capable,
            source: None,
        })
        .collect()
}

/// Every configured provider key and whether it is enabled, in file order.
fn provider_entries(value: &Value, format: HostFormat) -> Vec<(String, bool)> {
    let map = match format {
        HostFormat::ProviderInstances => value.get("providerInstances"),
        HostFormat::AgentProviders => value
            .get("agents")
            .and_then(|agents| agents.get("providers")),
        HostFormat::HarnessAccounts => None,
    };
    let Some(Value::Object(map)) = map else {
        return Vec::new();
    };
    map.iter()
        .map(|(key, entry)| {
            let enabled = entry
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            (key.clone(), enabled)
        })
        .collect()
}

/// Map one provider key to a registry id. Unmatched keys are not shown as
/// rows; they are a documented gap, not a new agent.
fn host_id(format: HostFormat, key: &str) -> Option<&'static str> {
    match format {
        HostFormat::ProviderInstances => match key {
            "opencode" => Some("opencode"),
            // T3 starts the Antigravity CLI driver; Antigravity.app belongs to
            // the `antigravity-cli` row.
            "antigravity" => Some("antigravity-cli"),
            "claude" => Some("claude"),
            "codex" => Some("codex"),
            _ => None,
        },
        HostFormat::AgentProviders => match key {
            "claude" => Some("claude"),
            "codex" => Some("codex"),
            "copilot" => Some("copilot"),
            "opencode" => Some("opencode"),
            "pi" => Some("pi"),
            "omp" => Some("omp"),
            "antigravity" => Some("antigravity-cli"),
            "vibe" => Some("vibe"),
            "muse" => Some("muse"),
            _ => None,
        },
        HostFormat::HarnessAccounts => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_keys_map_to_real_registry_rows() {
        for (format, key) in [
            (HostFormat::ProviderInstances, "opencode"),
            (HostFormat::ProviderInstances, "antigravity"),
            (HostFormat::AgentProviders, "omp"),
            (HostFormat::AgentProviders, "claude"),
            (HostFormat::AgentProviders, "muse"),
        ] {
            let id = host_id(format, key).expect("a mapped key");
            assert!(crate::registry::agent(id).is_some(), "{id} is not a row");
        }
        assert!(host_id(HostFormat::AgentProviders, "not-a-provider").is_none());
    }

    #[test]
    fn entries_read_enabled_flag_and_ignore_disabled_keys() {
        let value: Value = serde_json::from_str(
            r#"{"providerInstances":{"opencode":{"enabled":true},"antigravity":{"enabled":false}}}"#,
        )
        .unwrap();
        let entries = provider_entries(&value, HostFormat::ProviderInstances);
        assert_eq!(
            entries,
            vec![
                ("opencode".to_string(), true),
                ("antigravity".to_string(), false)
            ]
        );
    }
}
