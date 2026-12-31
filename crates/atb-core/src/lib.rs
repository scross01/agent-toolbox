//! Agent Toolbox core.
//!
//! Discovery, parsing, normalisation and writes live here. The CLI and the Tauri
//! commands are thin callers of this crate, so the two surfaces cannot disagree
//! about what is installed. Nothing in the UI layer parses a config file.

pub mod cache;
pub mod config;
pub mod desktop;
pub mod detect;
pub mod edit;
pub mod error;
pub mod extensions;
pub mod findings;
pub mod hocon;
pub mod ignore;
pub mod jsonc;
pub mod mcp;
pub mod model;
pub mod paths;
pub mod platform;
pub(crate) mod plist;
pub mod providers;
pub mod registry;
pub mod scan;
pub mod secrets;
pub mod skills;
pub mod source;
pub mod time;
pub mod usage;
pub mod write;

pub use model::*;
pub use scan::scan;

/// Supported Agents View API versions, as integers.
pub const AGENTSVIEW_API_MIN: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_format_shape() {
        let s = time::iso_now();
        assert_eq!(s.len(), 20, "{s}");
        assert!(s.ends_with('Z'));
    }

    #[test]
    fn severity_ordering_puts_the_highest_rank_first() {
        let mut v = vec![Severity::Note, Severity::Blocker, Severity::Attention];
        v.sort();
        assert_eq!(
            v,
            vec![Severity::Blocker, Severity::Attention, Severity::Note]
        );
    }

    /// Regression: `Ord` sorts blocker first, so `max()` returned the *least*
    /// severe finding and a scan with nine blocker findings exited 0.
    #[test]
    fn exit_code_follows_worst_not_sort_order() {
        let mut snap = Snapshot {
            schema: 1,
            generated_at: time::iso_now(),
            host: "test".into(),
            duration_ms: 0,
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
                findings: 2,
                ignored: 0,
                broken: 0,
                credentials: 1,
                attention: 1,
                notes: 0,
            },
            agents: vec![],
            mcp: vec![],
            providers: vec![],
            skills: vec![],
            built_in_skills: Vec::new(),
            plugins: Vec::new(),
            hooks: Vec::new(),
            findings: vec![
                Finding::new(
                    FindingCategory::Agent,
                    FindingKind::UnusedAgent,
                    "n",
                    "d",
                    Provenance::new("/x", None),
                    None,
                ),
                Finding::new(
                    FindingCategory::Agent,
                    FindingKind::SecretInPlaintext,
                    "b",
                    "d",
                    Provenance::new("/x", None),
                    None,
                ),
            ],
            ignored_findings: Vec::new(),
            probes: vec![],
            usage: None,
        };
        assert_eq!(snap.worst(), Some(Severity::Blocker));
        assert_eq!(snap.exit_code(), 2);

        // An ignored blocker keeps its severity but is not the worst active one.
        let blocker = snap
            .findings
            .iter()
            .position(|f| f.severity == Severity::Blocker)
            .expect("the blocker");
        snap.findings[blocker].ignored = true;
        assert_eq!(snap.worst(), Some(Severity::Note));
        assert_eq!(snap.exit_code(), 0);
    }
}
