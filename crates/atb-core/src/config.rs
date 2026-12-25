//! The user's own settings, at `~/.config/agent-toolbox/config.toml`.
//!
//! TOML because the file is meant to be hand-edited, and `toml_edit` keeps a
//! user's comments and ordering when the panel writes a value back. The
//! Agents View endpoint lives here.
//!
//! The endpoint is loopback-only, matching decision D2: usage is read over HTTP
//! from a daemon on this machine, never from its database and never across the
//! network.
//!
//! The Agents View token is the one setting kept outside that file. It is a
//! credential, so it lives in `agentsview.token` beside it: written `0600`,
//! never echoed back, and never taken through the settings write, whose backup
//! and undo journal would copy it. An empty or absent file means no token is
//! stored and the daemon's own token is used.

use crate::paths;
use crate::write::{self, Plan};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_AGENTSVIEW_URL: &str = "http://127.0.0.1:8080";

/// The token file beside `config.toml`. It holds one line: the bearer token.
pub const TOKEN_FILE: &str = "agentsview.token";

/// What the panel receives. The file paths are shown so a terminal user can
/// find the same settings without the GUI, and the token is only ever reported
/// as set or not: its value never leaves the process that read it.
#[derive(Debug, Clone, Serialize)]
pub struct ConfigView {
    /// Absent when the user has not chosen an endpoint, so the probe falls back
    /// to the daemon's runtime record and then to the default.
    pub agentsview_url: Option<String>,
    /// Whether a token is stored in `token_file`. The token itself is never
    /// returned.
    pub agentsview_token_set: bool,
    pub default_url: &'static str,
    pub config_file: String,
    pub token_file: String,
}

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub agentsview_url: Option<String>,
    pub agentsview_token: Option<String>,
}

pub fn dir() -> PathBuf {
    paths::home().join(".config/agent-toolbox")
}

pub fn path() -> PathBuf {
    dir().join("config.toml")
}

pub fn token_path() -> PathBuf {
    dir().join(TOKEN_FILE)
}

impl Config {
    pub fn load() -> Self {
        let mut config = Self::default();
        if let Ok(text) = fs::read_to_string(path())
            && let Ok(doc) = text.parse::<toml_edit::DocumentMut>()
        {
            config.agentsview_url = doc
                .get("agentsview_url")
                .and_then(|item| item.as_str())
                .map(str::to_string);
        }
        config.agentsview_token = fs::read_to_string(token_path())
            .ok()
            .map(|text| text.trim().to_string())
            .filter(|token| !token.is_empty());
        config
    }
}

pub fn view() -> ConfigView {
    let config = Config::load();
    ConfigView {
        agentsview_url: config.agentsview_url,
        agentsview_token_set: config.agentsview_token.is_some(),
        default_url: DEFAULT_AGENTSVIEW_URL,
        config_file: paths::display(&path()),
        token_file: paths::display(&token_path()),
    }
}

/// One setting's change, independent of the wire or command-line shape.
/// `Keep` leaves the stored value alone, `Clear` removes it and `Set` replaces
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingPatch<T> {
    Keep,
    Clear,
    Set(T),
}

/// The change both settings receive. The HTTP and desktop wire shape always
/// carries a URL field, so a missing URL clears the override; the CLI omits a
/// field it was not given, so omission there maps to `Keep`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsPatch {
    pub agentsview_url: SettingPatch<String>,
    pub agentsview_token: SettingPatch<String>,
}

/// What a save request carries, in the shell's own words. Both shells decode
/// this one shape, so the field name cannot drift between them.
#[derive(Debug, serde::Deserialize)]
pub struct SaveConfigRequest {
    #[serde(default)]
    pub agentsview_url: Option<String>,
    /// Absent leaves the stored token alone; an empty string clears it.
    #[serde(default)]
    pub agentsview_token: Option<String>,
}

impl SaveConfigRequest {
    /// Map the shared wire shape onto the core patch. Missing, null or blank
    /// URL clears the override; an absent or null token leaves it intact, and
    /// an empty token clears it.
    pub fn patch(&self) -> SettingsPatch {
        SettingsPatch {
            agentsview_url: match self.agentsview_url.as_deref() {
                Some(raw) if !raw.trim().is_empty() => SettingPatch::Set(raw.to_string()),
                _ => SettingPatch::Clear,
            },
            agentsview_token: match self.agentsview_token.as_deref() {
                None => SettingPatch::Keep,
                Some(raw) if raw.trim().is_empty() => SettingPatch::Clear,
                Some(raw) => SettingPatch::Set(raw.to_string()),
            },
        }
    }
}

/// Save both settings through the one validated transaction.
pub fn save(request: &SaveConfigRequest) -> Result<(), crate::error::CoreError> {
    apply_patch(&request.patch())
}

