//! Findings and their severity.
//!
//! Decision D1: severity is a property of the finding *kind* and is assigned
//! here, at construction. There is no setter and no public constructor that takes
//! a severity, so the CLI and the UI cannot escalate or suppress a finding.

use crate::model::{Finding, FindingKind, Provenance, Severity};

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
        | FindingKind::McpDivergent => Severity::Attention,

        FindingKind::UnusedAgent | FindingKind::PathAbsent => Severity::Note,
    }
}

impl Finding {
    /// The only way to build a finding. Severity comes from the kind.
    pub fn new(
        kind: FindingKind,
        title: impl Into<String>,
        detail: impl Into<String>,
        evidence: Provenance,
        remediation: Option<String>,
    ) -> Self {
        Self {
            severity: severity_for(kind),
            kind,
            title: title.into(),
            detail: detail.into(),
            evidence,
            remediation,
            agents: Vec::new(),
        }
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

/// Sort blockers first, then attention, then notes; stable within a severity.
pub fn sort(findings: &mut [Finding]) {
    findings.sort_by_key(|f| f.severity);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_is_derived_not_supplied() {
        let f = Finding::new(
            FindingKind::SecretInPlaintext,
            "t",
            "d",
            Provenance::new("/tmp/x", Some(1)),
            None,
        );
        assert_eq!(f.severity, Severity::Blocker);
        assert_eq!(f.severity.exit_code(), 2);
    }

    #[test]
    fn about_keeps_agent_ids_unique_and_ordered() {
        let f = Finding::new(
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
            FindingKind::UnusedAgent,
            "t",
            "d",
            Provenance::new("/tmp/x", None),
            None,
        );
        assert_eq!(f.severity, Severity::Note);
        assert_eq!(f.severity.exit_code(), 0);
    }
}
