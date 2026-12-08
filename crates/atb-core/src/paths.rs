//! Path helpers. `~` expansion is done here and nowhere else.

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

/// Resolve a binary name on `$PATH`, ignoring wrapper paths.
pub fn which(bin: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(bin);
        if candidate.is_file() && !is_wrapper(&candidate) {
            return Some(candidate);
        }
    }
    None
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
    Path::new("/Applications").join(format!("{name}.app"))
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

    #[test]
    fn registry_roots_are_home_relative() {
        assert_eq!(
            root("Library/Application Support/Freebuff"),
            home().join("Library/Application Support/Freebuff")
        );
    }
}
