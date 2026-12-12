//! The user's own settings, in the same file the panel writes.
//!
//! The GUI edits the Agents View endpoint in place; a terminal user must be able
//! to do the same, or the panel would own a capability the CLI lacks. The token
//! is kept out of `config.toml` and out of the output: it is written to a
//! private file and only reported as set or not.

use crate::out::*;
use atb_core::config;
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

    let change = if clear {
        Some(None)
    } else {
        url.as_deref().map(Some)
    };
    if let Some(value) = change {
        if let Err(error) = config::save_agentsview_url(value) {
            eprintln!("atb: {error}");
            return 3;
        }
    }
    if clear_token || token.is_some() {
        let value = if clear_token {
            String::new()
        } else {
            token.unwrap_or_default()
        };
        if let Err(error) = config::save_agentsview_token(&value) {
            eprintln!("atb: {error}");
            return 3;
        }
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