/// Apply one settings patch to the user's files.
pub fn apply_patch(patch: &SettingsPatch) -> Result<(), crate::error::CoreError> {
    apply_settings_at(patch, &path(), &token_path(), &write::data_dir())
}

fn validate_url_patch(
    patch: &SettingPatch<String>,
) -> Result<SettingPatch<String>, crate::error::CoreError> {
    match patch {
        SettingPatch::Keep => Ok(SettingPatch::Keep),
        SettingPatch::Clear => Ok(SettingPatch::Clear),
        SettingPatch::Set(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                Ok(SettingPatch::Clear)
            } else {
                normalize_url(trimmed)
                    .map(SettingPatch::Set)
                    .map_err(crate::error::CoreError::Refused)
            }
        }
    }
}

fn validate_token_patch(
    patch: &SettingPatch<String>,
) -> Result<SettingPatch<String>, crate::error::CoreError> {
    match patch {
        SettingPatch::Keep => Ok(SettingPatch::Keep),
        SettingPatch::Clear => Ok(SettingPatch::Clear),
        SettingPatch::Set(raw) => {
            let token = raw.trim();
            if token.is_empty() {
                Ok(SettingPatch::Clear)
            } else if token.contains('\r') || token.contains('\n') {
                Err(crate::error::CoreError::Refused(
                    "the token contains a line break".into(),
                ))
            } else {
                Ok(SettingPatch::Set(token.to_string()))
            }
        }
    }
}

/// Inject one failure point in a settings transaction. Production always uses
/// the default (no injected failure).
#[derive(Debug, Clone, Copy, Default)]
struct SettingsFaults {
    fail_token_write: bool,
    fail_url_write: bool,
    fail_token_restore: bool,
}

/// Apply one patch to `file` (the URL TOML) and `token_file` under one journal
/// lock. The token is written first and the URL second. An ordinary failure of
/// the URL write restores the previous token from memory and reports the
/// compensation separately; no token value enters an error string or a file.
///
/// Interruption window: there is no process-crash atomicity guarantee. A
/// process that dies after the token write and before the URL write leaves the
/// new token beside the old endpoint. That narrow window is the only unpaired
/// state; ordinary write failures restore the previous token before returning.
fn apply_settings_at(
    patch: &SettingsPatch,
    file: &Path,
    token_file: &Path,
    data_dir: &Path,
) -> Result<(), crate::error::CoreError> {
    apply_settings_at_with(patch, file, token_file, data_dir, SettingsFaults::default())
}

fn apply_settings_at_with(
    patch: &SettingsPatch,
    file: &Path,
    token_file: &Path,
    data_dir: &Path,
    faults: SettingsFaults,
) -> Result<(), crate::error::CoreError> {
    // Validate both values before any lock, directory or file changes.
    let url_action = validate_url_patch(&patch.agentsview_url)?;
    let token_action = validate_token_patch(&patch.agentsview_token)?;
    if matches!(url_action, SettingPatch::Keep) && matches!(token_action, SettingPatch::Keep) {
        return Ok(());
    }

    // One journal guard covers the token write, the URL write and any token
    // compensation, so no other apply can observe or interleave with half of a
    // paired change.
    let lock = write::lock_journal(data_dir).map_err(|error| {
        crate::error::CoreError::Refused(format!(
            "cannot lock {}: {error}",
            paths::display(data_dir)
        ))
    })?;

    // Parse the original TOML and bind the URL plan before mutation. A file
    // that does not parse is refused before the token is touched.
    let url_plan = match &url_action {
        SettingPatch::Keep => None,
        action => {
            let plan = build_url_plan(file, action)?;
            (!plan.is_noop()).then_some(plan)
        }
    };

    let token_changes = !matches!(token_action, SettingPatch::Keep);
    let previous_token = if token_changes {
        read_previous_token(token_file)?
    } else {
        None
    };

    let mut token_applied = false;
    if token_changes {
        if faults.fail_token_write {
            return Err(crate::error::CoreError::Refused(format!(
                "cannot write {}: simulated failure",
                paths::display(token_file)
            )));
        }
        apply_token_action(token_file, &token_action)?;
        token_applied = true;
    }

    if let Some(plan) = url_plan {
        let apply_url = || -> Result<(), crate::error::CoreError> {
            if faults.fail_url_write {
                return Err(crate::error::CoreError::Refused(format!(
                    "cannot write {}: simulated failure",
                    paths::display(&plan.target)
                )));
            }
            if let Some(parent) = plan.target.parent() {
                fs::create_dir_all(parent).map_err(|error| {
                    crate::error::CoreError::Refused(format!(
                        "cannot create {}: {error}",
                        paths::display(parent)
                    ))
                })?;
            }
            write::apply_owned_locked_in(&plan, data_dir, &lock)
                .map(|_applied| ())
                .map_err(|error| {
                    crate::error::CoreError::Refused(format!(
                        "cannot write {}: {error}",
                        paths::display(&plan.target)
                    ))
                })
        };
        if let Err(url_error) = apply_url() {
            if token_applied {
                return match restore_token(
                    token_file,
                    previous_token.as_deref(),
                    faults.fail_token_restore,
                ) {
                    Ok(()) => Err(crate::error::CoreError::Refused(format!(
                        "{url_error}; the previous token was restored"
                    ))),
                    Err(restore_error) => Err(crate::error::CoreError::Refused(format!(
                        "{url_error}; restoring the previous token failed: {restore_error}"
                    ))),
                };
            }
            return Err(url_error);
        }
    }

    Ok(())
}

