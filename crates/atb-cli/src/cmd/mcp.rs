//! MCP servers per agent, the toggle plan, and handing the edit to a vendor CLI.

use crate::out::*;
use atb_core::edit::{plan_id, PlanView};
use atb_core::model::McpServer;
use atb_core::{edit, registry, scan, write};

pub(crate) fn run(
    agent: Option<String>,
    disable: Option<String>,
    enable: Option<String>,
    apply: bool,
    delegate: bool,
    json: bool,
    p: &Paint,
) -> i32 {
    if disable.is_some() && enable.is_some() {
        eprintln!("atb: --disable and --enable are mutually exclusive");
        return 3;
    }
    if let Some(name) = disable.as_deref().or(enable.as_deref()) {
        let want_enabled = enable.is_some();
        let Some(agent_id) = agent.as_deref() else {
            eprintln!("atb: --agent is required with --disable/--enable");
            return 3;
        };
        return edit_mcp(agent_id, name, want_enabled, apply, delegate, json, p);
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

fn edit_mcp(
    agent_id: &str,
    name: &str,
    want_enabled: bool,
    apply: bool,
    delegate: bool,
    json: bool,
    p: &Paint,
) -> i32 {
    if delegate {
        if let Some(vendor) = registry::vendor_mcp_cli(agent_id) {
            let verb = if want_enabled { "add" } else { "remove" };
            return run_delegated(vendor, &["mcp", verb, name]);
        }
        eprintln!("atb: {agent_id} has no vendor CLI for MCP; falling back to a native edit");
    }

    let plan = match edit::plan_mcp_toggle(agent_id, name, want_enabled) {
        Ok(plan) => plan,
        Err(error) => {
            eprintln!("atb: {error}");
            return 3;
        }
    };
    let view = PlanView::new(plan_id(), &plan);

    if json {
        emit_json(&serde_json::json!({
            "target": view.target,
            "op": view.op,
            "diff": view.diff,
            "redactions": view.redactions,
            "applied": apply,
        }));
        if !apply {
            return 0;
        }
    } else {
        println!("{}", p.bold(&format!("{} {name}", view.op)));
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
            return 0;
        }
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
