//! Path helpers. `~` expansion is done here and nowhere else.

#[cfg(test)]
use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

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

#[cfg(test)]
thread_local! {
    /// A home chosen for one test scan. The seam exists for the test build only:
    /// a shipped binary always reads the environment. Thread-local, so two tests
    /// that scan their own fixture cannot see each other's choice.
    static HOME_OVERRIDE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Run `f` with `home` in place of the real one until it returns or panics.
/// This is the one seam a whole-scan test needs: every path helper reads it, so
/// no reader can reach the developer's own files.
#[cfg(test)]
pub(crate) fn with_home<T>(home: &Path, f: impl FnOnce() -> T) -> T {
    let previous = HOME_OVERRIDE.with(|cell| cell.replace(Some(home.to_path_buf())));
    let _restore = Restore(previous);
    f()
}

/// Puts the previous home back, even when the scan panics.
#[cfg(test)]
struct Restore(Option<PathBuf>);

#[cfg(test)]
impl Drop for Restore {
    fn drop(&mut self) {
        HOME_OVERRIDE.with(|cell| *cell.borrow_mut() = self.0.take());
    }
}

/// The user's home directory: `HOME` on Unix, `USERPROFILE` on Windows. Each
/// falls back to the other — Git Bash exports `HOME`, but as a POSIX path that a
/// native Windows build cannot resolve, so the native variable wins there.
/// `None` when neither is set: a caller that gates access must refuse, not guess.
pub fn home_opt() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(home) = HOME_OVERRIDE.with(|cell| cell.borrow().clone()) {
        return Some(home);
    }
    let vars: &[&str] = if Os::current() == Os::Windows {
        &["USERPROFILE", "HOME"]
    } else {
        &["HOME", "USERPROFILE"]
    };
    vars.iter()
        .find_map(|var| std::env::var_os(var).filter(|value| !value.is_empty()))
        .map(PathBuf::from)
}

/// The home directory for display and registry paths. It is not an
/// authorization check: a gate must use `home_opt` (see `within_home`).
pub fn home() -> PathBuf {
    home_opt().unwrap_or_else(|| PathBuf::from("/"))
}

pub fn expand(raw: &str) -> PathBuf {
    relocate_lmstudio_home(expand_home(raw))
}

fn expand_home(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/") {
        home().join(rest)
    } else if raw == "~" {
        home()
    } else {
        PathBuf::from(raw)
    }
}

/// LM Studio and Bionic share one data home. When `~/.lmstudio` is absent, the
/// apps keep a `~/.lmstudio-home-pointer` file naming the real directory; a
/// path under the default home is resolved through it so both apps' configs,
/// skills and built-ins are read where the app actually writes them. A pointer
/// that escapes `$HOME` or is malformed is ignored rather than followed.
fn relocate_lmstudio_home(path: PathBuf) -> PathBuf {
    let home = home();
    let default = home.join(".lmstudio");
    let Ok(rest) = path.strip_prefix(&default) else {
        return path;
    };
    let Ok(pointer) = std::fs::read_to_string(home.join(".lmstudio-home-pointer")) else {
        return path;
    };
    let raw = pointer.trim();
    if raw.is_empty() {
        return path;
    }
    let target = if raw == "~" {
        home.clone()
    } else if let Some(tail) = raw.strip_prefix("~/") {
        home.join(tail)
    } else {
        PathBuf::from(raw)
    };
    if !target.is_absolute()
        || target
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
        || !target.starts_with(&home)
    {
        return path;
    }
    target.join(rest)
}

