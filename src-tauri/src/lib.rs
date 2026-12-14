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
    // Usage is read with the scan so the findings the window shows are the same
    // ones `atb doctor` computes from the same sessions.
    blocking(|| Ok(scan::scan_with_usage(atb_core::usage::fetch()))).await
}

/// The usage resource on its own, for a caller that does not need a scan. The
/// window's snapshot already carries it.
#[tauri::command]
async fn usage() -> Result<atb_core::model::UsageState, ShellError> {
    blocking(|| Ok(atb_core::usage::fetch())).await
}

/// Each command below takes the same request struct the HTTP route decodes, so
/// a field is named once in the core and read the same way by both shells.
#[tauri::command]
async fn mcp_plan(
    state: tauri::State<'_, Arc<PendingPlans>>,
    request: atb_core::edit::ToggleMcpRequest,
) -> Result<atb_core::edit::PlanView, ShellError> {
    let plans = state.inner().clone();
    blocking(move || {
        plans.plan(
            &request.agent,
            &request.name,
            request.file.as_deref(),
            request.enabled,
        )
    })
    .await
}

#[tauri::command]
async fn mcp_delete_plan(
    state: tauri::State<'_, Arc<PendingPlans>>,
    request: atb_core::edit::DeleteMcpRequest,
) -> Result<atb_core::edit::PlanView, ShellError> {
    let plans = state.inner().clone();
    blocking(move || plans.plan_delete(&request.agent, &request.name, request.file.as_deref()))
        .await
}

/// A skill file and every symlink that points at it, as one previewed plan.
#[tauri::command]
async fn skill_delete_plan(
    state: tauri::State<'_, Arc<PendingPlans>>,
    request: atb_core::edit::SkillPathRequest,
) -> Result<atb_core::edit::PlanView, ShellError> {
    let plans = state.inner().clone();
    blocking(move || plans.plan_skill_delete(&request.path)).await
}

/// One symlink to a skill; the file it points at stays.
#[tauri::command]
async fn skill_unlink_plan(
    state: tauri::State<'_, Arc<PendingPlans>>,
    request: atb_core::edit::SkillPathRequest,
) -> Result<atb_core::edit::PlanView, ShellError> {
    let plans = state.inner().clone();
    blocking(move || plans.plan_skill_unlink(&request.path)).await
}

/// One skill's `SKILL.md` for the viewer: its frontmatter, its markdown and the
/// install record, if anything wrote one.
#[tauri::command]
async fn skill_manifest(
    request: atb_core::edit::SkillPathRequest,
) -> Result<atb_core::skills::SkillManifest, ShellError> {
    blocking(move || {
        atb_core::skills::read_manifest(&request.path).map_err(ShellError::from_message)
    })
    .await
}

/// One skill against the upstream GitHub tree its install record names. Read
/// only: it fetches the tree and compares it, and never writes a file.
#[tauri::command]
async fn skill_verify(
    request: atb_core::edit::SkillPathRequest,
) -> Result<atb_core::skills::InstallVerification, ShellError> {
    blocking(move || atb_core::skills::verify(&request.path).map_err(ShellError::from_message))
        .await
}

#[tauri::command]
async fn mcp_apply(
    state: tauri::State<'_, Arc<PendingPlans>>,
    request: atb_core::edit::ApplyRequest,
) -> Result<serde_json::Value, ShellError> {
    let plans = state.inner().clone();
    blocking(move || plans.apply(&request.id))
        .await
        .map(|applied| {
            serde_json::json!({
                "applied": true,
                "id": applied.id,
                "target": applied.target,
                "backup": applied.backup,
            })
        })
}

/// Every reversible write this machine has applied, newest last.
#[tauri::command]
async fn journal() -> Result<Vec<atb_core::write::JournalEntry>, ShellError> {
    blocking(|| Ok(atb_core::write::journal())).await
}

/// Undo one applied plan by id, or the newest when `id` is None.
#[tauri::command]
async fn undo_write(id: Option<String>) -> Result<usize, ShellError> {
    blocking(move || atb_core::write::undo(id.as_deref()).map_err(ShellError::from_io)).await
}

/// Show a path in the desktop's file manager. The path comes from a scan row,
/// so it is trusted, but a relative or missing one is refused rather than
/// handed to a shell.
/// Start the Agents View daemon. A deliberate click, never a scan side effect;
/// the core owns the command line so this cannot drift from the CLI.
#[tauri::command]
async fn start_agents_view() -> Result<(), ShellError> {
    blocking(|| atb_core::usage::start_daemon().map_err(ShellError::from_message)).await
}

#[tauri::command]
async fn reveal(path: String) -> Result<(), ShellError> {
    open_target(&path, true)
}

/// Open a path in its default app, for the *Edit in file* action.
#[tauri::command]
async fn edit(path: String) -> Result<(), ShellError> {
    open_target(&path, false)
}

/// One opener for both actions. The panel sends the label form (`~/…`) it
/// displays; the `~` is expanded here, where the filesystem is owned. The rule
/// is the same as for writes: an absolute path inside `$HOME` that exists.
/// Nothing still relative, outside home or missing reaches a shell.
fn open_target(path: &str, reveal: bool) -> Result<(), ShellError> {
    let expanded = atb_core::paths::expand(path);
    let target = Path::new(&expanded);
    if !target.is_absolute() {
        return Err(ShellError::from_message(format!(
            "{path} is not an absolute path"
        )));
    }
    if !target.exists() {
        return Err(ShellError::from_message(format!("{path} does not exist")));
    }
    if !atb_core::paths::within_home(target) {
        return Err(ShellError::from_message(format!(
            "{path} is outside the home directory; Agent Toolbox does not open it"
        )));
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
            command.arg(format!("/select,{}", target.display()));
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
async fn save_config(
    request: atb_core::config::SaveConfigRequest,
) -> Result<atb_core::config::ConfigView, ShellError> {
    blocking(move || {
        atb_core::config::save(&request).map_err(ShellError::from_message)?;
        Ok(atb_core::config::view())
    })
    .await
}

/// Mark one finding ignored or restore it. The store is the user's own file,
/// written through the backup-and-undo path like any other setting.
#[tauri::command]
async fn ignore_finding(
    request: atb_core::ignore::IgnoreRequest,
) -> Result<Vec<atb_core::model::IgnoredFinding>, ShellError> {
    blocking(move || atb_core::ignore::set(&request).map_err(ShellError::from_message)).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if atb_core::paths::home_opt().is_none() {
        eprintln!("atb: cannot determine the home directory (HOME or USERPROFILE)");
        std::process::exit(3);
    }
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
            journal,
            undo_write,
            config,
            save_config,
            ignore_finding,
            start_agents_view,
            reveal,
            edit
        ])
        .run(tauri::generate_context!())
        .expect("error while running Agent Toolbox");
}
