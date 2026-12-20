//! Desktop shell. Every command is a thin call into `atb-core`, so the window
//! and the CLI cannot disagree about what is installed or what a toggle means.
//!
//! Each command runs its filesystem or network work on the blocking pool: a
//! scan reads the whole home directory and a usage probe waits on a daemon, and
//! neither belongs on the thread that keeps the window responsive.

use atb_core::edit::{PendingPlans, ShellError};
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
async fn snapshot(
    cache: tauri::State<'_, Arc<atb_core::cache::SnapshotCache>>,
    fresh: Option<bool>,
) -> Result<Arc<atb_core::model::Snapshot>, ShellError> {
    // Usage is read with the scan so the findings the window shows are the same
    // ones `atb doctor` computes from the same sessions. A Rescan asks for
    // fresh; everything else reads the cache the app's writes invalidate.
    let cache = cache.inner().clone();
    blocking(move || {
        let snapshot = if fresh.unwrap_or(false) {
            cache.fresh()
        } else {
            cache.get()
        };
        // The cached Arc is returned as is: serde serialises it once, by
        // reference, with no copy of the snapshot.
        Ok(snapshot)
    })
    .await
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
    blocking(move || atb_core::skills::read_manifest(&request.path).map_err(ShellError::from)).await
}

/// One skill against the upstream GitHub tree its install record names. Read
/// only: it fetches the tree and compares it, and never writes a file.
#[tauri::command]
async fn skill_verify(
    request: atb_core::edit::SkillPathRequest,
) -> Result<atb_core::skills::InstallVerification, ShellError> {
    blocking(move || atb_core::skills::verify(&request.path).map_err(ShellError::from)).await
}

#[tauri::command]
async fn mcp_apply(
    state: tauri::State<'_, Arc<PendingPlans>>,
    cache: tauri::State<'_, Arc<atb_core::cache::SnapshotCache>>,
    request: atb_core::edit::ApplyRequest,
) -> Result<atb_core::write::AppliedView, ShellError> {
    let plans = state.inner().clone();
    let cache = cache.inner().clone();
    let applied =
        blocking(move || atb_core::edit::apply_and_invalidate(&plans, &cache, &request.id)).await?;
    Ok(atb_core::write::AppliedView {
        applied: true,
        write: applied,
    })
}

/// Every reversible write this machine has applied, newest last.
#[tauri::command]
async fn journal() -> Result<Vec<atb_core::write::JournalEntry>, ShellError> {
    blocking(|| atb_core::write::journal_checked().map_err(ShellError::from_io)).await
}

/// Undo one applied plan by id, or the newest when `id` is None.
#[tauri::command]
async fn undo_write(
    cache: tauri::State<'_, Arc<atb_core::cache::SnapshotCache>>,
    id: Option<String>,
) -> Result<usize, ShellError> {
    let cache = cache.inner().clone();
    let undone =
        blocking(move || atb_core::write::undo(id.as_deref()).map_err(ShellError::from_io)).await?;
    // Undo is a different write call: it names a journal entry, not a pending
    // plan id, so it keeps its own invalidate.
    cache.invalidate();
    Ok(undone)
}

/// Start the Agents View daemon. A deliberate click, never a scan side effect;
/// the core owns the command line so this cannot drift from the CLI.
#[tauri::command]
async fn start_agents_view(
    cache: tauri::State<'_, Arc<atb_core::cache::SnapshotCache>>,
) -> Result<(), ShellError> {
    let cache = cache.inner().clone();
    blocking(|| atb_core::usage::start_daemon().map_err(ShellError::from_message)).await?;
    cache.invalidate();
    Ok(())
}

/// Show a path in the desktop's file manager. The path comes from a scan row,
/// so it is trusted, but a relative, missing or outside-home one is refused
/// rather than handed to a shell.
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
/// displays; the core expands it and owns the rule (absolute, existing, inside
/// `$HOME`, the same as writes). This function only spawns.
fn open_target(path: &str, reveal: bool) -> Result<(), ShellError> {
    let target = atb_core::paths::opener_target(path).map_err(ShellError::from_message)?;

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
            target.parent().unwrap_or(&target)
        } else {
            &target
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
    cache: tauri::State<'_, Arc<atb_core::cache::SnapshotCache>>,
    request: atb_core::config::SaveConfigRequest,
) -> Result<atb_core::config::ConfigView, ShellError> {
    let cache = cache.inner().clone();
    let view = blocking(move || {
        atb_core::config::save(&request).map_err(ShellError::from)?;
        Ok(atb_core::config::view())
    })
    .await?;
    cache.invalidate();
    Ok(view)
}

/// Mark one finding ignored or restore it. The store is the user's own file,
/// written through the backup-and-undo path like any other setting.
#[tauri::command]
async fn ignore_finding(
    cache: tauri::State<'_, Arc<atb_core::cache::SnapshotCache>>,
    request: atb_core::ignore::IgnoreRequest,
) -> Result<Vec<atb_core::model::IgnoredFinding>, ShellError> {
    let cache = cache.inner().clone();
    let entries =
        blocking(move || atb_core::ignore::set(&request).map_err(ShellError::from)).await?;
    cache.invalidate();
    Ok(entries)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if atb_core::paths::home_opt().is_none() {
        eprintln!("atb: cannot determine the home directory (HOME or USERPROFILE)");
        std::process::exit(3);
    }
    tauri::Builder::default()
        .manage(Arc::new(PendingPlans::new()))
        .manage(Arc::new(atb_core::cache::SnapshotCache::default()))
        .invoke_handler(tauri::generate_handler![
            snapshot,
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

#[cfg(test)]
mod tests {
    use super::open_target;
    use atb_core::config::{SaveConfigRequest, SettingPatch};

    // The refusals happen before `Command::spawn`, so these tests are
    // platform-neutral and never open a file manager.
    #[test]
    fn a_relative_opener_path_is_refused() {
        assert!(open_target("relative/path", true).is_err());
    }

    #[test]
    fn an_opener_path_outside_home_is_refused() {
        assert!(open_target("/etc/hosts", false).is_err());
    }

    #[test]
    fn settings_adapter_desktop_request_preserves_omission() {
        let omitted: SaveConfigRequest =
            serde_json::from_str(r#"{"agentsview_url":"http://127.0.0.1:8090"}"#)
                .expect("a desktop config request decodes");
        let patch = omitted.patch();
        assert_eq!(
            patch.agentsview_url,
            SettingPatch::Set("http://127.0.0.1:8090".into())
        );
        assert_eq!(
            patch.agentsview_token,
            SettingPatch::Keep,
            "an omitted token leaves the stored token intact"
        );

        let nulls: SaveConfigRequest =
            serde_json::from_str(r#"{"agentsview_url":null,"agentsview_token":null}"#)
                .expect("null fields decode");
        let patch = nulls.patch();
        assert_eq!(patch.agentsview_url, SettingPatch::Clear);
        assert_eq!(patch.agentsview_token, SettingPatch::Keep);

        let cleared: SaveConfigRequest =
            serde_json::from_str(r#"{"agentsview_url":"","agentsview_token":""}"#)
                .expect("blank fields decode");
        let patch = cleared.patch();
        assert_eq!(patch.agentsview_url, SettingPatch::Clear);
        assert_eq!(patch.agentsview_token, SettingPatch::Clear);
    }
}