fn build_url_plan(
    file: &Path,
    action: &SettingPatch<String>,
) -> Result<Plan, crate::error::CoreError> {
    let (existing, created) = match fs::read_to_string(file) {
        Ok(text) => (text, false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (String::new(), true),
        Err(error) => {
            return Err(crate::error::CoreError::Refused(format!(
                "cannot read {}: {error}",
                paths::display(file)
            )));
        }
    };
    let mut doc = existing
        .parse::<toml_edit::DocumentMut>()
        .map_err(|_error| {
            crate::error::CoreError::Refused(format!(
                "{} does not parse as TOML",
                paths::display(file)
            ))
        })?;
    match action {
        SettingPatch::Set(url) => {
            doc["agentsview_url"] = toml_edit::value(url.clone());
        }
        SettingPatch::Clear => {
            doc.remove("agentsview_url");
        }
        SettingPatch::Keep => {
            return Err(crate::error::CoreError::Refused(
                "an internal settings plan cannot keep every URL while building a write".into(),
            ));
        }
    }
    let target = paths::resolve_target(file);
    Ok(if created {
        Plan::create(target, doc.to_string(), "agentsview_url")
    } else {
        Plan::new(target, existing, doc.to_string(), "agentsview_url")
    })
}

fn read_previous_token(file: &Path) -> Result<Option<String>, crate::error::CoreError> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(crate::error::CoreError::Refused(format!(
            "cannot read {}: {error}",
            paths::display(file)
        ))),
    }
}

fn apply_token_action(
    file: &Path,
    action: &SettingPatch<String>,
) -> Result<(), crate::error::CoreError> {
    match action {
        SettingPatch::Keep => Ok(()),
        SettingPatch::Clear => match fs::remove_file(file) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(crate::error::CoreError::Refused(format!(
                "cannot remove {}: {error}",
                paths::display(file)
            ))),
        },
        SettingPatch::Set(token) => write::replace_private(file, token).map_err(|error| {
            crate::error::CoreError::Refused(format!(
                "cannot write {}: {error}",
                paths::display(file)
            ))
        }),
    }
}

fn restore_token(file: &Path, previous: Option<&str>, fail: bool) -> Result<(), String> {
    if fail {
        return Err(format!(
            "cannot write {}: simulated failure",
            paths::display(file)
        ));
    }
    match previous {
        Some(content) => write::replace_private(file, content)
            .map_err(|error| format!("cannot write {}: {error}", paths::display(file))),
        None => match fs::remove_file(file) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("cannot remove {}: {error}", paths::display(file))),
        },
    }
}

/// Set or clear the endpoint. `None` (or an empty string) removes the key so the
/// probe falls back to the daemon's own record.
pub fn save_agentsview_url(raw: Option<&str>) -> Result<(), crate::error::CoreError> {
    save_agentsview_url_at(raw, &path(), &write::data_dir())
}

/// The save itself, with the config file and the data directory handed in: the
/// settings write is a write like any other, so it goes through the same
/// backup, atomic replace and journal entry as a toggle. A test keeps both in a
/// scratch directory instead of the user's `$HOME`.
pub fn save_agentsview_url_at(
    raw: Option<&str>,
    file: &Path,
    data_dir: &Path,
) -> Result<(), crate::error::CoreError> {
    let agentsview_url = match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => SettingPatch::Set(value.to_string()),
        None => SettingPatch::Clear,
    };
    let patch = SettingsPatch {
        agentsview_url,
        agentsview_token: SettingPatch::Keep,
    };
    apply_settings_at(&patch, file, &token_path(), data_dir)
}

/// Store the token in its private file, or remove the file when `raw` is empty.
/// It never goes through the settings write: that would put it in a backup and
/// the undo journal.
pub fn save_agentsview_token(raw: &str) -> Result<(), String> {
    save_agentsview_token_at(raw, &token_path())
}

