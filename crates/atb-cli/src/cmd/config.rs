//! The user's own settings, in the same file the panel writes.
//!
//! The GUI edits the Agents View endpoint in place; a terminal user must be able
//! to do the same, or the panel would own a capability the CLI lacks.

use crate::out::*;
use atb_core::config;

pub(crate) fn run(url: Option<String>, clear: bool, json: bool, p: &Paint) -> i32 {
    if url.is_some() && clear {
        eprintln!("atb: --agentsview-url and --clear are mutually exclusive");
        return 3;
    }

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
    println!("{}  {}", p.dim("default"), view.default_url);
    0
}
