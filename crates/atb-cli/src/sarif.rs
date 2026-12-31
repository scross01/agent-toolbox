//! SARIF 2.1.0 for a doctor run, so CI code scanning can annotate the files.
//!
//! One rule per finding kind, one result per active finding. Ignored findings
//! are left out of the results, as they are left out of the exit code, and
//! counted in the run's properties instead. Every fact comes from the snapshot
//! in `atb-core`: this is a mapping of the JSON output, not a second source of
//! truth.

use atb_core::model::{Finding, FindingKind, Severity, Snapshot};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const SCHEMA: &str = "https://json.schemastore.org/sarif-2.1.0.json";

pub(crate) fn report(snapshot: &Snapshot) -> Value {
    json!({
        "$schema": SCHEMA,
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": {
                "name": "Agent Toolbox",
                "version": env!("CARGO_PKG_VERSION"),
                "rules": rules(&snapshot.findings),
            }},
            "results": results(&snapshot.findings),
            "properties": {
                "ignored": snapshot.counters.ignored,
                "exitCode": snapshot.exit_code(),
            },
        }]
    })
}

/// The snake_case wire name of the kind, taken from the model's own serde
/// rename: stable across releases and independent of the display label. The
/// per-occurrence finding `id` is not a rule id; it names one row, not a kind.
fn rule_id(kind: FindingKind) -> String {
    let value = serde_json::to_value(kind).expect("a finding kind serialises");
    value
        .as_str()
        .expect("a unit finding kind serialises to a string")
        .to_string()
}

/// One rule per kind, deduped by id. The first finding of a kind supplies the
/// human text: the model carries no per-kind description or remediation.
fn rules(findings: &[Finding]) -> Vec<Value> {
    let mut by_id: BTreeMap<String, Value> = BTreeMap::new();
    for finding in findings {
        let id = rule_id(finding.kind);
        if by_id.contains_key(&id) {
            continue;
        }
        let mut rule = json!({
            "id": id,
            "name": finding.kind.label(),
            "shortDescription": { "text": finding.title },
        });
        if let Some(remediation) = &finding.remediation {
            rule["help"] = json!({ "text": remediation });
        }
        by_id.insert(id, rule);
    }
    by_id.into_values().collect()
}

fn results(findings: &[Finding]) -> Vec<Value> {
    findings
        .iter()
        .filter(|finding| !finding.ignored)
        .map(result)
        .collect()
}

fn result(finding: &Finding) -> Value {
    let mut text = format!("{}. {}", finding.title, finding.detail);
    // `evidence.file` is a display label (`~/…`), not an openable path: with no
    // real path it belongs in the message, never in a URI.
    if finding.evidence.path.is_none() {
        text.push_str(&format!(" ({})", finding.evidence.file));
    }
    let mut result = json!({
        "ruleId": rule_id(finding.kind),
        "level": level(finding.severity),
        "message": { "text": text },
        "properties": {
            "severity": finding.severity,
            "concern": finding.concern,
            "category": finding.category,
        },
    });
    if let Some(path) = &finding.evidence.path {
        let mut physical = json!({
            "artifactLocation": { "uri": file_uri(path) },
        });
        if let Some(line) = finding.evidence.line {
            physical["region"] = json!({ "startLine": line });
        }
        result["locations"] = json!([{ "physicalLocation": physical }]);
    }
    result
}

fn level(severity: Severity) -> &'static str {
    match severity {
        Severity::Blocker => "error",
        Severity::Attention => "warning",
        Severity::Note => "note",
    }
}

