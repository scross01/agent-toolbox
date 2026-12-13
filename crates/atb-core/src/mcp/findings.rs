//! Findings about the MCP rows: where agents disagree, and which values the
//! readers had to redact.

use crate::model::{
    Finding, FindingCategory, FindingKind, FindingTarget, McpServer, ProbeResult, Provenance,
    Transport,
};
use crate::secrets;
use std::collections::{BTreeMap, BTreeSet};

/// What a source whose key exists in another shape reports. The probe is
/// unreadable only when no rows could be read at all; a file that yielded some
/// servers keeps `found` and names the parts it could not read.
pub(super) fn unrecognised_shape(
    display: &str,
    label: &str,
    notes: &[String],
    read_any: bool,
) -> (ProbeResult, String, Finding) {
    let detail = notes.join("; ");
    let probe = if read_any {
        ProbeResult::Found
    } else {
        ProbeResult::Unreadable
    };
    let consequence = if read_any {
        "The entries named are unknown; the rest were read."
    } else {
        "Its servers are unknown, not zero."
    };
    let finding = Finding::new(
        FindingCategory::Mcp,
        FindingKind::ConfigUnrecognised,
        format!("{label} config sets its servers in a shape Agent Toolbox cannot read"),
        format!("{display}: {detail}. {consequence}"),
        Provenance::new(display.to_string(), None),
        Some("Rewrite the entry in the shape its vendor documents, or remove the section.".into()),
    )
    .targeting(FindingTarget::File {
        path: display.to_string(),
    });
    (probe, detail, finding)
}

/// Compare declarations, and report both surfaces from one pass: the finding per
/// name, and the fields that differ for the row marker. One grouping and one
/// comparison, so the two can never disagree.
pub(super) fn divergence(servers: &[McpServer]) -> (Vec<Finding>, BTreeMap<String, Vec<String>>) {
    let mut by_name: BTreeMap<&str, Vec<&McpServer>> = BTreeMap::new();
    // A managed bundle is not a declaration: it has no command or endpoint to
    // compare, and its app owns the launch. Comparing it with a config entry
    // would report a difference that neither side can act on.
    for server in servers.iter().filter(|server| !server.managed) {
        by_name
            .entry(server.name.as_str())
            .or_default()
            .push(server);
    }
    let mut findings = Vec::new();
    let mut labels = BTreeMap::new();
    for (name, group) in by_name {
        if group.len() < 2 {
            continue;
        }
        let differences = differences(&group);
        if differences.is_empty() {
            continue;
        }
        // One agent can declare the same server twice (two client files); name
        // it once in the finding.
        let mut agents: Vec<&str> = Vec::new();
        for server in &group {
            if !agents.contains(&server.agent.as_str()) {
                agents.push(server.agent.as_str());
            }
        }
        let fields = differences
            .iter()
            .map(|(label, _)| secrets::redact_text(label))
            .collect();
        findings.push(
            Finding::new(
                FindingCategory::Mcp,
                FindingKind::McpDivergent,
                format!("{name} is defined differently across agents"),
                format!(
                    "Defined by {}; differs in {}.",
                    agents.join(", "),
                    render_deltas(&differences).join("; ")
                ),
                group[0].source.clone(),
                None,
            )
            .about(agents.iter().copied())
            .targeting(FindingTarget::McpServerOverview {
                name: name.to_string(),
            }),
        );
        labels.insert(name.to_string(), fields);
    }
    (findings, labels)
}