/// The token save with the file handed in, so a test stays in a scratch
/// directory. One line, `0600`, replaced atomically.
pub fn save_agentsview_token_at(raw: &str, file: &Path) -> Result<(), String> {
    // The token becomes a header value: validate it before touching the file.
    let action = validate_token_patch(&SettingPatch::Set(raw.to_string()))
        .map_err(|error| error.to_string())?;
    apply_token_action(file, &action).map_err(|error| error.to_string())
}

/// Split an authority into its host and optional port. `None` when it is not
/// `host`, `host:port`, `[v6]` or `[v6]:port`: an unbracketed IPv6 address is
/// refused because its last group cannot be told from a port.
fn host_and_port(authority: &str) -> Option<(&str, Option<u16>)> {
    let (host, port) = if authority.starts_with('[') {
        let close = authority.find(']')?;
        let tail = &authority[close + 1..];
        let port = if tail.is_empty() {
            None
        } else {
            Some(tail.strip_prefix(':')?)
        };
        (&authority[..=close], port)
    } else if authority.matches(':').count() > 1 {
        return None;
    } else if let Some((host, port)) = authority.split_once(':') {
        (host, Some(port))
    } else {
        (authority, None)
    };
    if host.is_empty() {
        return None;
    }
    match port {
        None => Some((host, None)),
        Some(text) => text
            .parse::<u16>()
            .ok()
            .filter(|port| *port > 0)
            .map(|port| (host, Some(port))),
    }
}

/// Accept only a loopback `http://host[:port]` endpoint; Agents View is never
/// read across the network and this build does not speak TLS.
pub fn normalize_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let Some(authority) = trimmed.strip_prefix("http://") else {
        return Err(format!(
            "use an http:// loopback address, such as {DEFAULT_AGENTSVIEW_URL}"
        ));
    };
    if authority.is_empty() {
        return Err(format!(
            "the endpoint needs a host, such as {DEFAULT_AGENTSVIEW_URL}"
        ));
    }
    if authority.contains('/') {
        return Err("the endpoint is host and port only, without a path".into());
    }
    if authority.contains('@') {
        return Err("the endpoint is a host and port, without credentials".into());
    }
    let Some((host, _port)) = host_and_port(authority) else {
        return Err(format!(
            "the endpoint is a host and port, such as {DEFAULT_AGENTSVIEW_URL}"
        ));
    };
    if !["127.0.0.1", "localhost", "[::1]"].contains(&host) {
        return Err("Agents View is only read on loopback (127.0.0.1, localhost or [::1]).".into());
    }
    Ok(format!("http://{authority}"))
}

