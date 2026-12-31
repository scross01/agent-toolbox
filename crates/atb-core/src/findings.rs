//! Findings and their severity.
//!
//! Decision D1: severity is a property of the finding *kind* and is assigned
//! here, at construction. There is no setter and no public constructor that takes
//! a severity, so the CLI and the UI cannot escalate or suppress a finding.

use crate::model::{
    Concern, Finding, FindingCategory, FindingKind, FindingTarget, Provenance, Severity,
};

pub fn severity_for(kind: FindingKind) -> Severity {
    match kind {
        FindingKind::SecretInPlaintext
        | FindingKind::BrokenSymlink
        | FindingKind::ConfigUnparseable
        | FindingKind::ConfigUnreadable
        | FindingKind::ConfigUnrecognised => Severity::Blocker,

        FindingKind::SkillDrift
        | FindingKind::SkillDuplicate
        | FindingKind::SkillChanged
        | FindingKind::InvalidFrontmatter
        | FindingKind::McpDivergent
        | FindingKind::RegistryUnparseable
        | FindingKind::RegistryEntryRefused => Severity::Attention,

        FindingKind::UnusedAgent | FindingKind::PathAbsent => Severity::Note,
    }
}

/// What the finding is about. A plaintext credential and a broken link share
/// the blocker rank and exit code, but name different concerns to the reader.
pub fn concern_for(kind: FindingKind) -> Concern {
    match kind {
        FindingKind::SecretInPlaintext => Concern::Credentials,

        FindingKind::BrokenSymlink
        | FindingKind::ConfigUnparseable
        | FindingKind::ConfigUnreadable
        | FindingKind::ConfigUnrecognised => Concern::Broken,

        FindingKind::SkillDrift
        | FindingKind::SkillDuplicate
        | FindingKind::SkillChanged
        | FindingKind::InvalidFrontmatter
        | FindingKind::McpDivergent
        | FindingKind::RegistryUnparseable
        | FindingKind::RegistryEntryRefused => Concern::Attention,

        FindingKind::UnusedAgent | FindingKind::PathAbsent => Concern::Note,
    }
}

impl Finding {
    /// The only way to build a finding. Severity comes from the kind, and the
    /// category is named by the producer: several kinds are raised by every
    /// surface, so it cannot be derived here.
    pub fn new(
        category: FindingCategory,
        kind: FindingKind,
        title: impl Into<String>,
        detail: impl Into<String>,
        evidence: Provenance,
        remediation: Option<String>,
    ) -> Self {
        Self {
            id: String::new(),
            ignored: false,
            severity: severity_for(kind),
            concern: concern_for(kind),
            kind,
            category,
            also_in: Vec::new(),
            title: title.into(),
            detail: detail.into(),
            evidence,
            target: None,
            remediation,
            agents: Vec::new(),
        }
    }

    /// Name what the finding is about, in the form an action can use.
    pub fn targeting(mut self, target: FindingTarget) -> Self {
        self.target = Some(target);
        self
    }

    /// Name the agents a finding is about. Ids, not names: the UI already holds
    /// the registry row and its mark, and an id survives a rename. Repeated ids
    /// are dropped.
    pub fn about(mut self, agents: impl IntoIterator<Item = impl Into<String>>) -> Self {
        for agent in agents {
            let agent = agent.into();
            if !agent.is_empty() && !self.agents.contains(&agent) {
                self.agents.push(agent);
            }
        }
        self
    }
}

/// Sort broken findings first, then credentials, attention, then notes; stable
/// within a concern. The order is the concern's declaration order.
pub fn sort(findings: &mut [Finding]) {
    findings.sort_by_key(|f| f.concern);
}

/// Merge findings that name the same problem from different surfaces, sort
/// them, and stamp each with its stable id.
///
/// The same unreadable file is read by MCP, provider and skill-toggle
/// readers, and each raises its own ConfigUnreadable. They are one problem:
/// keep one row, choose its category by ownership rank, not assembly order,
/// union its agents, and record the other categories in `also_in`. Two rows
/// from the *same* surface are not merged: they are distinct problems that
/// happen to share a location, and their ids take the `-2` suffix.
pub fn finalize(findings: &mut Vec<Finding>) {
    merge_across_surfaces(findings);
    sort(findings);
    assign_ids(findings);
}