/// Compare declarations of one server by their normalised config values. Every
/// agent writes a different format on disk, so the file (or its text) is never
/// part of this: only transport, command, args, URL, env and headers count, and
/// inside env and headers the credential slots do not — see `is_auth`.
/// One entry per differing field: its label, and the distinct values behind it.
fn differences(group: &[&McpServer]) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let mut scalar = |label: &str, values: Vec<String>| {
        let distinct: BTreeSet<String> = values.into_iter().collect();
        if distinct.len() > 1 {
            out.push((label.to_string(), distinct.into_iter().collect()));
        }
    };
    // Rows are scrubbed when they are built; this is defence in depth for any
    // field a future reader adds without that treatment.
    scalar(
        "transport",
        group
            .iter()
            .map(|s| transport_word(s.transport).to_string())
            .collect(),
    );
    scalar(
        "command",
        group
            .iter()
            .map(|s| s.command.clone().unwrap_or_default())
            .collect(),
    );
    scalar("args", group.iter().map(|s| s.args.join(" ")).collect());
    scalar(
        "url",
        group
            .iter()
            .map(|s| s.url.clone().unwrap_or_default())
            .collect(),
    );
    for (label, pick) in [
        ("env", env_of as fn(&McpServer) -> BTreeMap<String, String>),
        (
            "headers",
            headers_of as fn(&McpServer) -> BTreeMap<String, String>,
        ),
    ] {
        let keys: BTreeSet<String> = group
            .iter()
            .flat_map(|s| {
                pick(s)
                    .into_iter()
                    .filter(|(key, value)| !is_auth(key, value))
                    .map(|(key, _)| key)
            })
            .collect();
        let differing: Vec<String> = keys
            .into_iter()
            .filter(|key| {
                group
                    .iter()
                    .map(|s| pick(s).get(key).cloned())
                    .collect::<BTreeSet<_>>()
                    .len()
                    > 1
            })
            .collect();
        if !differing.is_empty() {
            out.push((format!("{label} ({})", differing.join(", ")), Vec::new()));
        }
    }
    out
}

/// A credential slot is auth, not configuration. Agents routinely hold the same
/// server's key under different names — `GITHUB_TOKEN` here, `GH_TOKEN` there,
/// a bearer header somewhere else — or read it from a different variable, and a
/// difference there is not a divergence anyone can act on. The readers have
/// already replaced a secret value with the redaction marker, so a redacted
/// value names the slot too, even under a key whose name does not read as a
/// credential.
fn is_auth(key: &str, value: &str) -> bool {
    value == secrets::REDACTED || secrets::is_secret_key(key)
}

/// The same comparison, rendered for one finding line.
fn render_deltas(differences: &[(String, Vec<String>)]) -> Vec<String> {
    differences
        .iter()
        .map(|(label, values)| {
            if values.is_empty() {
                label.clone()
            } else {
                let shown: Vec<String> = values.iter().take(2).map(|v| brief(v)).collect();
                format!("{label} ({})", shown.join(" vs "))
            }
        })
        .map(|delta| secrets::redact_text(&delta))
        .collect()
}

fn env_of(server: &McpServer) -> BTreeMap<String, String> {
    server.env.clone()
}

fn headers_of(server: &McpServer) -> BTreeMap<String, String> {
    server.headers.clone()
}

/// Keep a value readable inside one finding line.
fn brief(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return "(none)".to_string();
    }
    if value.chars().count() > 44 {
        format!("{}…", value.chars().take(43).collect::<String>())
    } else {
        value.to_string()
    }
}

fn transport_word(transport: Transport) -> &'static str {
    match transport {
        Transport::Stdio => "stdio",
        Transport::Http => "http",
        Transport::Sse => "sse",
        Transport::InProcess => "in-process",
    }
}

pub(super) fn secret_finding(server: &McpServer, display: &str, _raw: &str) -> Option<Finding> {
    if server.redacted.is_empty() {
        return None;
    }
    // Reuse the provenance the server already carries; a second naive lookup
    // produced wrong line numbers for TOML, where keys are unquoted.
    Some(
        Finding::new(
            FindingCategory::Mcp,
            FindingKind::SecretInPlaintext,
            format!("{} holds a plaintext credential", server.name),
            format!(
                "{} in {}. The value is redacted everywhere Agent Toolbox reports it.",
                server.redacted.join(", "),
                display
            ),
            server.source.clone(),
            Some(secrets::secret_remediation(Some(&server.agent), display)),
        )
        .about([server.agent.clone()])
        .targeting(FindingTarget::McpServer {
            agent: server.agent.clone(),
            name: server.name.clone(),
            file: server.source.file.clone(),
        }),
    )
}
