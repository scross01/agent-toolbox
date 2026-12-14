//! daemon: a part of the usage read.

use super::*;

pub(super) struct Daemon {
    pub(super) addr: String,
    pub(super) api_version: Option<String>,
    pub(super) require_auth: bool,
}

/// Start the Agents View daemon: the same program and arguments the CLI uses,
/// so the terminal and the two interfaces cannot diverge. Only an explicit user
/// action reaches this; a scan never starts a process.
pub fn start_daemon() -> Result<(), String> {
    match std::process::Command::new("agentsview")
        .args(["serve", "--background"])
        .status()
    {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("agentsview exited {}", status.code().unwrap_or(-1))),
        Err(error) => Err(format!("cannot run agentsview: {error}")),
    }
}

pub(super) fn discover(dir: &PathBuf) -> Option<Daemon> {
    let entries = std::fs::read_dir(dir).ok()?;
    // A killed daemon can leave its record behind: the newest file wins.
    let mut candidates: Vec<(std::time::SystemTime, Daemon)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("daemon.") || !name.ends_with(".json") {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(addr) = value.get("address").and_then(|v| v.as_str()) else {
            continue;
        };
        let meta = value.get("metadata");
        let api_version = meta.and_then(|m| m.get("api_version")).and_then(|v| {
            v.as_str()
                .map(str::to_string)
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        });
        let require_auth = meta
            .and_then(|m| m.get("require_auth"))
            .and_then(|v| v.as_str())
            .map(|s| s == "true")
            .unwrap_or(false);
        // Only loopback daemons are used; never reach across the network. The
        // same parser as the stored setting decides, so the two cannot disagree.
        if loopback_authority(&format!("http://{addr}")).is_err() {
            continue;
        }
        candidates.push((
            modified,
            Daemon {
                addr: addr.to_string(),
                api_version,
                require_auth,
            },
        ));
    }
    candidates.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    candidates.into_iter().next().map(|(_, daemon)| daemon)
}

/// Read the token at call time. Never logged, never stored. Parsed as TOML, so
/// a comment, a quoted value and a key that merely starts with `auth_token`
/// are all read the way the daemon wrote them.
pub(super) fn read_token(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("config.toml")).ok()?;
    let doc = text.parse::<toml_edit::DocumentMut>().ok()?;
    doc.get("auth_token")?.as_str().map(str::to_string)
}