/// Resolve a registry root. Roots are written relative to `$HOME` when they do
/// not start with `~`: `Library/Application Support/Freebuff` means the one in
/// the home directory, never one under the process's working directory.
pub fn root(raw: &str) -> PathBuf {
    let path = if raw.starts_with('~') {
        expand_home(raw)
    } else if raw.starts_with('/') {
        PathBuf::from(raw)
    } else {
        home().join(raw)
    };
    relocate_lmstudio_home(path)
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

/// A binary inside a macOS app bundle is the app: the executable within it
/// is an implementation detail, and the bundle is what was installed.
pub fn short_binary(path: &str) -> String {
    match path.split_once(".app/") {
        Some((bundle, _)) => format!("{bundle}.app"),
        None => path.to_string(),
    }
}

pub fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// The path a desktop opener may act on: `~` expanded, absolute, existing and
/// inside `$HOME`. The same rule writes follow; the shell only spawns.
pub fn opener_target(path: &str) -> Result<PathBuf, String> {
    let target = expand(path);
    if !target.is_absolute() {
        return Err(format!("{path} is not an absolute path"));
    }
    // Follow a link here: a broken one has nothing to open. (The registry's
    // `exists` is symlink-aware for a different question.)
    if !target.exists() {
        return Err(format!("{path} does not exist"));
    }
    if !within_home(&target) {
        return Err(format!(
            "{path} is outside the home directory; Agent Toolbox does not open it"
        ));
    }
    Ok(target)
}

/// Whether a write may touch this path. The scope is the user's home, in the
/// form they wrote it and in canonical form (macOS `/tmp` is one example). A
/// path that is not there is judged by its canonical parent. With no home to
/// judge against, nothing is inside it.
pub fn within_home(path: &Path) -> bool {
    within_home_at(path, home_opt().as_deref())
}

fn within_home_at(path: &Path, home: Option<&Path>) -> bool {
    let Some(home) = home.filter(|home| !home.as_os_str().is_empty()) else {
        return false;
    };
    // `$HOME/../other` starts with `$HOME` lexically but is not inside it.
    if path
        .components()
        .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return false;
    }
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    let candidate = match std::fs::canonicalize(path) {
        Ok(real) => real,
        Err(_) => match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => match std::fs::canonicalize(parent) {
                Ok(parent) => parent.join(name),
                Err(_) => return false,
            },
            _ => return false,
        },
    };
    candidate.starts_with(&home)
}

/// The file a write must land in. A symlinked path resolves to the file it
/// points at, so a toggle edits the dotfiles file the user linked instead of
/// replacing the link with a regular file. A missing path is a new file and is
/// returned unchanged: there is nothing to follow.
pub fn resolve_target(path: &Path) -> PathBuf {
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    if !is_link {
        return path.to_path_buf();
    }
    match std::fs::canonicalize(path) {
        Ok(real) => strip_verbatim(real),
        Err(_) => path.to_path_buf(),
    }
}

/// Windows canonicalize returns a verbatim path (`\\?\C:\…`, or
/// `\\?\UNC\server\share` for a share). The prefix is stripped so the resolved
/// path compares equal to a registry path and reads as the user writes it. Other
/// platforms return the path as it is.
fn strip_verbatim(path: PathBuf) -> PathBuf {
    let Some(rest) = path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) else {
        return path;
    };
    match rest.strip_prefix("UNC\\") {
        Some(share) => PathBuf::from(format!(r"\\{share}")),
        None => PathBuf::from(rest),
    }
}

/// Paths whose executables launch an agent rather than being it. cmux creates a
/// `cmux-cli-shims/<session>/<agent>` script per terminal and puts it on `PATH`,
/// and its app bundle ships the same launch scripts in `Contents/Resources/bin`;
/// a hit in either says nothing about whether the agent is installed, so the real
/// binary is looked for further down `PATH`.
const WRAPPER_ROOTS: &[&str] = &[
    "~/.cmuxterm",
    "/Applications/cmux.app/Contents/Resources/bin",
];

/// Path segments that carry per-terminal wrapper scripts inside a mounted
/// application image. seance (an AppImage) puts its launch scripts under
/// `/usr/share/seance/bin` inside its mount
/// (`/tmp/.mount_seance*/usr/share/seance/bin`), and the mount suffix changes
/// on every run, so the path is matched by these segments rather than a root.
const WRAPPER_SEGMENTS: &[&[&str]] = &[&["usr", "share", "seance", "bin"]];

/// Resolve a binary as the registry declares it: a bare name is looked for on
/// `$PATH` and in Homebrew's `bin`, while a path (`~/…` or absolute) is checked
/// where it stands — which is how a vendor's own install directory is named. A
/// desktop process starts without the shell that puts Homebrew on `$PATH`, so a
/// name resolved on the ambient `PATH` alone would read a brew-installed CLI as
/// absent.
pub fn binary_on(declared: &str, os: Os) -> Option<PathBuf> {
    if declared.starts_with('~') || declared.starts_with('/') {
        let path = root(declared);
        return executable_candidates(&path, os)
            .into_iter()
            .find(|candidate| candidate.is_file());
    }
    which_on(declared, os)
}

fn which_on(bin: &str, os: Os) -> Option<PathBuf> {
    which_with_prefix(bin, homebrew_prefix(), os)
}

/// The search itself, with Homebrew's prefix and the platform handed in rather
/// than read, so a test can pin the rules without touching the process
/// environment. Homebrew is a Unix installation, so its `bin` is never searched
/// for a Windows build.
fn which_with_prefix(bin: &str, prefix: Option<PathBuf>, os: Os) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let homebrew_bin = prefix
        .filter(|_| os != Os::Windows)
        .map(|prefix| prefix.join("bin"));

    std::env::split_paths(&path)
        .chain(homebrew_bin)
        .flat_map(|dir| executable_candidates(&dir.join(bin), os))
        .find(|candidate| candidate.is_file() && !is_wrapper(candidate))
}

