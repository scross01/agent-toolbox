//! Desktop shell. Every command is a thin call into `atb-core`, so the window
//! and the CLI cannot disagree about what is installed or what a toggle means.

use atb_core::edit::{plan_id, PlanView};
use atb_core::{edit, scan, write};
use std::collections::HashMap;
use std::sync::Mutex;

/// Plans are held here between the diff and the apply. File contents never go
/// to the webview; only a redacted diff and this id do.
struct Pending(Mutex<HashMap<String, write::Plan>>);

#[tauri::command]
fn snapshot() -> atb_core::model::Snapshot {
    scan::scan()
}

/// Usage is a separate request so opening the window never waits on Agents View.
#[tauri::command]
fn usage() -> atb_core::model::UsageState {
    atb_core::usage::fetch()
}

#[tauri::command]
fn mcp_plan(
    state: tauri::State<'_, Pending>,
    agent: String,
    name: String,
    enabled: bool,
) -> Result<PlanView, String> {
    let plan = edit::plan_mcp_toggle(&agent, &name, enabled)?;
    let id = plan_id();
    let view = PlanView::new(id.clone(), &plan);
    state.0.lock().unwrap().insert(id, plan);
    Ok(view)
}

#[tauri::command]
fn mcp_apply(state: tauri::State<'_, Pending>, id: String) -> Result<serde_json::Value, String> {
    let plan = state
        .0
        .lock()
        .unwrap()
        .remove(&id)
        .ok_or_else(|| "no such pending plan".to_string())?;
    let applied = write::apply(&plan).map_err(|error| error.to_string())?;
    Ok(serde_json::json!({
        "applied": true,
        "id": applied.id,
        "target": applied.target,
        "backup": applied.backup,
    }))
}

#[tauri::command]
fn config() -> atb_core::config::ConfigView {
    atb_core::config::view()
}

#[tauri::command]
fn save_config(url: Option<String>) -> Result<atb_core::config::ConfigView, String> {
    atb_core::config::save_agentsview_url(url.as_deref())?;
    Ok(atb_core::config::view())
}

#[tauri::command]
fn reveal(path: String) -> Result<(), String> {
    // The shell opens the containing directory; the app never edits on reveal.
    let expanded = atb_core::paths::expand(&path);
    let target = if expanded.is_dir() {
        expanded
    } else {
        expanded
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or(expanded)
    };
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(&target).status();
    #[cfg(target_os = "linux")]
    let result = std::process::Command::new("xdg-open").arg(&target).status();
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let result: Result<std::process::ExitStatus, std::io::Error> = Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "unsupported platform",
    ));
    result.map(|_| ()).map_err(|error| error.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Pending(Mutex::new(HashMap::new())))
        .invoke_handler(tauri::generate_handler![
            snapshot,
            usage,
            mcp_plan,
            mcp_apply,
            config,
            save_config,
            reveal
        ])
        .run(tauri::generate_context!())
        .expect("error while running Agent Toolbox");
}