fn merge_across_surfaces(findings: &mut Vec<Finding>) {
    // Group by the facts that make two findings the same problem. The input is
    // small (tens of rows), so a linear search per row beats building a keyed
    // map for enums that do not hash.
    let mut groups: Vec<Vec<Finding>> = Vec::new();
    for finding in findings.drain(..) {
        match groups.iter_mut().find(|group| {
            group[0].kind == finding.kind
                && group[0].evidence.file == finding.evidence.file
                && group[0].evidence.line == finding.evidence.line
        }) {
            Some(group) => group.push(finding),
            None => groups.push(vec![finding]),
        }
    }

    let mut merged: Vec<Finding> = Vec::new();
    for mut group in groups {
        // Ownership rank first, then the wording: the input order never decides.
        group.sort_by_key(|f| {
            (
                f.category.ownership_rank(),
                f.title.clone(),
                f.detail.clone(),
            )
        });
        let primary = group[0].category;
        let mut kept = group.remove(0);
        if group.iter().all(|f| f.category == primary) {
            merged.push(kept);
            merged.extend(group);
            continue;
        }

        let mut also_in = Vec::new();
        let mut agents = kept.agents.clone();
        let mut same_surface = Vec::new();
        for finding in group {
            if finding.category == primary {
                same_surface.push(finding);
            } else {
                also_in.push(finding.category);
                agents.extend(finding.agents);
            }
        }
        also_in.sort_unstable();
        also_in.dedup();
        agents.sort_unstable();
        agents.dedup();
        kept.agents = agents;
        kept.also_in = also_in;
        merged.push(kept);
        merged.extend(same_surface);
    }
    *findings = merged;
}

