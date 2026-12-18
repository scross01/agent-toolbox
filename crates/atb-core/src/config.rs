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
        if let Ok(text) = fs::read_to_string(path()) {
            if let Ok(doc) = text.parse::<toml_edit::DocumentMut>() {
                config.agentsview_url = doc
                    .get("agentsview_url")
                    .and_then(|item| item.as_str())
                    .map(str::to_string);
            }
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

/// Save both settings. The URL is validated before anything is written, so a
/// refused endpoint cannot half-apply a token.
pub fn save(request: &SaveConfigRequest) -> Result<(), crate::error::CoreError> {
    if let Some(raw) = request.agentsview_url.as_deref() {
        // An empty value clears the override, exactly as the save below does;
        // only a real address is validated.
        if !raw.trim().is_empty() {
            normalize_url(raw).map_err(crate::error::CoreError::Refused)?;
        }
    }
    if let Some(token) = request.agentsview_token.as_deref() {
        save_agentsview_token(token).map_err(crate::error::CoreError::Refused)?;
    }
    save_agentsview_url(request.agentsview_url.as_deref())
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
    let normalized = match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => Some(normalize_url(raw).map_err(crate::error::CoreError::Refused)?),
        None => None,
    };

    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            crate::error::CoreError::Refused(format!(
                "cannot create {}: {error}",
                paths::display(parent)
            ))
        })?;
    }

    // Only `NotFound` means an empty file. A file this build cannot decode is
    // left alone; treating that error as empty would replace its bytes.
    let (existing, created) = match fs::read_to_string(file) {
        Ok(text) => (text, false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (String::new(), true),
        Err(error) => {
            return Err(crate::error::CoreError::Refused(format!(
                "cannot read {}: {error}",
                paths::display(file)
            )))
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
    match normalized {
        Some(url) => {
            doc["agentsview_url"] = toml_edit::value(url);
        }
        None => {
            doc.remove("agentsview_url");
        }
    }

    let target = paths::resolve_target(file);
    let plan = if created {
        Plan::create(target, doc.to_string(), "agentsview_url")
    } else {
        Plan::new(target, existing, doc.to_string(), "agentsview_url")
    };
    // Clearing a key that is not there, or saving the same endpoint: nothing to
    // back up, and `apply_in` would refuse the no-op.
    if plan.is_noop() {
        return Ok(());
    }
    write::apply_owned_in(&plan, data_dir)
        .map(|_applied| ())
        .map_err(|error| {
            crate::error::CoreError::Refused(format!(
                "cannot write {}: {error}",
                paths::display(&plan.target)
            ))
        })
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
    let token = raw.trim();
    if token.is_empty() {
        return match fs::remove_file(file) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("cannot remove {}: {error}", paths::display(file))),
        };
    }
    // The token becomes a header value: a line break would end the header.
    if token.contains('\r') || token.contains('\n') {
        return Err("the token contains a line break".into());
    }
    write::replace_private(file, token)
        .map_err(|error| format!("cannot write {}: {error}", paths::display(file)))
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
    use super::{normalize_url, save_agentsview_token_at, save_agentsview_url_at};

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
}
