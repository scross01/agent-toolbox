//! Which registry paths apply on which operating system.
//!
//! A configuration location is one of three kinds: common to every platform
//! (`~/.claude`), shared by the Unix systems but not Windows (`~/.config`,
//! `~/.local/state`), or specific to one platform (`Library/Application
//! Support`, `%APPDATA%`). A scan resolves only the paths that apply to the
//! machine it runs on, so a Mac never probes a Windows directory and a Linux
//! box never reports a macOS one as absent.
//!
//! Windows paths are written home-relative like the rest: `AppData/Roaming` is
//! `%APPDATA%` and `AppData/Local` is `%LOCALAPPDATA%`.
//!
//! `~/.config` is the one family that needs a rule rather than a platform tag:
//! it is Unix-only unless the vendor documents reading `%USERPROFILE%\.config`
//! on Windows, as OpenCode, Amp, Kilo, Crush and the shared `agents` hub do.
//! Where a vendor moves to `%APPDATA%` on Windows, its `~/.config` entry stays
//! Unix-only and the Windows location is declared beside it (Zed, goose,
//! `devin`). A vendor's `~/.config` entries must agree with one another;
//! `registry::tests::config_paths_of_one_vendor_agree_on_their_platforms` holds
//! them to it.

use crate::paths;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Macos,
    Linux,
    Windows,
}

impl Os {
    /// The platform this build is running on. Tests that exercise another
    /// platform's path list pass an `Os` explicitly instead.
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Os::Macos => "macOS",
            Os::Linux => "Linux",
            Os::Windows => "Windows",
        }
    }
}

pub static ALL: [Os; 3] = [Os::Macos, Os::Linux, Os::Windows];
pub static UNIX: [Os; 2] = [Os::Macos, Os::Linux];
static MACOS_ONLY: [Os; 1] = [Os::Macos];
static LINUX_ONLY: [Os; 1] = [Os::Linux];
static WINDOWS_ONLY: [Os; 1] = [Os::Windows];

/// A registry location and the platforms it exists on.
#[derive(Clone, Copy, Debug)]
pub struct ScanPath {
    pub raw: &'static str,
    pub os: &'static [Os],
}

impl ScanPath {
    pub fn applies_to(&self, os: Os) -> bool {
        self.os.contains(&os)
    }

    pub fn applies_here(&self) -> bool {
        self.applies_to(Os::current())
    }
}

pub const fn common(raw: &'static str) -> ScanPath {
    ScanPath { raw, os: &ALL }
}

pub const fn unix(raw: &'static str) -> ScanPath {
    ScanPath { raw, os: &UNIX }
}

pub const fn macos(raw: &'static str) -> ScanPath {
    ScanPath {
        raw,
        os: &MACOS_ONLY,
    }
}

pub const fn linux(raw: &'static str) -> ScanPath {
    ScanPath {
        raw,
        os: &LINUX_ONLY,
    }
}

pub const fn windows(raw: &'static str) -> ScanPath {
    ScanPath {
        raw,
        os: &WINDOWS_ONLY,
    }
}

/// The absolute path for a spec on this machine, or `None` when the location
/// belongs to another platform and must not be probed at all.
pub fn resolve(spec: &ScanPath) -> Option<PathBuf> {
    resolve_on(spec, Os::current())
}

pub fn resolve_on(spec: &ScanPath, os: Os) -> Option<PathBuf> {
    spec.applies_to(os).then(|| paths::root(spec.raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_applies_to_exactly_its_platforms() {
        assert!(common("~/.claude").applies_to(Os::Macos));
        assert!(common("~/.claude").applies_to(Os::Linux));
        assert!(common("~/.claude").applies_to(Os::Windows));

        assert!(unix("~/.config/opencode").applies_to(Os::Macos));
        assert!(unix("~/.config/opencode").applies_to(Os::Linux));
        assert!(!unix("~/.config/opencode").applies_to(Os::Windows));

        assert!(macos("Library/Application Support/Claude").applies_to(Os::Macos));
        assert!(!macos("Library/Application Support/Claude").applies_to(Os::Linux));
        assert!(!macos("Library/Application Support/Claude").applies_to(Os::Windows));

        assert!(!linux(".config/CherryStudio").applies_to(Os::Macos));
        assert!(linux(".config/CherryStudio").applies_to(Os::Linux));
        assert!(!linux(".config/CherryStudio").applies_to(Os::Windows));

        assert!(windows("AppData/Roaming/Claude").applies_to(Os::Windows));
        assert!(!windows("AppData/Roaming/Claude").applies_to(Os::Macos));
        assert!(!windows("AppData/Roaming/Claude").applies_to(Os::Linux));
    }

    #[test]
    fn a_location_for_another_platform_is_not_resolved() {
        let spec = windows("AppData/Roaming/Claude");
        assert_eq!(resolve_on(&spec, Os::Linux), None);
        assert_eq!(
            resolve_on(&spec, Os::Windows),
            Some(paths::home().join(spec.raw))
        );
        // The running platform is the default, so the common case is one call.
        let here = common(".claude");
        assert!(resolve(&here).is_some());
    }

    #[test]
    fn every_build_reports_one_of_the_three_platforms() {
        assert!(ALL.contains(&Os::current()));
    }
}
