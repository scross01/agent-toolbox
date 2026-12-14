//! The one source-file read: probe, unknown-agent note and text in one place.
//!
//! Readers keep their own finding wording (it is user-visible and differs by
//! domain), but the probe bookkeeping is written once.

use crate::cache::FileCache;
use crate::model::{Finding, Probe, ProbeResult};
use std::path::Path;

/// The sinks one source read writes to.
pub(crate) struct Sinks<'a> {
    pub probes: &'a mut Vec<Probe>,
    pub findings: &'a mut Vec<Finding>,
    pub unknown: &'a mut Vec<String>,
}

/// What one source path yielded: its text, its display label, and the index of
/// the probe this read pushed (a caller may mark it after parsing).
pub(crate) struct SourceRead {
    pub raw: String,
    pub display: String,
    pub probe_at: usize,
}

/// Read one source file. A missing file is an absent probe; any other failure
/// is an unreadable probe, the caller's finding and an unknown-agent note.
/// `finding` builds the finding from the display label and the error, so each
/// domain keeps its own wording.
pub(crate) fn read_source_file(
    sinks: &mut Sinks<'_>,
    path: &Path,
    label: &str,
    files: &FileCache,
    owners: &[&str],
    finding: impl FnOnce(&str, &std::io::Error) -> Finding,
) -> Option<SourceRead> {
    let display = crate::paths::display(path);
    match files.read_to_string(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            sinks.probes.push(Probe {
                path: display,
                label: label.to_string(),
                result: ProbeResult::Absent,
                detail: None,
            });
            None
        }
        Ok(raw) => {
            let probe_at = sinks.probes.len();
            sinks.probes.push(Probe {
                path: display.clone(),
                label: label.to_string(),
                result: ProbeResult::Found,
                detail: None,
            });
            Some(SourceRead {
                raw: raw.to_string(),
                display,
                probe_at,
            })
        }
        Err(err) => {
            sinks.probes.push(Probe {
                path: display.clone(),
                label: label.to_string(),
                result: ProbeResult::Unreadable,
                detail: Some(err.to_string()),
            });
            sinks.findings.push(finding(&display, &err));
            for owner in owners {
                if !sinks.unknown.iter().any(|id| id == owner) {
                    sinks.unknown.push((*owner).to_string());
                }
            }
            None
        }
    }
}
