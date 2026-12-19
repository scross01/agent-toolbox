//! The user's own settings, in the same file the panel writes.
//!
//! The GUI edits the Agents View endpoint in place; a terminal user must be able
//! to do the same, or the panel would own a capability the CLI lacks. The token
//! is kept out of `config.toml` and out of the output: it is written to a
//! private file and only reported as set or not.

use crate::out::*;
use atb_core::config::{self, SettingPatch, SettingsPatch};
use std::io::Read;

pub(crate) fn run(
    url: Option<String>,
    clear: bool,
    token: Option<String>,
    clear_token: bool,
    json: bool,
    p: &Paint,
) -> i32 {
    if url.is_some() && clear {
        eprintln!("atb: --agentsview-url and --clear are mutually exclusive");
        return 3;
    }
    if token.is_some() && clear_token {
        eprintln!("atb: --agentsview-token and --clear-token are mutually exclusive");
        return 3;
    }

    // `-` keeps the token out of the shell history and the process list.
    let token = match token.as_deref() {
        Some("-") => {
            let mut text = String::new();
            if let Err(error) = std::io::stdin().read_to_string(&mut text) {
                eprintln!("atb: cannot read the token from stdin: {error}");
                return 3;
            }
            Some(text.trim().to_string())
        }
        other => other.map(str::to_string),
    };

    let patch = settings_patch(url.as_deref(), clear, token.as_deref(), clear_token);
    if let Err(error) = config::apply_patch(&patch) {
        eprintln!("atb: {error}");
        return 3;
    }

    let view = config::view();
    if json {
        emit_json(&view);
        return 0;
    }

    println!("{}  {}", p.dim("config file"), view.config_file);
    match &view.agentsview_url {
        Some(url) => println!("{}  {}", p.dim("agentsview_url"), url),
        None => println!(
            "{}  {}",
            p.dim("agentsview_url"),
            p.dim("not set — uses the daemon's record, then the default")
        ),
    }
    println!(
        "{}  {}",
        p.dim("agentsview_token"),
        if view.agentsview_token_set {
            format!("set (hidden) in {}", view.token_file)
        } else {
            "not set — uses the daemon's own token".to_string()
        }
    );
    println!("{}  {}", p.dim("default"), view.default_url);
    0
}

/// Map the CLI flags onto the shared core patch. Omission is `Keep`; an
/// explicit `--clear` or `--clear-token` is `Clear`.
fn settings_patch(
    url: Option<&str>,
    clear: bool,
    token: Option<&str>,
    clear_token: bool,
) -> SettingsPatch {
    let agentsview_url = if clear {
        SettingPatch::Clear
    } else {
        match url {
            Some(value) => SettingPatch::Set(value.to_string()),
            None => SettingPatch::Keep,
        }
    };
    let agentsview_token = if clear_token {
        SettingPatch::Clear
    } else {
        match token {
            Some(value) => SettingPatch::Set(value.to_string()),
            None => SettingPatch::Keep,
        }
    };
    SettingsPatch {
        agentsview_url,
        agentsview_token,
    }
}

#[cfg(test)]
mod tests {
    use super::settings_patch;
    use atb_core::config::SettingPatch;

    #[test]
    fn settings_adapter_cli_omission_maps_to_keep() {
        let patch = settings_patch(None, false, None, false);
        assert_eq!(patch.agentsview_url, SettingPatch::Keep);
        assert_eq!(patch.agentsview_token, SettingPatch::Keep);
    }

    #[test]
    fn settings_adapter_cli_clear_and_values_map_to_patch() {
        let cleared = settings_patch(None, true, None, true);
        assert_eq!(cleared.agentsview_url, SettingPatch::Clear);
        assert_eq!(cleared.agentsview_token, SettingPatch::Clear);

        let set = settings_patch(Some("http://127.0.0.1:8080"), false, Some("tok"), false);
        assert_eq!(
            set.agentsview_url,
            SettingPatch::Set("http://127.0.0.1:8080".into())
        );
        assert_eq!(set.agentsview_token, SettingPatch::Set("tok".into()));
    }
}
