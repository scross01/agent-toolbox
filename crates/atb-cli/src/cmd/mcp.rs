//! MCP servers per agent, the toggle plan, and handing the edit to a vendor CLI.

use crate::out::*;
use atb_core::edit::{plan_id, PlanView};
use atb_core::model::McpServer;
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

    let snap = scan::scan();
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
            let transport = match s.transport {
                atb_core::model::Transport::Stdio => "stdio",
                atb_core::model::Transport::Http => "http",
                atb_core::model::Transport::Sse => "sse",
                atb_core::model::Transport::InProcess => "in-process",
            };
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
                if s.read_only {
                    p.amber("app")
                } else if !s.writable {
                    // Shared rows belong to another agent's file; the rest are
                    // files the editor reads but cannot write.
                    p.dim(if s.shared { "shared" } else { "read" })
                } else {
                    p.dim("file")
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
        "{} {}  {}  {}  {} {}",
        p.dim("edit:"),
        p.dim("file — editable here"),
        p.dim("shared — read in from another agent's file"),
        p.dim("read — a file Agent Toolbox reads but cannot edit"),
        p.amber("app"),
        p.dim("— stored in the app's database; change it inside the app"),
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
    if delegate {
        if let Some(vendor) = registry::vendor_mcp_cli(agent_id) {
            if delegable(change) {
                return run_delegated(vendor, &["mcp", "remove", name]);
            }
            // `mcp add` takes the server definition as its second argument, and
            // a row's values are redacted here. Enabling must not write
            // `⟨redacted⟩` into a config, so it stays a native edit.
            eprintln!(
                "atb: {vendor} cannot enable a server by name through its CLI; editing the config instead"
            );
        } else {
            eprintln!("atb: {agent_id} has no vendor CLI for MCP; falling back to a native edit");
        }
    }

    let planned = match change {
        Change::SetEnabled(enabled) => edit::plan_mcp_toggle(agent_id, name, file, enabled),
        Change::Delete => edit::plan_mcp_delete(agent_id, name, file),
    };
    let plan = match planned {
        Ok(plan) => plan,
        Err(error) => {
            eprintln!("atb: {error}");
            return 3;
        }
    };
    show_and_apply(plan, apply, json, p)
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

    if json {
        emit_json(&serde_json::json!({
            "target": view.target,
            "op": view.op,
            "diff": view.diff,
            "redactions": view.redactions,
            "applied": apply,
        }));
    } else {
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
        if !apply {
            println!(
                "{}",
                p.dim("Dry run. Re-run with --apply to write (a backup is kept and `atb undo` reverts it).")
            );
        }
    }

    if !apply {
        return 0;
    }

    match write::apply(&plan) {
        Ok(applied) => {
            eprintln!(
                "atb: applied · journal {} · backup {}",
                applied.id, applied.backup
            );
            0
        }
        Err(e) => {
            eprintln!("atb: {e}");
            3
        }
    }
}

/// The one vendor verb this build can issue soundly is `mcp remove <name>`. A
/// removal needs only the name; `mcp add` needs the definition, which is
/// redacted in a scanned row.
fn delegable(change: Change) -> bool {
    matches!(change, Change::SetEnabled(false) | Change::Delete)
}

/// Run the vendor's own command with its arguments passed as one argument each,
/// so a server name with a space stays one name. Only a vendor exit of 0 is a
/// success: the rest is an operation that did not complete, never a finding
/// severity this tool did not compute.
fn run_delegated(program: &str, args: &[&str]) -> i32 {
    let shown: Vec<&str> = std::iter::once(program)
        .chain(args.iter().copied())
        .collect();
    println!("$ {}", shown.join(" "));
    match std::process::Command::new(program).args(args).status() {
        Ok(status) if status.success() => 0,
        Ok(status) => {
            let code = status
                .code()
                .map(|code| code.to_string())
                .unwrap_or_else(|| "on a signal".into());
            eprintln!(
                "atb: {program} exited {code} (the vendor's code is not an atb finding severity)"
            );
            3
        }
        Err(e) => {
            eprintln!("atb: cannot run {program}: {e}");
            3
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{delegable, Change};

    /// Only a removal is delegated: an enable would need the full definition,
    /// and the row this command holds has its secrets redacted.
    #[test]
    fn only_a_removal_is_delegated() {
        assert!(!delegable(Change::SetEnabled(true)));
        assert!(delegable(Change::SetEnabled(false)));
        assert!(delegable(Change::Delete));
    }
}
