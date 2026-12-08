//! Path helpers. `~` expansion is done here and nowhere else.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn expand(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/") {
        home().join(rest)
    } else if raw == "~" {
        home()
    } else {
        PathBuf::from(raw)
    }
}

/// Resolve a registry root. Roots are written relative to `$HOME` when they do
/// not start with `~`: `Library/Application Support/Freebuff` means the one in
/// the home directory, never one under the process's working directory.
pub fn root(raw: &str) -> PathBuf {
    if raw.starts_with('~') {
        expand(raw)
    } else if raw.starts_with('/') {
        PathBuf::from(raw)
    } else {
        home().join(raw)
    }
}

/// Abbreviate the home directory for display. The absolute form is always
/// available through `Provenance.file`.
pub fn display(path: &Path) -> String {
    let home = home();
    match path.strip_prefix(&home) {
        Ok(rest) if !rest.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

pub fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Directories whose executables are wrappers that launch an agent rather than
/// being it. cmux creates a `cmux-cli-shims/<session>/<agent>` script per terminal
/// and puts it on `PATH`, so a hit there says nothing about whether the agent is
/// installed; the real binary is looked for further down `PATH`.
const WRAPPER_ROOTS: &[&str] = &[".cmuxterm"];

/// Resolve a binary as the registry declares it: a bare name is looked for on
/// `$PATH` and in Homebrew's `bin`, while a path (`~/…` or absolute) is checked
/// where it stands — which is how a vendor's own install directory is named. A
/// desktop process starts without the shell that puts Homebrew on `$PATH`, so a
/// name resolved on the ambient `PATH` alone would read a brew-installed CLI as
/// absent.
pub fn binary(declared: &str) -> Option<PathBuf> {
    if declared.starts_with('~') || declared.starts_with('/') {
        let path = root(declared);
        return path.is_file().then_some(path);
    }
    which(declared)
}

/// Resolve a binary name on `$PATH` and in Homebrew's `bin`, ignoring wrapper
/// paths.
pub fn which(bin: &str) -> Option<PathBuf> {
    which_with_prefix(bin, homebrew_prefix())
}

/// The search itself, with Homebrew's prefix handed in rather than read, so a
/// test can pin the env-only rule without touching the process environment.
fn which_with_prefix(bin: &str, prefix: Option<PathBuf>) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let homebrew_bin = prefix.map(|prefix| prefix.join("bin"));

    std::env::split_paths(&path)
        .chain(homebrew_bin)
        .map(|dir| dir.join(bin))
        .find(|candidate| candidate.is_file() && !is_wrapper(candidate))
}

/// Homebrew's prefix, as `HOMEBREW_PREFIX` gives it and from nothing else. A
/// prefix is a property of the installation, so any path tried in its absence
/// would be a guess on a machine that may not have Homebrew at all. `brew
/// shellenv` exports it in a shell; a desktop session is given it once for the
/// processes it starts (see README, Linux prerequisites).
pub fn homebrew_prefix() -> Option<PathBuf> {
    prefix_from_env(std::env::var_os("HOMEBREW_PREFIX"))
}

fn prefix_from_env(value: Option<OsString>) -> Option<PathBuf> {
    let prefix = PathBuf::from(value?);
    (!prefix.as_os_str().is_empty()).then_some(prefix)
}

fn is_wrapper(path: &Path) -> bool {
    is_wrapper_under(path, &home())
}

fn is_wrapper_under(path: &Path, home: &Path) -> bool {
    let under_wrapper = |candidate: &Path| {
        WRAPPER_ROOTS
            .iter()
            .any(|root| candidate.starts_with(home.join(root)))
    };
    under_wrapper(path) || std::fs::canonicalize(path).is_ok_and(|real| under_wrapper(&real))
}

pub fn app_bundle(name: &str) -> PathBuf {
    app_bundle_in(Path::new("/Applications"), name)
}

/// The bundle search itself, with the applications directory handed in rather
/// than fixed, so detection tests can lay out a bundle without one installed.
pub fn app_bundle_in(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.app"))
}

/// The executable a macOS app bundle actually runs. Read from `Info.plist`
/// rather than guessed from the bundle name: Unsloth's is `unsloth-studio` and
/// Zed's is `zed`, so the guess would be a different binary to the one launched.
pub fn bundle_executable(app: &Path) -> Option<PathBuf> {
    let plist = std::fs::read_to_string(app.join("Contents/Info.plist")).ok();
    let name = plist
        .as_deref()
        .and_then(parse_bundle_executable)
        .or_else(|| {
            app.file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
        })?;
    let candidate = app.join("Contents/MacOS").join(name);
    candidate.is_file().then_some(candidate)
}

/// Pull `CFBundleExecutable` out of an XML property list without a plist crate.
pub fn parse_bundle_executable(plist: &str) -> Option<String> {
    let key = plist.find("<key>CFBundleExecutable</key>")?;
    let rest = &plist[key..];
    let start = rest.find("<string>")? + "<string>".len();
    let end = rest[start..].find("</string>")? + start;
    let value = rest[start..end].trim();
    (!value.is_empty()).then(|| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_executable_is_read_from_the_plist() {
        let plist = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Unsloth</string>
  <key>CFBundleExecutable</key><string>unsloth-studio</string>
</dict></plist>"#;
        assert_eq!(
            parse_bundle_executable(plist).as_deref(),
            Some("unsloth-studio")
        );
    }

    #[test]
    fn a_plist_without_the_key_is_not_invented() {
        assert_eq!(parse_bundle_executable("<dict></dict>"), None);
    }

    #[test]
    fn cmux_wrapper_paths_are_not_agent_binaries() {
        let home = Path::new("/Users/tester");
        assert!(is_wrapper_under(
            Path::new("/Users/tester/.cmuxterm/cmux-cli-shims/0419/codex"),
            home
        ));
        assert!(!is_wrapper_under(
            Path::new("/Users/tester/.local/bin/codex"),
            home
        ));
        assert!(!is_wrapper_under(
            Path::new("/opt/homebrew/bin/codex"),
            home
        ));
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("atb-paths-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A declared path is the vendor's own install directory: it is taken where
    /// it stands, and only when the executable is there.
    #[test]
    fn a_declared_path_is_checked_where_it_stands() {
        let dir = scratch("binary");
        let executable = dir.join("atb-agent-binary");
        std::fs::write(&executable, "").unwrap();

        assert_eq!(binary(executable.to_str().unwrap()), Some(executable));
        assert_eq!(
            binary(dir.join("atb-not-installed").to_str().unwrap()),
            None,
            "an absent declared path is not an installation"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `HOMEBREW_PREFIX` is the only source of a Homebrew prefix: given one, its
    /// `bin` is searched; given none, nothing is assumed in its place.
    #[test]
    fn homebrew_bin_is_searched_only_with_a_prefix() {
        let dir = scratch("prefix");
        let prefix = dir.join("brew");
        std::fs::create_dir_all(prefix.join("bin")).unwrap();
        std::fs::write(prefix.join("bin/atb-prefix-binary"), "").unwrap();

        assert_eq!(
            which_with_prefix("atb-prefix-binary", Some(prefix.clone())),
            Some(prefix.join("bin/atb-prefix-binary"))
        );
        assert_eq!(
            which_with_prefix("atb-prefix-binary", None),
            None,
            "without a prefix no Homebrew directory is searched"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_homebrew_prefix_is_read_from_the_environment_alone() {
        assert_eq!(prefix_from_env(None), None);
        assert_eq!(prefix_from_env(Some(OsString::from(""))), None);
        assert_eq!(
            prefix_from_env(Some(OsString::from("/opt/homebrew"))),
            Some(PathBuf::from("/opt/homebrew"))
        );
    }

    #[test]
    fn registry_roots_are_home_relative() {
        assert_eq!(
            root("Library/Application Support/Freebuff"),
            home().join("Library/Application Support/Freebuff")
        );
    }
}