#[cfg(test)]
mod tests {
    use super::{
        SaveConfigRequest, SettingPatch, SettingsFaults, SettingsPatch, apply_settings_at,
        apply_settings_at_with, normalize_url, save_agentsview_token_at, save_agentsview_url_at,
    };

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("atb-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The settings save is a write like any other: a backup, a journal entry
    /// and a working undo, with the user's comments kept.
    #[test]
    fn a_saved_endpoint_is_backed_up_and_undoable() {
        let dir = scratch("save");
        let file = dir.join("config.toml");
        let before = "# hand edit\nagentsview_url = \"http://127.0.0.1:8080\"\n";
        std::fs::write(&file, before).unwrap();
        let data = dir.join("data");

        // The write now runs the $HOME ownership check: this test's scratch
        // directory stands in for the home.
        crate::paths::with_home(&dir, || {
            save_agentsview_url_at(Some("http://localhost:9000/"), &file, &data).unwrap();
            let after = std::fs::read_to_string(&file).unwrap();
            assert_eq!(
                after,
                "# hand edit\nagentsview_url = \"http://localhost:9000\"\n"
            );
            assert_eq!(crate::write::journal_in(&data).len(), 1);

            assert_eq!(crate::write::undo_in(None, &data).unwrap(), 1);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        });

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The first endpoint save creates the settings file. Undo restores
    /// absence, not an empty file, because absence and an empty config are
    /// discovered differently.
    #[test]
    fn undo_creation_removes_a_settings_file_it_created() {
        let dir = scratch("undo-create");
        let file = dir.join("config.toml");
        let data = dir.join("data");
        assert!(!file.exists());

        crate::paths::with_home(&dir, || {
            save_agentsview_url_at(Some("http://localhost:9000"), &file, &data).unwrap();
            assert!(file.is_file());
            assert_eq!(crate::write::undo_in(None, &data).unwrap(), 1);
            assert!(!file.exists(), "undo restores absence");
            assert!(crate::write::journal_in(&data).is_empty());
        });

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An existing zero-byte settings file is not a creation: undo restores
    /// its empty bytes and keeps the file.
    #[test]
    fn undo_creation_restores_an_existing_empty_settings_file() {
        let dir = scratch("undo-empty");
        let file = dir.join("config.toml");
        std::fs::write(&file, "").unwrap();
        let data = dir.join("data");

        crate::paths::with_home(&dir, || {
            save_agentsview_url_at(Some("http://localhost:9000"), &file, &data).unwrap();
            assert_eq!(crate::write::undo_in(None, &data).unwrap(), 1);
            assert!(file.exists(), "an existing empty file stays a file");
            assert_eq!(std::fs::read(&file).unwrap(), b"");
        });

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Clearing a key that is not there writes nothing, so no backup and no
    /// journal entry are made for an unchanged file.
    #[test]
    fn clearing_an_absent_key_writes_nothing() {
        let dir = scratch("noop");
        let file = dir.join("config.toml");
        std::fs::write(&file, "other = 1\n").unwrap();
        let data = dir.join("data");

        save_agentsview_url_at(None, &file, &data).unwrap();

        assert_eq!(std::fs::read_to_string(&file).unwrap(), "other = 1\n");
        assert!(!data.join("backups").exists());
        assert!(crate::write::journal_in(&data).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The token is a credential: its file is private, it never enters the
    /// journaled settings write, and clearing it removes the file.
    #[test]
    fn a_saved_token_is_private_and_outside_the_journal() {
        let dir = scratch("token");
        let file = dir.join("agentsview.token");
        let data = dir.join("data");

        save_agentsview_token_at("  secret-token  ", &file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "secret-token");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "a token file is private");
        }
        assert!(!data.join("backups").exists(), "a token is never backed up");
        assert!(
            crate::write::journal_in(&data).is_empty(),
            "a token never enters the journal"
        );

        save_agentsview_token_at("", &file).unwrap();
        assert!(!file.exists());
        // Clearing an absent token is not an error.
        save_agentsview_token_at("", &file).unwrap();

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The token becomes a header value, so a line break is refused before
    /// anything is written.
    #[test]
    fn a_token_with_a_line_break_is_refused() {
        let dir = scratch("token-break");
        let file = dir.join("agentsview.token");
        assert!(save_agentsview_token_at("a\r\nX-Injected: 1", &file).is_err());
        assert!(!file.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn accepts_loopback_endpoints() {
        assert_eq!(
            normalize_url("http://127.0.0.1:8081").unwrap(),
            "http://127.0.0.1:8081"
        );
        assert_eq!(
            normalize_url(" http://localhost:8080/ ").unwrap(),
            "http://localhost:8080"
        );
        assert_eq!(
            normalize_url("http://[::1]:8080").unwrap(),
            "http://[::1]:8080"
        );
    }

    #[test]
    fn refuses_anything_off_the_machine_or_with_a_path() {
        assert!(normalize_url("https://127.0.0.1:8080").is_err());
        assert!(normalize_url("http://example.com:8080").is_err());
        assert!(normalize_url("http://127.0.0.1.evil.com").is_err());
        assert!(normalize_url("http://127.0.0.1:8080/api").is_err());
        assert!(normalize_url("").is_err());
    }

    /// The authority is a host and port: credentials before an `@` would make
    /// the loopback prefix a lie, and a port that is not a number is refused
    /// here rather than saved and rejected later.
    #[test]
    fn refuses_credentials_and_a_bad_port() {
        assert!(normalize_url("http://localhost:8080@evil.example").is_err());
        assert!(normalize_url("http://localhost:notaport").is_err());
        assert!(normalize_url("http://localhost:").is_err());
        assert!(normalize_url("http://[::1]junk").is_err());
        // A bare IPv6 address cannot say where the address ends and a port starts.
        assert!(normalize_url("http://::1").is_err());
        assert!(normalize_url("http://[::1]:8080").is_ok());
        assert!(normalize_url("http://[::1]").is_ok());
        assert!(normalize_url("http://localhost").is_ok());
        assert!(normalize_url("http://127.0.0.1:1").is_ok());
    }

    #[test]
    fn settings_request_missing_null_and_blank_url_clear() {
        for raw in [
            r#"{}"#,
            r#"{"agentsview_url":null}"#,
            r#"{"agentsview_url":"   "}"#,
        ] {
            let request: SaveConfigRequest = serde_json::from_str(raw).unwrap();
            let patch = request.patch();
            assert_eq!(patch.agentsview_url, SettingPatch::Clear, "{raw}");
        }
    }

    #[test]
    fn settings_request_absent_and_null_token_keep_it() {
        for raw in [
            r#"{"agentsview_url":"http://127.0.0.1:8080"}"#,
            r#"{"agentsview_url":"http://127.0.0.1:8080","agentsview_token":null}"#,
        ] {
            let request: SaveConfigRequest = serde_json::from_str(raw).unwrap();
            assert_eq!(
                request.patch().agentsview_token,
                SettingPatch::Keep,
                "{raw}"
            );
        }
    }

    #[test]
    fn settings_request_empty_token_clears_and_a_value_sets() {
        let cleared: SaveConfigRequest =
            serde_json::from_str(r#"{"agentsview_token":""}"#).unwrap();
        assert_eq!(cleared.patch().agentsview_token, SettingPatch::Clear);

        let blank: SaveConfigRequest =
            serde_json::from_str(r#"{"agentsview_token":"  "}"#).unwrap();
        assert_eq!(blank.patch().agentsview_token, SettingPatch::Clear);

        let set: SaveConfigRequest = serde_json::from_str(
            r#"{"agentsview_url":"http://localhost:9000","agentsview_token":"secret-token"}"#,
        )
        .unwrap();
        let patch = set.patch();
        assert_eq!(
            patch.agentsview_url,
            SettingPatch::Set("http://localhost:9000".into())
        );
        assert_eq!(
            patch.agentsview_token,
            SettingPatch::Set("secret-token".into())
        );
    }

    fn paired(
        name: &str,
        before_url: Option<&str>,
        token: Option<&str>,
    ) -> (
        std::path::PathBuf,
        std::path::PathBuf,
        std::path::PathBuf,
        std::path::PathBuf,
        String,
    ) {
        let dir = scratch(name);
        let file = dir.join("config.toml");
        let token_file = dir.join("agentsview.token");
        let data = dir.join("data");
        let config = match before_url {
            Some(url) => format!("# hand edit\nagentsview_url = \"{url}\"\n"),
            None => "# hand edit\nother = 1\n".to_string(),
        };
        std::fs::write(&file, &config).unwrap();
        if let Some(token) = token {
            std::fs::write(&token_file, token).unwrap();
        }
        (dir, file, token_file, data, config)
    }

    fn patch(url: SettingPatch<String>, token: SettingPatch<String>) -> SettingsPatch {
        SettingsPatch {
            agentsview_url: url,
            agentsview_token: token,
        }
    }

    #[test]
    fn settings_patch_invalid_url_changes_nothing() {
        let (dir, file, token_file, data, config) = paired(
            "patch-bad-url",
            Some("http://127.0.0.1:8080"),
            Some("old-token"),
        );
        let bad = patch(
            SettingPatch::Set("https://example.com:8080".into()),
            SettingPatch::Set("new-secret-token".into()),
        );
        crate::paths::with_home(&dir, || {
            let error = apply_settings_at(&bad, &file, &token_file, &data)
                .expect_err("an off-machine endpoint is refused");
            assert!(error.to_string().contains("loopback"), "{error}");
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), config);
        assert_eq!(std::fs::read_to_string(&token_file).unwrap(), "old-token");
        assert!(crate::write::journal_in(&data).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_invalid_token_changes_nothing() {
        let (dir, file, token_file, data, config) = paired(
            "patch-bad-token",
            Some("http://127.0.0.1:8080"),
            Some("old-token"),
        );
        let bad = patch(
            SettingPatch::Set("http://127.0.0.1:9000".into()),
            SettingPatch::Set("a\r\nX-Injected: 1".into()),
        );
        crate::paths::with_home(&dir, || {
            let error = apply_settings_at(&bad, &file, &token_file, &data)
                .expect_err("a line break in a token is refused");
            assert!(error.to_string().contains("line break"), "{error}");
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), config);
        assert_eq!(std::fs::read_to_string(&token_file).unwrap(), "old-token");
        assert!(crate::write::journal_in(&data).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_malformed_toml_changes_nothing() {
        let dir = scratch("patch-bad-toml");
        let file = dir.join("config.toml");
        let token_file = dir.join("agentsview.token");
        let data = dir.join("data");
        std::fs::write(&file, "[[[not toml\n").unwrap();
        std::fs::write(&token_file, "old-token").unwrap();
        let change = patch(
            SettingPatch::Set("http://127.0.0.1:9000".into()),
            SettingPatch::Set("new-secret-token".into()),
        );
        crate::paths::with_home(&dir, || {
            let error = apply_settings_at(&change, &file, &token_file, &data)
                .expect_err("malformed TOML is refused before the token is touched");
            assert!(error.to_string().contains("does not parse"), "{error}");
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "[[[not toml\n");
        assert_eq!(std::fs::read_to_string(&token_file).unwrap(), "old-token");
        assert!(crate::write::journal_in(&data).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_token_write_failure_changes_nothing() {
        let (dir, file, token_file, data, config) = paired(
            "patch-token-fail",
            Some("http://127.0.0.1:8080"),
            Some("old-token"),
        );
        let change = patch(
            SettingPatch::Set("http://127.0.0.1:9000".into()),
            SettingPatch::Set("new-secret-token".into()),
        );
        crate::paths::with_home(&dir, || {
            let error = apply_settings_at_with(
                &change,
                &file,
                &token_file,
                &data,
                SettingsFaults {
                    fail_token_write: true,
                    ..SettingsFaults::default()
                },
            )
            .expect_err("the injected token write fails");
            assert!(error.to_string().contains("simulated failure"), "{error}");
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), config);
        assert_eq!(std::fs::read_to_string(&token_file).unwrap(), "old-token");
        assert!(crate::write::journal_in(&data).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_url_write_failure_restores_previous_token() {
        let (dir, file, token_file, data, config) = paired(
            "patch-url-fail",
            Some("http://127.0.0.1:8080"),
            Some("old-token"),
        );
        let change = patch(
            SettingPatch::Set("http://127.0.0.1:9000".into()),
            SettingPatch::Set("new-secret-token".into()),
        );
        crate::paths::with_home(&dir, || {
            let error = apply_settings_at_with(
                &change,
                &file,
                &token_file,
                &data,
                SettingsFaults {
                    fail_url_write: true,
                    ..SettingsFaults::default()
                },
            )
            .expect_err("the URL write fails after the token write");
            let text = error.to_string();
            assert!(text.contains("the previous token was restored"), "{text}");
            assert!(!text.contains("old-token"), "{text}");
            assert!(!text.contains("new-secret-token"), "{text}");
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), config);
        assert_eq!(std::fs::read_to_string(&token_file).unwrap(), "old-token");
        assert!(crate::write::journal_in(&data).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_url_write_failure_restores_absent_token() {
        let (dir, file, token_file, data, config) =
            paired("patch-url-fail-absent", Some("http://127.0.0.1:8080"), None);
        let change = patch(
            SettingPatch::Set("http://127.0.0.1:9000".into()),
            SettingPatch::Set("new-secret-token".into()),
        );
        crate::paths::with_home(&dir, || {
            let error = apply_settings_at_with(
                &change,
                &file,
                &token_file,
                &data,
                SettingsFaults {
                    fail_url_write: true,
                    ..SettingsFaults::default()
                },
            )
            .expect_err("the URL write fails after the token write");
            assert!(
                error
                    .to_string()
                    .contains("the previous token was restored")
            );
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), config);
        assert!(!token_file.exists(), "the newly created token is removed");
        assert!(crate::write::journal_in(&data).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_failed_recovery_surfaces_separately_without_values() {
        let (dir, file, token_file, data, config) = paired(
            "patch-restore-fail",
            Some("http://127.0.0.1:8080"),
            Some("old-token"),
        );
        let change = patch(
            SettingPatch::Set("http://127.0.0.1:9000".into()),
            SettingPatch::Set("new-secret-token".into()),
        );
        crate::paths::with_home(&dir, || {
            let error = apply_settings_at_with(
                &change,
                &file,
                &token_file,
                &data,
                SettingsFaults {
                    fail_url_write: true,
                    fail_token_restore: true,
                    ..SettingsFaults::default()
                },
            )
            .expect_err("both the URL write and the recovery fail");
            let text = error.to_string();
            assert!(
                text.contains("restoring the previous token failed"),
                "{text}"
            );
            assert!(!text.contains("old-token"), "{text}");
            assert!(!text.contains("new-secret-token"), "{text}");
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), config);
        assert_eq!(
            std::fs::read_to_string(&token_file).unwrap(),
            "new-secret-token"
        );
        assert!(crate::write::journal_in(&data).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_successful_paired_change_writes_both_and_journals_url_only() {
        let dir = scratch("patch-paired");
        let file = dir.join(".config/agent-toolbox/config.toml");
        let token_file = dir.join(".config/agent-toolbox/agentsview.token");
        let data = dir.join("data");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let config = "# hand edit\nagentsview_url = \"http://127.0.0.1:8080\"\n";
        std::fs::write(&file, config).unwrap();
        std::fs::write(&token_file, "old-token").unwrap();
        let change = patch(
            SettingPatch::Set("http://127.0.0.1:9000".into()),
            SettingPatch::Set("new-secret-token".into()),
        );
        crate::paths::with_home(&dir, || {
            apply_settings_at(&change, &file, &token_file, &data).unwrap();
            assert_eq!(
                std::fs::read_to_string(&file).unwrap(),
                "# hand edit\nagentsview_url = \"http://127.0.0.1:9000\"\n"
            );
            assert_eq!(
                std::fs::read_to_string(&token_file).unwrap(),
                "new-secret-token"
            );
            let view_json = serde_json::to_string(&super::view()).unwrap();
            assert!(view_json.contains("\"agentsview_token_set\":true"));
            assert!(
                !view_json.contains("new-secret-token"),
                "the serialised view never returns the token: {view_json}"
            );
            let journal = crate::write::journal_in(&data);
            assert_eq!(journal.len(), 1, "only the URL write is journaled");
            let journal_text = std::fs::read_to_string(data.join("journal.jsonl")).unwrap();
            assert!(!journal_text.contains("new-secret-token"));
            assert!(!journal_text.contains("old-token"));
            assert_eq!(crate::write::undo_in(None, &data).unwrap(), 1);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), config);
            assert_eq!(
                std::fs::read_to_string(&token_file).unwrap(),
                "new-secret-token",
                "undo restores the URL and leaves the token alone"
            );
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_token_only_change_adds_no_journal_or_url_change() {
        let (dir, file, token_file, data, config) = paired(
            "patch-token-only",
            Some("http://127.0.0.1:8080"),
            Some("old-token"),
        );
        let change = patch(
            SettingPatch::Keep,
            SettingPatch::Set("new-secret-token".into()),
        );
        crate::paths::with_home(&dir, || {
            apply_settings_at(&change, &file, &token_file, &data).unwrap();
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), config);
        assert_eq!(
            std::fs::read_to_string(&token_file).unwrap(),
            "new-secret-token"
        );
        assert!(crate::write::journal_in(&data).is_empty());
        assert!(!data.join("backups").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_unchanged_url_is_noop_but_token_still_saves() {
        let (dir, file, token_file, data, config) = paired(
            "patch-same-url",
            Some("http://127.0.0.1:8080"),
            Some("old-token"),
        );
        let change = patch(
            SettingPatch::Set("http://127.0.0.1:8080".into()),
            SettingPatch::Set("new-secret-token".into()),
        );
        crate::paths::with_home(&dir, || {
            apply_settings_at(&change, &file, &token_file, &data).unwrap();
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), config);
        assert_eq!(
            std::fs::read_to_string(&token_file).unwrap(),
            "new-secret-token"
        );
        assert!(crate::write::journal_in(&data).is_empty());
        assert!(!data.join("backups").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_clear_removes_endpoint_and_token() {
        let dir = scratch("patch-clear");
        let file = dir.join("config.toml");
        let token_file = dir.join("agentsview.token");
        let data = dir.join("data");
        std::fs::write(
            &file,
            "other = 1\nagentsview_url = \"http://127.0.0.1:8080\"\n",
        )
        .unwrap();
        std::fs::write(&token_file, "old-token").unwrap();
        let change = patch(SettingPatch::Clear, SettingPatch::Clear);
        crate::paths::with_home(&dir, || {
            apply_settings_at(&change, &file, &token_file, &data).unwrap();
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "other = 1\n");
        assert!(!token_file.exists());
        assert_eq!(crate::write::journal_in(&data).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_patch_concurrent_saves_keep_url_and_token_paired() {
        let (dir, file, token_file, data, _config) = paired(
            "patch-concurrent",
            Some("http://127.0.0.1:8000"),
            Some("seed-token"),
        );
        let urls = ["http://127.0.0.1:9001", "http://127.0.0.1:9002"];
        for _ in 0..8 {
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
            let handles: Vec<_> = (0..2)
                .map(|index| {
                    let dir = dir.clone();
                    let file = file.clone();
                    let token_file = token_file.clone();
                    let data = data.clone();
                    let barrier = barrier.clone();
                    std::thread::spawn(move || {
                        let change = patch(
                            SettingPatch::Set(urls[index].to_string()),
                            SettingPatch::Set(format!("token-{index}")),
                        );
                        crate::paths::with_home(&dir, || {
                            barrier.wait();
                            apply_settings_at(&change, &file, &token_file, &data)
                                .expect("a concurrent save succeeds");
                        });
                    })
                })
                .collect();
            for handle in handles {
                handle.join().unwrap();
            }
            let saved_url = std::fs::read_to_string(&file).unwrap();
            let token = std::fs::read_to_string(&token_file).unwrap();
            let expected = if saved_url.contains("9001") {
                "token-0"
            } else {
                "token-1"
            };
            assert_eq!(token, expected, "the URL and token come from one save");
        }
        let journal_text = std::fs::read_to_string(data.join("journal.jsonl")).unwrap();
        assert!(!journal_text.contains("token-0"));
        assert!(!journal_text.contains("token-1"));
        assert!(!journal_text.contains("seed-token"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