/// A declared executable and its platform's suffixes. On Windows a bare name
/// such as `claude` is installed as `claude.exe` or an npm `claude.cmd`, so the
/// bare file alone would read as absent.
fn executable_candidates(path: &Path, os: Os) -> Vec<PathBuf> {
    let mut out = vec![path.to_path_buf()];
    if os == Os::Windows && path.extension().is_none() {
        for suffix in ["exe", "cmd", "bat", "com"] {
            out.push(path.with_extension(suffix));
        }
    }
    out
}

fn in_wrapper_image(parts: &[String]) -> bool {
    WRAPPER_SEGMENTS.iter().any(|segments| {
        parts.windows(segments.len()).any(|window| {
            window
                .iter()
                .zip(segments.iter())
                .all(|(part, want)| part == want)
        })
    })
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
    let under_wrapper = |candidate: &Path| {
        WRAPPER_ROOTS
            .iter()
            .any(|raw| candidate.starts_with(root(raw)))
            || in_wrapper_image(
                &candidate
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>(),
            )
    };
    under_wrapper(path) || std::fs::canonicalize(path).is_ok_and(|real| under_wrapper(&real))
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
    fn a_chosen_home_is_used_and_put_back() {
        let real = home();
        let scratch = scratch("override");

        with_home(&scratch, || {
            assert_eq!(home(), scratch);
            assert_eq!(expand("~/.x.json"), scratch.join(".x.json"));
            assert_eq!(display(&scratch.join("a")), "~/a");
        });

        assert_eq!(home(), real, "the real home is back after the scan");
        std::fs::remove_dir_all(&scratch).ok();
    }

    /// With no home to judge against, every path is outside it: the gate must
    /// refuse rather than treat `/` as the home and allow everything.
    #[test]
    fn an_unknown_home_is_never_inside() {
        let scratch = scratch("no-home");
        assert!(!within_home_at(Path::new("/etc/passwd"), None));
        assert!(!within_home_at(
            Path::new("/etc/passwd"),
            Some(Path::new(""))
        ));
        assert!(within_home_at(&scratch.join("x"), Some(&scratch)));
        assert!(!within_home_at(Path::new("/etc/passwd"), Some(&scratch)));
        std::fs::remove_dir_all(&scratch).ok();
    }

    /// The opener's rule is the write rule: absolute, existing and inside home.
    #[test]
    fn an_opener_target_is_absolute_existing_and_inside_home() {
        let home = scratch("opener");
        let file = home.join("notes.txt");
        std::fs::write(&file, "x").unwrap();
        with_home(&home, || {
            assert_eq!(opener_target(file.to_str().unwrap()).unwrap(), file);
            assert!(opener_target("relative/path").is_err());
            assert!(opener_target(home.join("missing").to_str().unwrap()).is_err());
            assert!(
                opener_target("/etc/passwd").is_err(),
                "a path outside home is refused even when it exists"
            );
        });
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_parent_segment_is_never_inside_home() {
        let scratch = scratch("dotdot");
        with_home(&scratch, || {
            assert!(!within_home(&scratch.join("../elsewhere")));
        });
        std::fs::remove_dir_all(&scratch).ok();
    }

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
        with_home(Path::new("/Users/tester"), || {
            assert!(is_wrapper(Path::new(
                "/Users/tester/.cmuxterm/cmux-cli-shims/0419/codex"
            )));
            assert!(
                is_wrapper(Path::new(
                    "/Applications/cmux.app/Contents/Resources/bin/agy"
                )),
                "the app bundle ships the same launch scripts"
            );
            assert!(!is_wrapper(Path::new("/Users/tester/.local/bin/codex")));
            assert!(!is_wrapper(Path::new("/opt/homebrew/bin/codex")));
        });
    }

    /// seance runs as an AppImage and puts its launch scripts under
    /// `/usr/share/seance/bin` inside the mount, whose random suffix changes
    /// per run. Any such mount path is a wrapper, never an agent binary.
    #[test]
    fn seance_mount_wrapper_paths_are_not_agent_binaries() {
        with_home(Path::new("/home/tester"), || {
            assert!(is_wrapper(Path::new(
                "/tmp/.mount_seanceonhJPh/usr/share/seance/bin/claude"
            )));
            assert!(is_wrapper(Path::new(
                "/tmp/.mount_seanceAbCdEf/usr/share/seance/bin/codex"
            )));
            assert!(!is_wrapper(Path::new("/usr/share/seance/other/claude")));
            assert!(!is_wrapper(Path::new("/home/tester/.local/bin/claude")));
        });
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

        assert_eq!(
            binary_on(executable.to_str().unwrap(), Os::current()),
            Some(executable)
        );
        assert_eq!(
            binary_on(
                dir.join("atb-not-installed").to_str().unwrap(),
                Os::current()
            ),
            None,
            "an absent declared path is not an installation"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `HOMEBREW_PREFIX` is the only source of a Homebrew prefix: given one, its
    /// `bin` is searched; given none, nothing is assumed in its place.
    #[test]
    fn homebrew_bin_is_searched_only_with_a_prefix_on_unix() {
        let dir = scratch("prefix");
        let prefix = dir.join("brew");
        std::fs::create_dir_all(prefix.join("bin")).unwrap();
        std::fs::write(prefix.join("bin/atb-prefix-binary"), "").unwrap();

        assert_eq!(
            which_with_prefix("atb-prefix-binary", Some(prefix.clone()), Os::Linux),
            Some(prefix.join("bin/atb-prefix-binary"))
        );
        assert_eq!(
            which_with_prefix("atb-prefix-binary", None, Os::Linux),
            None,
            "without a prefix no Homebrew directory is searched"
        );
        assert_eq!(
            which_with_prefix("atb-prefix-binary", Some(prefix.clone()), Os::Windows),
            None,
            "Homebrew is not an installation source on Windows"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Windows installs `claude` as `claude.exe` or an npm shim `claude.cmd`;
    /// without the suffixes a present CLI reads as absent.
    #[test]
    fn windows_binaries_try_their_executable_suffixes() {
        let dir = scratch("exe");
        let exe = dir.join("atb-agent.exe");
        std::fs::write(&exe, "").unwrap();

        let bare = dir.join("atb-agent");
        let candidates = executable_candidates(&bare, Os::Windows);
        assert!(candidates.contains(&exe));
        assert_eq!(
            binary_on(bare.to_str().unwrap(), Os::Windows),
            Some(exe.clone()),
            "a bare declared name resolves to its .exe"
        );
        assert!(
            !executable_candidates(&dir.join("atb-agent"), Os::Macos)
                .iter()
                .any(|path| path.extension().is_some()),
            "Unix names carry no implicit suffix"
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

    /// A verbatim path is what Windows canonicalize returns; the prefix is
    /// dropped so the path reads and compares as the user wrote it.
    #[test]
    fn windows_verbatim_paths_lose_their_prefix() {
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\C:\work\config.json")),
            PathBuf::from(r"C:\work\config.json")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\UNC\nas\share\config.json")),
            PathBuf::from(r"\\nas\share\config.json")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from("/home/me/config.json")),
            PathBuf::from("/home/me/config.json")
        );
    }

    #[test]
    fn registry_roots_are_home_relative() {
        assert_eq!(
            root("Library/Application Support/Freebuff"),
            home().join("Library/Application Support/Freebuff")
        );
    }

    /// The LM Studio pointer relocates the shared home for both apps, including
    /// paths rooted below it; a missing pointer keeps `~/.lmstudio`.
    #[test]
    fn the_lmstudio_home_pointer_relocates_the_shared_home() {
        let scratch = scratch("lmstudio-pointer");
        with_home(&scratch, || {
            assert_eq!(
                root("~/.lmstudio/apps/bionic/.internal/ng-mcp.json"),
                scratch.join(".lmstudio/apps/bionic/.internal/ng-mcp.json")
            );
            std::fs::write(
                scratch.join(".lmstudio-home-pointer"),
                "~/.cache/lm-studio\n",
            )
            .unwrap();
            assert_eq!(
                root("~/.lmstudio/apps/bionic/.internal/ng-mcp.json"),
                scratch.join(".cache/lm-studio/apps/bionic/.internal/ng-mcp.json")
            );
            assert_eq!(
                root(".lmstudio/skills"),
                scratch.join(".cache/lm-studio/skills")
            );
            // A pointer outside home is not followed.
            std::fs::write(scratch.join(".lmstudio-home-pointer"), "/etc/lmstudio\n").unwrap();
            assert_eq!(root("~/.lmstudio/skills"), scratch.join(".lmstudio/skills"));
        });
        std::fs::remove_dir_all(&scratch).ok();
    }

    /// A macOS app's executable shows as its bundle; a plain binary is not
    /// touched.
    #[test]
    fn a_bundle_binary_shortens_to_its_app() {
        assert_eq!(
            short_binary("/Applications/X.app/Contents/MacOS/X"),
            "/Applications/X.app"
        );
        assert_eq!(short_binary("/usr/local/bin/atb"), "/usr/local/bin/atb");
    }
}
