//! The user's own settings, at `~/.config/agent-toolbox/config.toml`.
//!
//! TOML because the file is meant to be hand-edited, and `toml_edit` keeps a
//! user's comments and ordering when the panel writes a value back. Only the
//! Agents View endpoint lives here today.
//!
//! The endpoint is loopback-only, matching decision D2: usage is read over HTTP
//! from a daemon on this machine, never from its database and never across the
//! network.

use crate::paths;
use crate::write::{self, Plan};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_AGENTSVIEW_URL: &str = "http://127.0.0.1:8080";

/// What the panel receives. The file path is shown so a terminal user can find
/// the same setting without the GUI.
#[derive(Debug, Clone, Serialize)]
pub struct ConfigView {
    /// Absent when the user has not chosen an endpoint, so the probe falls back
    /// to the daemon's runtime record and then to the default.
    pub agentsview_url: Option<String>,
    pub default_url: &'static str,
    pub config_file: String,
}

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub agentsview_url: Option<String>,
}

pub fn dir() -> PathBuf {
    paths::home().join(".config/agent-toolbox")
}

pub fn path() -> PathBuf {
    dir().join("config.toml")
}

impl Config {
    pub fn load() -> Self {
        let Ok(text) = fs::read_to_string(path()) else {
            return Self::default();
        };
        let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
            return Self::default();
        };
        Self {
            agentsview_url: doc
                .get("agentsview_url")
                .and_then(|item| item.as_str())
                .map(str::to_string),
        }
    }
}

pub fn view() -> ConfigView {
    ConfigView {
        agentsview_url: Config::load().agentsview_url,
        default_url: DEFAULT_AGENTSVIEW_URL,
        config_file: paths::display(&path()),
    }
}

/// What a save request carries, in the shell's own words. Both shells decode
/// this one shape, so the field name cannot drift between them.
#[derive(Debug, serde::Deserialize)]
pub struct SaveConfigRequest {
    #[serde(default)]
    pub agentsview_url: Option<String>,
}

/// Set or clear the endpoint. `None` (or an empty string) removes the key so the
/// probe falls back to the daemon's own record.
pub fn save_agentsview_url(raw: Option<&str>) -> Result<(), String> {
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
) -> Result<(), String> {
    let normalized = match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => Some(normalize_url(raw)?),
        None => None,
    };

    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", paths::display(parent)))?;
    }

    // Only `NotFound` means an empty file. A file this build cannot decode is
    // left alone; treating that error as empty would replace its bytes.
    let existing = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("cannot read {}: {error}", paths::display(file))),
    };
    let mut doc = existing
        .parse::<toml_edit::DocumentMut>()
        .map_err(|_error| format!("{} does not parse as TOML", paths::display(file)))?;
    match normalized {
        Some(url) => {
            doc["agentsview_url"] = toml_edit::value(url);
        }
        None => {
            doc.remove("agentsview_url");
        }
    }

    let plan = Plan::new(
        paths::resolve_target(file),
        existing,
        doc.to_string(),
        "agentsview_url",
    );
    // Clearing a key that is not there, or saving the same endpoint: nothing to
    // back up, and `apply_in` would refuse the no-op.
    if plan.is_noop() {
        return Ok(());
    }
    write::apply_in(&plan, data_dir)
        .map(|_applied| ())
        .map_err(|error| format!("cannot write {}: {error}", paths::display(&plan.target)))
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
    let loopback = ["127.0.0.1", "localhost", "[::1]"].iter().any(|host| {
        authority == *host
            || authority
                .strip_prefix(host)
                .map(|rest| rest.starts_with(':'))
                .unwrap_or(false)
    });
    if !loopback {
        return Err("Agents View is only read on loopback (127.0.0.1, localhost or [::1]).".into());
    }
    Ok(format!("http://{authority}"))
}

#[cfg(test)]
mod tests {
    use super::{normalize_url, save_agentsview_url_at};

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

        save_agentsview_url_at(Some("http://localhost:9000/"), &file, &data).unwrap();
        let after = std::fs::read_to_string(&file).unwrap();
        assert_eq!(
            after,
            "# hand edit\nagentsview_url = \"http://localhost:9000\"\n"
        );
        assert_eq!(crate::write::journal_in(&data).len(), 1);

        assert_eq!(crate::write::undo_in(None, &data).unwrap(), 1);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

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
}
