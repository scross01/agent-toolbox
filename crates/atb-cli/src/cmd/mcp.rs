//! MCP servers per agent, the toggle plan, and handing the edit to a vendor CLI.

use crate::out::*;
use atb_core::edit::{plan_id, PlanView};
use atb_core::model::{McpEditState, McpServer};
use atb_core::{edit, registry, scan, write};

/// What a one-server command does to the entry it names.
#[derive(Copy, Clone)]
enum Change {
    SetEnabled(bool),
    Delete,
}

/// The `mcp` flags as clap parsed them, so the one-server path and the listing
/// path share an entry point without a row of positional arguments.
pub(crate) struct Args {
    pub agent: Option<String>,
    pub disable: Option<String>,
    pub enable: Option<String>,
    pub delete: Option<String>,
    pub file: Option<String>,
    pub apply: bool,
    pub delegate: bool,
}

pub(crate) fn run(args: Args, json: bool, p: &Paint) -> i32 {
    let Args {
        agent,
        disable,
        enable,
        delete,
        file,
        apply,
        delegate,
    } = args;
    let named = [disable.is_some(), enable.is_some(), delete.is_some()]
        .iter()
        .filter(|given| **given)
        .count();
    if named > 1 {
        eprintln!("atb: --disable, --enable and --delete are mutually exclusive");
        return 3;
    }
    let requested = match (disable.as_deref(), enable.as_deref(), delete.as_deref()) {
        (Some(name), ..) => Some((name, Change::SetEnabled(false))),
        (_, Some(name), _) => Some((name, Change::SetEnabled(true))),
        (.., Some(name)) => Some((name, Change::Delete)),
        _ => None,
    };
    // A flag that only makes sense with a verb must not be ignored silently: the
    // user would believe an apply or a delegated removal happened.
    if requested.is_none() && (apply || delegate || file.is_some()) {
        eprintln!("atb: --apply/--delegate/--file need --disable, --enable or --delete");
        return 3;
    }
    if let Some((name, change)) = requested {
        let Some(agent_id) = agent.as_deref() else {
            eprintln!("atb: --agent is required with --disable/--enable/--delete");
            return 3;
        };
        return edit_mcp(
            Edit {
                agent_id,
                name,
                file: file.as_deref(),
                change,
            },
            apply,
            delegate,
            json,
            p,
        );
    }

    let snap = scan::scan_scoped(scan::ReadScope::MCP);
    let filtered = agent.is_some();
    let servers: Vec<&McpServer> = snap
        .mcp
        .iter()
        .filter(|s| agent.as_deref().map(|a| s.agent == a).unwrap_or(true))
        .collect();

    if json {
        emit_json(&serde_json::json!({
            "servers": snap.mcp,
            "filtered": filtered,
        }));
        return 0;
    }

    if servers.is_empty() {
        println!("{}", p.dim("No MCP servers found in any probed location."));
        for probe in snap
            .probes
            .iter()
            .filter(|pr| pr.path.contains("mcp") || pr.path.contains("config"))
        {
            println!("{} {}", p.dim("·"), p.dim(&probe.path));
        }
        return 0;
    }

    let rows: Vec<Vec<String>> = servers
        .iter()
        .map(|s| {
            let transport = s.transport.label();
            vec![
                if s.enabled {
                    p.ok("●")
                } else {
                    p.amber("◐")
                },
                s.name.clone(),
                s.agent.clone(),
                if s.shared {
                    "shared".to_string()
                } else {
                    "own".to_string()
                },
                transport.to_string(),
                s.command
                    .clone()
                    .or(s.url.clone())
                    .unwrap_or_else(|| "—".into()),
                // The one thing a terminal user needs before reaching for a
                // toggle: whether the core says this row can be written here.
                {
                    let state = s.edit_state();
                    match state {
                        McpEditState::File | McpEditState::Shared => p.dim(state.label()),
                        McpEditState::Read | McpEditState::App | McpEditState::Managed => {
                            p.amber(state.label())
                        }
                    }
                },
                s.source.file.clone(),
            ]
        })
        .collect();
    table(
        &rows,
        &[
            "",
            "server",
            "agent",
            "via",
            "transport",
            "target",
            "edit",
            "file",
        ],
        p,
        &[],
    );
    println!();
    println!(
        "{} {}  {}  {}  {} {}  {} {}",
        p.dim("edit:"),
        p.dim("file — editable here"),
        p.dim("shared — read in from another agent's file"),
        p.dim("read — a file Agent Toolbox reads but cannot edit"),
        p.amber("app"),
        p.dim("— stored in the app's database; change it inside the app"),
        p.amber("managed"),
        p.dim("— a bundle its app launches; change it inside the app"),
    );
    0
}