/// `file://` plus the absolute path, with every byte a URI cannot carry
/// percent-encoded. Spaces are common on macOS (`Application Support`), so a
/// bare concatenation would emit an invalid URI.
fn file_uri(path: &str) -> String {
    let mut uri = String::from("file://");
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;
    use atb_core::model::{Concern, Counters, FindingCategory, Provenance};

    fn finding(
        kind: FindingKind,
        category: FindingCategory,
        evidence: Provenance,
        ignored: bool,
    ) -> Finding {
        let mut finding = Finding::new(
            category,
            kind,
            "A title",
            "A detail.",
            evidence,
            Some("Fix it.".into()),
        );
        finding.id = "F-test".into();
        finding.ignored = ignored;
        finding
    }

    /// `Snapshot` has no `Default`; the counters are derived from the findings
    /// so the fixture cannot claim a count the list does not hold.
    fn snapshot(findings: Vec<Finding>) -> Snapshot {
        let mut broken = 0;
        let mut credentials = 0;
        let mut attention = 0;
        let mut notes = 0;
        for finding in findings.iter().filter(|finding| !finding.ignored) {
            match finding.concern {
                Concern::Broken => broken += 1,
                Concern::Credentials => credentials += 1,
                Concern::Attention => attention += 1,
                Concern::Note => notes += 1,
            }
        }
        let active = broken + credentials + attention + notes;
        let ignored = findings.len() - active;
        Snapshot {
            schema: 1,
            generated_at: "2026-12-10T00:00:00Z".into(),
            host: "test-host".into(),
            duration_ms: 1,
            counters: Counters {
                agents: 0,
                agents_installed: 0,
                agents_cli: 0,
                agents_desktop: 0,
                agents_orchestrators: 0,
                mcp_servers: 0,
                mcp_declarations: 0,
                model_providers: 0,
                provider_declarations: 0,
                skills: 0,
                findings: active,
                ignored,
                broken,
                credentials,
                attention,
                notes,
            },
            agents: Vec::new(),
            mcp: Vec::new(),
            providers: Vec::new(),
            skills: Vec::new(),
            built_in_skills: Vec::new(),
            plugins: Vec::new(),
            hooks: Vec::new(),
            findings,
            ignored_findings: Vec::new(),
            probes: Vec::new(),
            usage: None,
        }
    }

    /// Four results in snapshot order: a blocker with a path and a line, an
    /// attention, a note, and a note with no real path. The ignored blocker is
    /// excluded but counted.
    #[test]
    fn one_result_per_active_finding() {
        let findings = vec![
            finding(
                FindingKind::ConfigUnparseable,
                FindingCategory::Mcp,
                Provenance::new("/Users/contract/.contract/mcp.json", Some(12)),
                false,
            ),
            finding(
                FindingKind::SkillDrift,
                FindingCategory::Skill,
                Provenance::new("/Users/contract/.agents/skills/x", None),
                false,
            ),
            finding(
                FindingKind::UnusedAgent,
                FindingCategory::Agent,
                Provenance::new("/Users/contract/.local/bin/x", None),
                false,
            ),
            finding(
                FindingKind::UnusedAgent,
                FindingCategory::Agent,
                Provenance::new("~/.contract/agent", None),
                false,
            ),
            finding(
                FindingKind::SecretInPlaintext,
                FindingCategory::Mcp,
                Provenance::new("/Users/contract/.contract/mcp.json", Some(3)),
                true,
            ),
        ];
        let report = report(&snapshot(findings));

        assert_eq!(report["version"], "2.1.0");
        assert_eq!(report["runs"][0]["tool"]["driver"]["name"], "Agent Toolbox");
        assert_eq!(report["runs"][0]["properties"]["ignored"], 1);
        assert_eq!(report["runs"][0]["properties"]["exitCode"], 2);

        let results = report["runs"][0]["results"].as_array().expect("results");
        assert_eq!(results.len(), 4);
        let levels: Vec<&str> = results
            .iter()
            .map(|result| result["level"].as_str().expect("a level"))
            .collect();
        assert_eq!(levels, ["error", "warning", "note", "note"]);

        assert_eq!(results[0]["ruleId"], "config_unparseable");
        assert_eq!(
            results[0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
            "file:///Users/contract/.contract/mcp.json"
        );
        assert_eq!(
            results[0]["locations"][0]["physicalLocation"]["region"]["startLine"],
            12
        );
        // No line on the attention finding: a location without a region.
        assert!(
            results[1]["locations"][0]["physicalLocation"]
                .get("region")
                .is_none()
        );
        // No real path: no location, and the label moves into the message.
        assert!(results[3]["locations"].is_null());
        assert!(
            results[3]["message"]["text"]
                .as_str()
                .expect("a message")
                .contains("~/.contract/agent")
        );
        assert!(
            results
                .iter()
                .all(|result| result["ruleId"] != "secret_in_plaintext")
        );
    }

    /// Two findings of one kind share a rule, and the id is the enum's wire
    /// name, not the display label.
    #[test]
    fn one_rule_per_kind() {
        let report = report(&snapshot(vec![
            finding(
                FindingKind::UnusedAgent,
                FindingCategory::Agent,
                Provenance::new("~/a", None),
                false,
            ),
            finding(
                FindingKind::UnusedAgent,
                FindingCategory::Agent,
                Provenance::new("~/b", None),
                false,
            ),
        ]));
        let rules = report["runs"][0]["tool"]["driver"]["rules"]
            .as_array()
            .expect("rules");
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0]["id"], "unused_agent");
        assert_eq!(rules[0]["name"], "unused");
        assert_eq!(rules[0]["help"]["text"], "Fix it.");
    }

    #[test]
    fn a_uri_escapes_what_a_uri_cannot_carry() {
        assert_eq!(
            file_uri("/Users/u/.config/a.json"),
            "file:///Users/u/.config/a.json"
        );
        assert_eq!(
            file_uri("/Users/u/Library/Application Support/x.json"),
            "file:///Users/u/Library/Application%20Support/x.json"
        );
    }
}
