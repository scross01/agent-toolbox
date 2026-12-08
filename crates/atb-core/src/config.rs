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
use serde::Serialize;
use std::fs;
use std::path::PathBuf;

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

/// Set or clear the endpoint. `None` (or an empty string) removes the key so the
/// probe falls back to the daemon's own record.
pub fn save_agentsview_url(raw: Option<&str>) -> Result<(), String> {
    let normalized = match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => Some(normalize_url(raw)?),
        None => None,
    };

    let file = path();
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", paths::display(parent)))?;
    }

    let existing = fs::read_to_string(&file).unwrap_or_default();
    let mut doc = existing
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| format!("{} does not parse: {error}", paths::display(&file)))?;
    match normalized {
        Some(url) => {
            doc["agentsview_url"] = toml_edit::value(url);
        }
        None => {
            doc.remove("agentsview_url");
        }
    }
    fs::write(&file, doc.to_string())
        .map_err(|error| format!("cannot write {}: {error}", paths::display(&file)))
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
    use super::normalize_url;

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