/// The one server a command names: the agent, the name, and the config file the
/// row shows when the server is declared more than once.
struct Edit<'a> {
    agent_id: &'a str,
    name: &'a str,
    file: Option<&'a str>,
    change: Change,
}

fn edit_mcp(edit: Edit, apply: bool, delegate: bool, json: bool, p: &Paint) -> i32 {
    let Edit {
        agent_id,
        name,
        file,
        change,
    } = edit;

    // Build the native plan first: it resolves the file, refuses a read-only or
    // managed row, and gives the delegation a target to protect.
    let planned = match change {
        Change::SetEnabled(enabled) => edit::plan_mcp_toggle(agent_id, name, file, enabled),
        Change::Delete => edit::plan_mcp_delete(agent_id, name, file),
    };
    let plan = match planned {
        Ok(plan) => plan,
        Err(error) => {
            eprintln!(
                "atb: {}",
                sanitized(&atb_core::secrets::redact_text(&error.to_string()))
            );
            return 3;
        }
    };

    if delegate {
        match registry::vendor_mcp_cli(agent_id) {
            Some(vendor) if delegable(change) => {
                if !edit::delegation_allowed(agent_id, name, file) {
                    eprintln!(
                        "atb: `{}` is not declared exactly once for {}; {} cannot pick a file, so edit the config instead",
                        sanitized(name),
                        sanitized(agent_id),
                        sanitized(vendor)
                    );
                    return 3;
                }
                let Some(argv) = remove_argv(vendor, name) else {
                    eprintln!(
                        "atb: `--delegate` has no proven `mcp remove` scope for {}; re-run without it to edit the config natively",
                        sanitized(vendor)
                    );
                    return 3;
                };
                return delegate_delete(vendor, plan, &argv, apply, json, p);
            }
            Some(vendor) => {
                // `mcp add` takes the server definition as its second argument,
                // and a row's values are redacted here. Enabling must not write
                // `⟨redacted⟩` into a config, and a flag that asked for the
                // vendor must not silently become a native edit.
                eprintln!(
                    "atb: `--delegate` cannot hand this change to {}; re-run without it to edit the config natively",
                    sanitized(vendor)
                );
                return 3;
            }
            None => {
                eprintln!(
                    "atb: {} has no vendor MCP CLI, so `--delegate` has nothing to run; re-run without it to edit the config natively",
                    sanitized(agent_id)
                );
                return 3;
            }
        }
    }
    show_and_apply(plan, apply, json, p)
}

/// The exact vendor argv for an MCP removal, or None when this build has not
/// proven that vendor's remove verb and scope. `claude` needs `-s user`:
/// without it the vendor removes the entry from whichever scope it exists in,
/// which may be a project file atb never previewed or backed up.
fn remove_argv<'a>(vendor: &str, name: &'a str) -> Option<Vec<&'a str>> {
    // One verb for every vendor; the scope is the part that had to be proven.
    let mut argv = vec!["mcp", "remove"];
    match vendor {
        "claude" => argv.extend(["-s", "user", name]),
        "codex" | "agy" => argv.push(name),
        _ => return None,
    }
    Some(argv)
}

/// The vendor command as a reader sees it. Both the dry run and the real run
/// print this, so the preview cannot drift from what will execute.
fn delegated_command(vendor: &str, argv: &[&str]) -> String {
    std::iter::once(vendor)
        .chain(argv.iter().copied())
        .map(sanitized)
        .collect::<Vec<_>>()
        .join(" ")
}

