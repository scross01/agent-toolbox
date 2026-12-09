//! Findings about the MCP rows: where agents disagree, and which values the
//! readers had to redact.

use crate::model::{Finding, FindingKind, McpServer, ProbeResult, Provenance, Transport};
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
        FindingKind::ConfigUnrecognised,
        format!("{label} config sets its servers in a shape Agent Toolbox cannot read"),
        format!("{display}: {detail}. {consequence}"),
        Provenance::new(display.to_string(), None),
        Some("Rewrite the entry in the shape its vendor documents, or remove the section.".into()),
    );
    (probe, detail, finding)
}

pub(super) fn detect_divergence(findings: &mut Vec<Finding>, servers: &[McpServer]) {
    let mut by_name: BTreeMap<&str, Vec<&McpServer>> = BTreeMap::new();
    for s in servers {
        by_name.entry(s.name.as_str()).or_default().push(s);
    }
    for (name, group) in by_name {
        if group.len() < 2 {
            continue;
        }
        let deltas = value_deltas(&group);
        if deltas.is_empty() {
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
        findings.push(
            Finding::new(
                FindingKind::McpDivergent,
                format!("{name} is defined differently across agents"),
                format!(
                    "Defined by {}; differs in {}.",
                    agents.join(", "),
                    deltas.join("; ")
                ),
                group[0].source.clone(),
                None,
            )
            .about(agents.iter().copied()),
        );
    }
}

/// Compare declarations of one server by their normalised config values. Every
/// agent writes a different format on disk, so the file (or its text) is never
/// part of this: only transport, command, args, URL, env and headers count.
pub(super) fn value_deltas(group: &[&McpServer]) -> Vec<String> {
    let mut out = Vec::new();
    // Rows are scrubbed when they are built; this is defence in depth for any
    // field a future reader adds without that treatment.
    push_scalar(
        &mut out,
        "transport",
        group
            .iter()
            .map(|s| transport_word(s.transport).to_string()),
    );
    push_scalar(
        &mut out,
        "command",
        group.iter().map(|s| s.command.clone().unwrap_or_default()),
    );
    push_scalar(&mut out, "args", group.iter().map(|s| s.args.join(" ")));
    push_scalar(
        &mut out,
        "url",
        group.iter().map(|s| s.url.clone().unwrap_or_default()),
    );
    for (label, pick) in [
        ("env", env_of as fn(&McpServer) -> BTreeMap<String, String>),
        (
            "headers",
            headers_of as fn(&McpServer) -> BTreeMap<String, String>,
        ),
    ] {
        let keys: BTreeSet<String> = group.iter().flat_map(|s| pick(s).into_keys()).collect();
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
            out.push(format!("{label} ({})", differing.join(", ")));
        }
    }
    out.into_iter()
        .map(|delta| secrets::redact_text(&delta))
        .collect()
}

pub(super) fn env_of(server: &McpServer) -> BTreeMap<String, String> {
    server.env.clone()
}

pub(super) fn headers_of(server: &McpServer) -> BTreeMap<String, String> {
    server.headers.clone()
}

pub(super) fn push_scalar(
    out: &mut Vec<String>,
    label: &str,
    values: impl IntoIterator<Item = String>,
) {
    let distinct: BTreeSet<String> = values.into_iter().collect();
    if distinct.len() > 1 {
        let shown: Vec<String> = distinct.iter().take(2).map(|v| brief(v)).collect();
        out.push(format!("{label} ({})", shown.join(" vs ")));
    }
}

/// Keep a value readable inside one finding line.
pub(super) fn brief(value: &str) -> String {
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

pub(super) fn transport_word(transport: Transport) -> &'static str {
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
            FindingKind::SecretInPlaintext,
            format!("{} holds a plaintext credential", server.name),
            format!(
                "{} in {}. The value is redacted everywhere Agent Toolbox reports it.",
                server.redacted.join(", "),
                display
            ),
            server.source.clone(),
            None,
        )
        .about([server.agent.clone()]),
    )
}