/// FNV-1a (32-bit) over the facts that identify a finding across rescans.
/// The wording, the agents and the detail are deliberately excluded: a count
/// change must not renumber the row.
fn identity_hash(kind: FindingKind, evidence: &Provenance) -> u32 {
    let key = serde_json::to_string(&(kind, &evidence.file, evidence.line)).unwrap_or_default();
    let mut hash: u32 = 0x811c_9dc5;
    for byte in key.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

fn assign_ids(findings: &mut [Finding]) {
    for finding in findings.iter_mut() {
        finding.id = format!("F-{:08x}", identity_hash(finding.kind, &finding.evidence));
    }
    // Rows that still collide share kind, file and line; the suffix follows a
    // stable order, never the input one and never the title.
    let mut by_base: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
    for (index, finding) in findings.iter().enumerate() {
        by_base.entry(finding.id.clone()).or_default().push(index);
    }
    for mut indices in by_base.into_values() {
        if indices.len() < 2 {
            continue;
        }
        indices.sort_by_key(|&index| {
            let finding = &findings[index];
            (
                finding.evidence.file.clone(),
                finding.evidence.line,
                finding.agents.join(","),
            )
        });
        for (position, index) in indices.into_iter().enumerate().skip(1) {
            let base = findings[index].id.clone();
            findings[index].id = format!("{base}-{}", position + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_is_derived_not_supplied() {
        let f = Finding::new(
            FindingCategory::Agent,
            FindingKind::SecretInPlaintext,
            "t",
            "d",
            Provenance::new("/tmp/x", Some(1)),
            None,
        );
        assert_eq!(f.severity, Severity::Blocker);
        assert_eq!(f.concern, Concern::Credentials);
        assert_eq!(f.severity.exit_code(), 2);
    }

    #[test]
    fn concern_splits_the_blocker_rank_into_broken_and_credentials() {
        for kind in [
            FindingKind::BrokenSymlink,
            FindingKind::ConfigUnparseable,
            FindingKind::ConfigUnreadable,
            FindingKind::ConfigUnrecognised,
        ] {
            let f = Finding::new(
                FindingCategory::Mcp,
                kind,
                "t",
                "d",
                Provenance::new("/tmp/x", None),
                None,
            );
            assert_eq!(f.concern, Concern::Broken, "{kind:?}");
            assert_eq!(f.severity, Severity::Blocker, "{kind:?}");
        }
        let secret = Finding::new(
            FindingCategory::Mcp,
            FindingKind::SecretInPlaintext,
            "t",
            "d",
            Provenance::new("/tmp/x", None),
            None,
        );
        assert_eq!(secret.concern, Concern::Credentials);
        assert_eq!(secret.severity, Severity::Blocker);
    }

    #[test]
    fn sort_puts_broken_before_credentials() {
        let row = |kind| {
            Finding::new(
                FindingCategory::Mcp,
                kind,
                "t",
                "d",
                Provenance::new("/tmp/x", None),
                None,
            )
        };
        let mut findings = vec![
            row(FindingKind::SecretInPlaintext),
            row(FindingKind::UnusedAgent),
            row(FindingKind::BrokenSymlink),
            row(FindingKind::SkillDrift),
        ];
        sort(&mut findings);
        let concerns: Vec<Concern> = findings.iter().map(|f| f.concern).collect();
        assert_eq!(
            concerns,
            vec![
                Concern::Broken,
                Concern::Credentials,
                Concern::Attention,
                Concern::Note
            ]
        );
    }

    #[test]
    fn about_keeps_agent_ids_unique_and_ordered() {
        let f = Finding::new(
            FindingCategory::Agent,
            FindingKind::SkillDrift,
            "t",
            "d",
            Provenance::new("/tmp/x", None),
            None,
        )
        .about(["kilo", "cherry", "kilo", ""]);
        assert_eq!(f.agents, vec!["kilo", "cherry"]);
    }

    #[test]
    fn notes_never_change_the_exit_code() {
        let f = Finding::new(
            FindingCategory::Agent,
            FindingKind::UnusedAgent,
            "t",
            "d",
            Provenance::new("/tmp/x", None),
            None,
        );
        assert_eq!(f.severity, Severity::Note);
        assert_eq!(f.severity.exit_code(), 0);
    }

    fn at(
        category: FindingCategory,
        kind: FindingKind,
        file: &str,
        line: Option<u32>,
        agent: &str,
        title: &str,
    ) -> Finding {
        Finding::new(
            category,
            kind,
            title,
            "d",
            Provenance::new(file, line),
            None,
        )
        .about([agent])
    }

    #[test]
    fn a_finding_is_categorised_by_its_producer() {
        let categories = [
            FindingCategory::Agent,
            FindingCategory::Skill,
            FindingCategory::Mcp,
            FindingCategory::Provider,
            FindingCategory::Plugin,
            FindingCategory::Hook,
        ];
        for category in categories {
            let finding = at(
                category,
                FindingKind::ConfigUnreadable,
                "/tmp/x",
                None,
                "a",
                "t",
            );
            let json = serde_json::to_value(&finding).expect("serialises");
            assert_eq!(json["category"], serde_json::to_value(category).unwrap());
            let back: Finding = serde_json::from_value(json).expect("round-trips");
            assert_eq!(back.category, category);
        }
    }

    #[test]
    fn one_unreadable_file_is_one_finding() {
        let mut findings = vec![
            at(
                FindingCategory::Provider,
                FindingKind::ConfigUnreadable,
                "/tmp/shared.json",
                None,
                "provider-agent",
                "provider cannot read",
            ),
            at(
                FindingCategory::Skill,
                FindingKind::ConfigUnreadable,
                "/tmp/shared.json",
                None,
                "skill-agent",
                "skill cannot read",
            ),
            at(
                FindingCategory::Mcp,
                FindingKind::ConfigUnreadable,
                "/tmp/shared.json",
                None,
                "mcp-agent",
                "mcp cannot read",
            ),
        ];
        finalize(&mut findings);
        assert_eq!(findings.len(), 1, "{findings:?}");
        let merged = &findings[0];
        assert_eq!(merged.category, FindingCategory::Mcp);
        assert_eq!(
            merged.also_in,
            vec![FindingCategory::Skill, FindingCategory::Provider]
        );
        assert_eq!(
            merged.agents,
            vec!["mcp-agent", "provider-agent", "skill-agent"]
        );
    }

    #[test]
    fn the_primary_category_does_not_follow_assembly_order() {
        let row = |category, agent| {
            at(
                category,
                FindingKind::ConfigUnreadable,
                "/tmp/shared.json",
                None,
                agent,
                "t",
            )
        };
        let mut first = vec![
            row(FindingCategory::Provider, "p"),
            row(FindingCategory::Skill, "s"),
            row(FindingCategory::Mcp, "m"),
        ];
        let mut second = vec![
            row(FindingCategory::Mcp, "m"),
            row(FindingCategory::Provider, "p"),
            row(FindingCategory::Skill, "s"),
        ];
        finalize(&mut first);
        finalize(&mut second);
        assert_eq!(first[0].category, FindingCategory::Mcp);
        assert_eq!(second[0].category, FindingCategory::Mcp);
        assert_eq!(first[0].also_in, second[0].also_in);
    }

    #[test]
    fn an_id_survives_reordering() {
        let row = |agent| {
            at(
                FindingCategory::Mcp,
                FindingKind::SecretInPlaintext,
                "/tmp/x",
                None,
                agent,
                "t",
            )
        };
        let mut first = vec![row("b"), row("a")];
        let mut second = vec![row("a"), row("b")];
        finalize(&mut first);
        finalize(&mut second);
        let id = |findings: &[Finding], agent: &str| {
            findings
                .iter()
                .find(|f| f.agents == [agent])
                .map(|f| f.id.clone())
                .expect("the row")
        };
        // "a" sorts first, so it keeps the base id whichever way the input came.
        assert_eq!(id(&first, "a"), id(&second, "a"));
        assert_eq!(id(&first, "b"), id(&second, "b"));
        assert!(id(&first, "b").ends_with("-2"), "{}", id(&first, "b"));
    }

    #[test]
    fn a_changed_title_keeps_the_id() {
        let row = |title| {
            at(
                FindingCategory::Skill,
                FindingKind::SkillDrift,
                "/tmp/x",
                Some(3),
                "a",
                title,
            )
        };
        let mut first = vec![row("old wording")];
        let mut second = vec![row("new wording")];
        finalize(&mut first);
        finalize(&mut second);
        assert_eq!(first[0].id, second[0].id);
    }

    #[test]
    fn two_findings_in_one_file_get_distinct_ids() {
        let row = |line, agent| {
            at(
                FindingCategory::Mcp,
                FindingKind::SecretInPlaintext,
                "/tmp/x",
                line,
                agent,
                "t",
            )
        };
        let mut findings = vec![row(Some(1), "a"), row(Some(2), "a"), row(Some(2), "b")];
        finalize(&mut findings);
        let ids: Vec<&str> = findings.iter().map(|f| f.id.as_str()).collect();
        assert_ne!(ids[0], ids[1], "different lines, different hashes");
        assert_eq!(ids[1], ids[2].trim_end_matches("-2"));
        assert_eq!(ids[2], format!("{}-2", ids[1]));
    }
}