/// A delegated removal is still a write Agent Toolbox must be able to undo. The
/// file is backed up and journaled before the vendor runs; a dry run runs
/// nothing at all.
fn delegate_delete(
    vendor: &str,
    plan: atb_core::write::Plan,
    argv: &[&str],
    apply: bool,
    json: bool,
    p: &Paint,
) -> i32 {
    let view = PlanView::new(plan_id(), &plan);
    if !apply {
        if json {
            emit_json(&view_json(&view, false, None, None));
        } else {
            print_plan(&view, p);
            println!("$ {}", delegated_command(vendor, argv));
            println!(
                "{}",
                p.dim("Dry run. Re-run with --apply to run it (a backup is kept and `atb undo` reverts it).")
            );
        }
        return 0;
    }

    let guard = match atb_core::write::begin_external(&plan.target, &plan.op) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!(
                "atb: {}",
                sanitized(&atb_core::secrets::redact_text(&error.to_string()))
            );
            return 3;
        }
    };
    // Read after the guard took the journal lock: a concurrent writer cannot
    // slip in between this snapshot and the vendor run.
    let before = std::fs::read(&plan.target).ok();
    let code = run_delegated(vendor, argv, json);
    if code != 0 {
        if let Err(error) = guard.rollback() {
            eprintln!(
                "atb: could not restore the file after {} failed: {}",
                sanitized(vendor),
                sanitized(&error.to_string())
            );
        }
        return code;
    }
    // The vendor may have removed the entry from another scope and left this
    // file alone. That is not a success: the backup would be committed for a
    // change that never happened here, and undo would silently do nothing.
    let after = std::fs::read(&plan.target).ok();
    if before == after {
        if let Err(error) = guard.rollback() {
            eprintln!(
                "atb: could not roll back the delegated write for {}: {}",
                sanitized(vendor),
                sanitized(&error.to_string())
            );
            return 3;
        }
        eprintln!(
            "atb: {} finished but {} did not change; it may have removed the entry from another scope. Check the project configuration, then re-run without --delegate to edit this file.",
            sanitized(vendor),
            sanitized(&plan.target.display().to_string())
        );
        return 3;
    }
    match guard.commit() {
        Ok(applied) => {
            if json {
                emit_json(&view_json(&view, true, Some(&applied), None));
            } else {
                eprintln!(
                    "atb: applied · journal {} · backup {}",
                    sanitized(&applied.id),
                    sanitized(&applied.backup)
                );
            }
            0
        }
        Err(error) => {
            eprintln!(
                "atb: {}",
                sanitized(&atb_core::secrets::redact_text(&error.to_string()))
            );
            3
        }
    }
}

/// Print a plan and, with `apply`, write it. Shared by `mcp` and `skills` so a
/// preview reads the same whichever command produced it: dry run by default, a
/// backup and a journal line on apply.
pub(crate) fn show_and_apply(
    plan: atb_core::write::Plan,
    apply: bool,
    json: bool,
    p: &Paint,
) -> i32 {
    let view = PlanView::new(plan_id(), &plan);

    if !apply {
        if json {
            emit_json(&view_json(&view, false, None, None));
        } else {
            print_plan(&view, p);
            println!(
                "{}",
                p.dim("Dry run. Re-run with --apply to write (a backup is kept and `atb undo` reverts it).")
            );
        }
        return 0;
    }

    // The report is written from the result, not from the request: a write that
    // failed cannot print `applied: true`.
    match write::apply(&plan) {
        Ok(applied) => {
            if json {
                emit_json(&view_json(&view, true, Some(&applied), None));
            } else {
                print_plan(&view, p);
                eprintln!(
                    "atb: applied · journal {} · backup {}",
                    sanitized(&applied.id),
                    sanitized(&applied.backup)
                );
            }
            0
        }
        Err(error) => {
            if json {
                let detail = atb_core::secrets::redact_text(&error.to_string());
                emit_json(&view_json(&view, false, None, Some(&detail)));
            }
            eprintln!("atb: {}", sanitized(&error.to_string()));
            3
        }
    }
}

fn view_json(
    view: &PlanView,
    applied: bool,
    result: Option<&atb_core::write::Applied>,
    error: Option<&str>,
) -> serde_json::Value {
    let mut value = serde_json::json!({
        "target": &view.target,
        "op": &view.op,
        "diff": &view.diff,
        "redactions": view.redactions,
        "applied": applied,
    });
    // The applied write serializes itself, so this envelope carries the same
    // `id`, `target` and `backup` the window and the server return, and no
    // shell can leave the backup out.
    if let Some(result) = result {
        if let Ok(serde_json::Value::Object(fields)) = serde_json::to_value(result) {
            for (key, field) in fields {
                value[key] = field;
            }
        }
    }
    if let Some(error) = error {
        value["error"] = serde_json::json!(error);
    }
    value
}

fn print_plan(view: &PlanView, p: &Paint) {
    println!("{}", p.bold(&view.op));
    println!("{}", p.dim(&view.target));
    println!();
    for line in &view.diff {
        use write::DiffKind;
        match line.kind {
            DiffKind::Add => println!("{}", p.ok(&format!("+ {}", line.text))),
            DiffKind::Remove => println!("{}", p.red(&format!("- {}", line.text))),
            DiffKind::Context | DiffKind::Skip => println!("  {}", p.dim(&line.text)),
        }
    }
    println!();
    if view.redactions > 0 {
        println!(
            "{}",
            p.dim(&format!(
                "{} line(s) carry a redacted credential.",
                view.redactions
            ))
        );
    }
}

