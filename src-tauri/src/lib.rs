//! Desktop shell. Every command is a thin call into `atb-core`, so the window
//! and the CLI cannot disagree about what is installed or what a toggle means.
//!
//! Each command runs its filesystem or network work on the blocking pool: a
//! scan reads the whole home directory and a usage probe waits on a daemon, and
//! neither belongs on the thread that keeps the window responsive.

use atb_core::edit::{PendingPlans, ShellError};
use atb_core::scan;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

/// Run one core call off the command thread. A panicking task becomes an io
/// error rather than a rejected command with no explanation.
async fn blocking<T, F>(job: F) -> Result<T, ShellError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, ShellError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|error| ShellError::from_io(std::io::Error::other(error)))?
}

#[tauri::command]
async fn snapshot() -> Result<atb_core::model::Snapshot, ShellError> {
    blocking(|| Ok(scan::scan())).await
}

/// Usage is a separate request so opening the window never waits on Agents View.
#[tauri::command]
async fn usage() -> Result<atb_core::model::UsageState, ShellError> {
    blocking(|| Ok(atb_core::usage::fetch())).await
}

#[tauri::command]
async fn mcp_plan(
    state: tauri::State<'_, Arc<PendingPlans>>,
    agent: String,
    name: String,
    file: Option<String>,
    enabled: bool,
) -> Result<atb_core::edit::PlanView, ShellError> {
    let plans = state.inner().clone();
    blocking(move || plans.plan(&agent, &name, file.as_deref(), enabled)).await
}

#[tauri::command]
async fn mcp_delete_plan(
    state: tauri::State<'_, Arc<PendingPlans>>,
    agent: String,
    name: String,
    file: Option<String>,
) -> Result<atb_core::edit::PlanView, ShellError> {
    let plans = state.inner().clone();
    blocking(move || plans.plan_delete(&agent, &name, file.as_deref())).await
}

/// A skill file and every symlink that points at it, as one previewed plan.
#[tauri::command]
async fn skill_delete_plan(
    state: tauri::State<'_, Arc<PendingPlans>>,
    path: String,
) -> Result<atb_core::edit::PlanView, ShellError> {
    let plans = state.inner().clone();
    blocking(move || plans.plan_skill_delete(&path)).await
}

/// One symlink to a skill; the file it points at stays.
#[tauri::command]
async fn skill_unlink_plan(
    state: tauri::State<'_, Arc<PendingPlans>>,
    path: String,
) -> Result<atb_core::edit::PlanView, ShellError> {
    let plans = state.inner().clone();
    blocking(move || plans.plan_skill_unlink(&path)).await
}

/// One skill's `SKILL.md` for the viewer: its frontmatter, its markdown and the
/// install record, if anything wrote one.
#[tauri::command]
async fn skill_manifest(path: String) -> Result<atb_core::skills::SkillManifest, ShellError> {
    blocking(move || atb_core::skills::read_manifest(&path).map_err(ShellError::from_message)).await
}

/// One skill against the upstream GitHub tree its install record names. Read
/// only: it fetches the tree and compares it, and never writes a file.
#[tauri::command]
async fn skill_verify(path: String) -> Result<atb_core::skills::InstallVerification, ShellError> {
    blocking(move || atb_core::skills::verify(&path).map_err(ShellError::from_message)).await
}

#[tauri::command]
async fn mcp_apply(
    state: tauri::State<'_, Arc<PendingPlans>>,
    id: String,
) -> Result<serde_json::Value, ShellError> {
    let plans = state.inner().clone();
    blocking(move || plans.apply(&id)).await.map(|applied| {
        serde_json::json!({
            "applied": true,
            "id": applied.id,
            "target": applied.target,
            "backup": applied.backup,
        })
    })
}

/// Show a path in the desktop's file manager. The path comes from a scan row,
/// so it is trusted, but a relative or missing one is refused rather than
/// handed to a shell.
#[tauri::command]
async fn reveal(path: String) -> Result<(), ShellError> {
    open_target(&path, true)
}

/// Open a path in its default app, for the *Edit in file* action.
#[tauri::command]
async fn edit(path: String) -> Result<(), ShellError> {
    open_target(&path, false)
}

/// One opener for both actions. No shell expansion: the path is passed as one
/// argument, and only the platform's own file manager or opener is run.
fn open_target(path: &str, reveal: bool) -> Result<(), ShellError> {
    let target = Path::new(path);
    if !target.is_absolute() {
        return Err(ShellError::from_message(format!(
            "{path} is not an absolute path"
        )));
    }
    if !target.exists() {
        return Err(ShellError::from_message(format!("{path} does not exist")));
    }

    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = Command::new("open");
        if reveal {
            command.arg("-R");
        }
        command.arg(target);
        command
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("explorer");
        if reveal {
            command.arg(format!("/select,{path}"));
        } else {
            command.arg(target);
        }
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = Command::new("xdg-open");
        // Linux has no reveal-in-place call; the folder is the nearest answer.
        command.arg(if reveal {
            target.parent().unwrap_or(target)
        } else {
            target
        });
        command
    };

    command.spawn().map(|_| ()).map_err(ShellError::from_io)
}

#[tauri::command]
async fn config() -> Result<atb_core::config::ConfigView, ShellError> {
    blocking(|| Ok(atb_core::config::view())).await
}

#[tauri::command]
async fn save_config(url: Option<String>) -> Result<atb_core::config::ConfigView, ShellError> {
    blocking(move || {
        atb_core::config::save_agentsview_url(url.as_deref()).map_err(ShellError::from_message)?;
        Ok(atb_core::config::view())
    })
    .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Arc::new(PendingPlans::new()))
        .invoke_handler(tauri::generate_handler![
            snapshot,
            usage,
            mcp_plan,
            mcp_delete_plan,
            skill_delete_plan,
            skill_unlink_plan,
            skill_manifest,
            skill_verify,
            mcp_apply,
            config,
            save_config,
            reveal,
            edit
        ])
        .run(tauri::generate_context!())
        .expect("error while running Agent Toolbox");
}