/// The one vendor verb this build can issue soundly is `mcp remove <name>`, and
/// only for an explicit delete. Disabling is a reversible setting, not a reason
/// to remove a definition; `mcp add` needs the definition, which is redacted in
/// a scanned row.
fn delegable(change: Change) -> bool {
    matches!(change, Change::Delete)
}

/// Run the vendor's own command with its arguments passed as one argument each,
/// so a server name with a space stays one name. Only a vendor exit of 0 is a
/// success: the rest is an operation that did not complete, never a finding
/// severity this tool did not compute.
fn run_delegated(program: &str, args: &[&str], json: bool) -> i32 {
    // With `--json` stdout carries the envelope alone; the command line is for
    // a reader, so it goes to stderr.
    let shown = delegated_command(program, args);
    if json {
        eprintln!("$ {shown}");
    } else {
        println!("$ {shown}");
    }
    match std::process::Command::new(program).args(args).status() {
        Ok(status) if status.success() => vendor_exit(status.code()),
        Ok(status) => {
            let code = status
                .code()
                .map(|code| code.to_string())
                .unwrap_or_else(|| "on a signal".into());
            eprintln!(
                "atb: {} exited {code} (the vendor's code is not an atb finding severity)",
                sanitized(program)
            );
            vendor_exit(status.code())
        }
        Err(e) => {
            eprintln!(
                "atb: cannot run {}: {}",
                sanitized(program),
                sanitized(&e.to_string())
            );
            vendor_exit(None)
        }
    }
}

/// A vendor CLI's exit status as atb's: success stays 0, a failure or a signal
/// is 3 (it is not an atb finding severity).
fn vendor_exit(code: Option<i32>) -> i32 {
    match code {
        Some(0) => 0,
        _ => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::{delegable, remove_argv, vendor_exit, view_json, Change};
    use atb_core::edit::PlanView;
    use atb_core::write::Applied;

    /// An apply envelope names the journal entry and the backup, exactly as the
    /// window and the server do.
    #[test]
    fn an_apply_envelope_carries_the_backup() {
        let view = PlanView {
            id: "plan-1".into(),
            target: "~/.claude.json".into(),
            op: "disable brave".into(),
            diff: Vec::new(),
            redactions: 0,
        };
        let applied = Applied {
            id: "journal-7".into(),
            target: "~/.claude.json".into(),
            backup: "/tmp/atb/backup-7".into(),
        };
        let value = view_json(&view, true, Some(&applied), None);
        assert_eq!(value["applied"], true);
        assert_eq!(value["id"], "journal-7");
        assert_eq!(value["backup"], "/tmp/atb/backup-7");
    }

    /// Only an explicit delete is delegated. A disable is a toggle in the file;
    /// the vendor would remove the definition instead.
    #[test]
    fn only_a_delete_is_delegated() {
        assert!(!delegable(Change::SetEnabled(true)));
        assert!(!delegable(Change::SetEnabled(false)));
        assert!(delegable(Change::Delete));
    }

    /// One table decides the argv: claude is pinned to the user scope (without
    /// it the vendor may remove a project entry atb never backed up), and a
    /// vendor with no proven remove verb has no argv at all.
    #[test]
    fn a_removal_argv_names_the_proven_scope() {
        let command = |vendor: &str| remove_argv(vendor, "my server").map(|argv| argv.join(" "));
        assert_eq!(
            command("claude").as_deref(),
            Some("mcp remove -s user my server")
        );
        assert_eq!(command("codex").as_deref(), Some("mcp remove my server"));
        assert_eq!(command("agy").as_deref(), Some("mcp remove my server"));
        assert_eq!(command("opencode"), None);
        assert_eq!(command("copilot"), None);

        let claude = remove_argv("claude", "my server").unwrap();
        assert_eq!(
            claude.last(),
            Some(&"my server"),
            "a name with a space stays one argument"
        );
    }

    /// A vendor code is not an atb severity: only success is 0.
    #[test]
    fn a_vendor_code_is_mapped_to_the_run_outcome() {
        assert_eq!(vendor_exit(Some(0)), 0);
        assert_eq!(vendor_exit(Some(1)), 3);
        assert_eq!(vendor_exit(Some(130)), 3);
        assert_eq!(vendor_exit(None), 3);
    }
}
