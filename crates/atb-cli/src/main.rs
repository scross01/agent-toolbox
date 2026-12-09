//! `atb` — the Agent Toolbox CLI.
//!
//! The CLI is the engine, not a subset of the app: every capability has a flag
//! here, output is parseable when piped, and exit codes are the CI contract.
//!
//! Exit codes: 0 clean, 1 attention, 2 blocker (from `Snapshot::exit_code`),
//! 3 the operation could not complete (usage error, write failure, a vendor
//! command that failed). A vendor CLI code returned by `--delegate` is mapped
//! to 3 because it is not an atb finding severity.

use atb_core::edit::{plan_id, PlanView};
use atb_core::model::{InstallState, McpServer, Severity, Skill};
use atb_core::{edit, registry, scan, write};
use clap::{Parser, Subcommand, ValueEnum};
use std::io::IsTerminal;
use std::path::PathBuf;

mod serve;

#[derive(Parser)]
#[command(
    name = "atb",
    about = "Inventories and manages the AI agent harnesses installed on this machine",
    version
)]
struct Cli {
    #[arg(long, global = true, help = "Emit JSON instead of a table")]
    json: bool,
    #[arg(long, global = true, help = "Disable colour even on a TTY")]
    no_color: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan every known location and print a summary
    Scan {
        #[arg(long, help = "Write the full snapshot to this path")]
        out: Option<PathBuf>,
    },
    /// List detected agents
    Agents {
        #[arg(long, value_enum, default_value = "all")]
        state: StateFilter,
    },
    /// Show MCP servers and the agents that define them
    Mcp {
        #[arg(long)]
        agent: Option<String>,
        /// Disable a server: shows a diff unless --apply is passed
        #[arg(long, value_name = "NAME")]
        disable: Option<String>,
        #[arg(long)]
        enable: Option<String>,
        #[arg(long)]
        apply: bool,
        /// Hand the change to the vendor CLI instead of editing the file
        #[arg(long)]
        delegate: bool,
    },
    /// List installed skills, their copies, their drift state and where each copy resolves
    Skills {
        #[arg(long)]
        agent: Option<String>,
    },
    /// Report findings grouped by severity (exit 2 blocker, 1 attention)
    Doctor,
    /// Show Agents View usage, read from its HTTP API
    Usage {
        /// Explicitly start the Agents View daemon. Never done implicitly.
        #[arg(long)]
        start_daemon: bool,
    },
    /// Write the snapshot JSON (used by the desktop app and for scripting)
    Snapshot {
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// Serve the built UI and a live snapshot over loopback
    Serve {
        #[arg(long, default_value_t = 7788)]
        port: u16,
        #[arg(long, default_value = "ui/dist")]
        dir: PathBuf,
    },
    /// Undo a previous write by restoring its backup
    Undo {
        #[arg(long)]
        id: Option<String>,
    },
    /// List the write journal
    Journal,
}

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
enum StateFilter {
    All,
    Installed,
    ConfigOnly,
    NotFound,
}

fn main() {
    let cli = Cli::parse();
    let color =
        std::io::stdout().is_terminal() && !cli.no_color && std::env::var_os("NO_COLOR").is_none();

    let paint = Paint { on: color };
    let code = match cli.command {
        Command::Scan { out } => cmd_scan(out, cli.json, &paint),
        Command::Agents { state } => cmd_agents(state, cli.json, &paint),
        Command::Mcp {
            agent,
            disable,
            enable,
            apply,
            delegate,
        } => cmd_mcp(agent, disable, enable, apply, delegate, cli.json, &paint),
        Command::Skills { agent } => cmd_skills(agent, cli.json, &paint),
        Command::Doctor => cmd_doctor(cli.json, &paint),
        Command::Usage { start_daemon } => cmd_usage(start_daemon, cli.json, &paint),
        Command::Snapshot { out } => cmd_snapshot(out),
        Command::Serve { port, dir } => serve::run(port, dir),
        Command::Undo { id } => cmd_undo(id),
        Command::Journal => cmd_journal(cli.json),
    };
    std::process::exit(code);
}

// ---------- output helpers ----------

struct Paint {
    on: bool,
}

impl Paint {
    fn dim(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[2m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn red(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[31m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn amber(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[33m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn ok(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[36m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn bold(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[1m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    /// Dim a whole line, including cells that carry their own colour. A cell's
    /// reset clears every attribute, dim included, so the attribute is re-opened
    /// after each one; wrapping alone left the rest of the row undimmed.
    fn dim_line(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[2m{}\x1b[0m", s.replace("\x1b[0m", "\x1b[0m\x1b[2m"))
        } else {
            s.to_string()
        }
    }
}

fn lamp_for_state(state: InstallState, p: &Paint) -> String {
    match state {
        InstallState::Installed => p.ok("●"),
        InstallState::ConfigOnly => p.amber("◐"),
        InstallState::NotFound => p.dim("○"),
    }
}

/// The executable a given surface runs, or a dash when it is not installed.
/// A vendor can have one of each: a CLI binary on `PATH` and a separate
/// executable inside its app bundle.
fn surface_binary(agent: &atb_core::model::Agent, want: &[atb_core::model::Surface]) -> String {
    agent
        .surfaces
        .iter()
        .find(|s| want.contains(&s.surface) && s.state == InstallState::Installed)
        .and_then(|s| s.binary.clone())
        .unwrap_or_else(|| "—".to_string())
}

/// Which surfaces are actually installed: `cli`, `desktop`, `cli+desktop`.
fn surface_label(agent: &atb_core::model::Agent) -> String {
    let installed: Vec<&str> = agent
        .surfaces
        .iter()
        .filter(|s| s.state == InstallState::Installed)
        .map(|s| s.surface.label())
        .collect();
    if installed.is_empty() {
        let configured: Vec<&str> = agent
            .surfaces
            .iter()
            .filter(|s| s.state == InstallState::ConfigOnly)
            .map(|s| s.surface.label())
            .collect();
        return if configured.is_empty() {
            "—".to_string()
        } else {
            format!("{}+config", configured.join("+"))
        };
    }
    installed.join("+")
}

fn state_word(state: InstallState) -> &'static str {
    match state {
        InstallState::Installed => "installed",
        InstallState::ConfigOnly => "config only",
        InstallState::NotFound => "not found",
    }
}

fn severity_mark(s: Severity, p: &Paint) -> String {
    match s {
        Severity::Blocker => p.red("✕"),
        Severity::Attention => p.amber("⚠"),
        Severity::Note => p.dim("○"),
    }
}

/// `muted` marks rows that are evidence rather than a current install — a
/// discontinued product whose configuration is still on disk. The dim covers the
/// whole line, and the caller also carries the word, because dim is no signal in
/// a terminal without colour.
fn table(rows: &[Vec<String>], header: &[&str], p: &Paint, muted: &[bool]) {
    for line in render_table(rows, header, p, muted) {
        println!("{line}");
    }
}

fn render_table(rows: &[Vec<String>], header: &[&str], p: &Paint, muted: &[bool]) -> Vec<String> {
    let mut widths = vec![0usize; header.len()];
    for (i, h) in header.iter().enumerate() {
        widths[i] = h.chars().count();
    }
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            if i < widths.len() {
                widths[i] = widths[i].max(width_of(cell));
            }
        }
    }
    let line = |cells: &[String]| {
        cells
            .iter()
            .enumerate()
            .map(|(i, c)| pad(c, widths[i]))
            .collect::<Vec<_>>()
            .join("  ")
    };
    let header_cells: Vec<String> = header.iter().map(|h| p.dim(h)).collect();
    let mut lines = vec![line(&header_cells)];
    for (index, row) in rows.iter().enumerate() {
        let text = line(row);
        lines.push(if muted.get(index).copied().unwrap_or(false) {
            p.dim_line(&text)
        } else {
            text
        });
    }
    lines
}

/// A string with its ANSI sequences removed. Colour codes take no columns on
/// screen but are characters in the string, and counting them made a painted
/// cell's column wider than its heading — so every column right of the first
/// painted cell drifted.
fn visible(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(index) = rest.find('\x1b') {
        out.push_str(&rest[..index]);
        rest = &rest[index..];
        let end = rest.find('m').map(|i| i + 1).unwrap_or(rest.len());
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn width_of(s: &str) -> usize {
    visible(s).chars().count()
}

fn pad(s: &str, width: usize) -> String {
    let len = width_of(s);
    if len >= width {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(width - len))
    }
}

fn emit_json<T: serde::Serialize>(value: &T) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_default()
    );
}

// ---------- commands ----------

fn cmd_scan(out: Option<PathBuf>, json: bool, p: &Paint) -> i32 {
    let snap = scan::scan();
    if let Some(path) = out {
        let text = serde_json::to_string_pretty(&snap).unwrap_or_default();
        if let Err(e) = std::fs::write(&path, text) {
            eprintln!("atb: cannot write {}: {e}", path.display());
            return 3;
        }
    }
    if json {
        emit_json(&snap);
        return snap.exit_code();
    }

    let c = &snap.counters;
    println!(
        "{}",
        p.bold(&format!("{} · {}", snap.host, snap.generated_at))
    );
    println!(
        "{} agents ({} installed)   {} MCP servers   {} skills   {} findings",
        c.agents, c.agents_installed, c.mcp_servers, c.skills, c.findings
    );
    if c.blockers + c.attention + c.notes > 0 {
        println!(
            "{} {} {}",
            p.red(&format!("✕ {}", c.blockers)),
            p.amber(&format!("⚠ {}", c.attention)),
            p.dim(&format!("○ {}", c.notes))
        );
    }
    println!(
        "{}",
        p.dim(&format!(
            "scanned in {}ms · {} probes",
            snap.duration_ms,
            snap.probes.len()
        ))
    );
    snap.exit_code()
}

fn cmd_agents(state: StateFilter, json: bool, p: &Paint) -> i32 {
    let snap = scan::scan();
    let agents: Vec<_> = snap
        .agents
        .iter()
        .filter(|a| match state {
            StateFilter::All => true,
            StateFilter::Installed => a.state == InstallState::Installed,
            StateFilter::ConfigOnly => a.state == InstallState::ConfigOnly,
            StateFilter::NotFound => a.state == InstallState::NotFound,
        })
        .collect();

    if json {
        // The unfiltered set the exit code is computed from, plus the marker
        // that says a human-facing view was narrowed.
        emit_json(&serde_json::json!({
            "agents": snap.agents,
            "filtered": state != StateFilter::All,
        }));
        return 0;
    }

    let rows: Vec<Vec<String>> = agents
        .iter()
        .map(|a| {
            vec![
                lamp_for_state(a.state, p),
                if a.discontinued {
                    format!("{} · discontinued", a.name)
                } else {
                    a.name.clone()
                },
                state_word(a.state).to_string(),
                surface_label(a),
                count_cell(a.mcp_servers, a.mcp_shared),
                count_cell(a.skills, a.skills_shared),
                a.sessions
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "—".into()),
                surface_binary(a, &[atb_core::model::Surface::Cli]),
                surface_binary(
                    a,
                    &[
                        atb_core::model::Surface::Desktop,
                        atb_core::model::Surface::Ide,
                    ],
                ),
            ]
        })
        .collect();
    let muted: Vec<bool> = agents.iter().map(|a| a.discontinued).collect();
    table(
        &rows,
        &[
            "",
            "agent",
            "state",
            "surfaces",
            "mcp",
            "skills",
            "sessions",
            "cli binary",
            "desktop binary",
        ],
        p,
        &muted,
    );
    0
}

/// `2 +1` reads as two own entries plus one read in from elsewhere.
fn count_cell(own: usize, shared: usize) -> String {
    if shared == 0 {
        own.to_string()
    } else {
        format!("{own} +{shared}")
    }
}

fn cmd_mcp(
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

fn cmd_skills(agent: Option<String>, json: bool, p: &Paint) -> i32 {
    let snap = scan::scan();
    let filtered = agent.is_some();
    let skills: Vec<&Skill> = snap
        .skills
        .iter()
        .filter(|s| {
            agent
                .as_deref()
                .map(|a| s.agents.iter().any(|x| x == a))
                .unwrap_or(true)
        })
        .collect();

    if json {
        emit_json(&serde_json::json!({
            "skills": snap.skills,
            "filtered": filtered,
        }));
        return 0;
    }

    if skills.is_empty() {
        println!("{}", p.dim("No skills found in any probed location."));
        return 0;
    }

    let rows: Vec<Vec<String>> = skills
        .iter()
        .map(|s| {
            let state = match s.state {
                atb_core::model::SkillState::Shared => "shared",
                atb_core::model::SkillState::Duplicate => "duplicate",
                atb_core::model::SkillState::Drift => "drift",
                atb_core::model::SkillState::Single => "single",
            };
            let mark = match s.state {
                atb_core::model::SkillState::Drift => p.amber("⚠"),
                atb_core::model::SkillState::Duplicate => p.amber("◐"),
                _ => p.ok("●"),
            };
            // An app can switch a skill off in its own settings without removing
            // it: the row stays, and says where it is off.
            let off = if s.disabled_in.is_empty() {
                String::new()
            } else {
                let names: Vec<&str> = s
                    .disabled_in
                    .iter()
                    .map(|id| {
                        atb_core::registry::agent(id)
                            .map(|a| a.name)
                            .unwrap_or(id.as_str())
                    })
                    .collect();
                format!(" · off in {}", names.join(", "))
            };
            vec![
                mark,
                s.name.clone(),
                format!("{state}{off}"),
                places_cell(&s.copies),
                s.copies.len().to_string(),
                s.agents.len().to_string(),
                s.copies
                    .first()
                    .map(|c| c.real_path.clone())
                    .unwrap_or_default(),
            ]
        })
        .collect();
    table(
        &rows,
        &[
            "",
            "skill",
            "state",
            "place",
            "copies",
            "agents",
            "real path",
        ],
        p,
        &[],
    );
    0
}

/// Where a skill's copies resolve, in copy order and deduped — the terminal's
/// answer to the copy stamp, so a skill reached by a dozen links stays one row.
/// A broken link resolves nowhere, so it names itself instead.
fn places_cell(copies: &[atb_core::model::SkillCopy]) -> String {
    let mut places: Vec<&str> = Vec::new();
    for copy in copies {
        let place = match copy.place {
            Some(atb_core::model::CopyPlace::Hub) => "hub",
            Some(atb_core::model::CopyPlace::Config) => "config",
            Some(atb_core::model::CopyPlace::Outside) => "outside",
            None if copy.broken => "broken",
            None => continue,
        };
        if !places.contains(&place) {
            places.push(place);
        }
    }
    places.join(", ")
}

fn cmd_doctor(json: bool, p: &Paint) -> i32 {
    // Doctor is the one scan that reads usage: unused-agent notes need it.
    let snap = scan::scan_with_usage(atb_core::usage::fetch());

    if json {
        emit_json(&serde_json::json!({
            "findings": snap.findings,
            "summary": {
                "total": snap.findings.len(),
                "blockers": snap.counters.blockers,
                "attention": snap.counters.attention,
                "notes": snap.counters.notes,
                "exit": snap.exit_code(),
            }
        }));
        return snap.exit_code();
    }

    if snap.findings.is_empty() {
        println!("{}", p.ok("● no findings"));
        return 0;
    }

    for (severity, heading) in [
        (Severity::Blocker, "Blocker"),
        (Severity::Attention, "Attention"),
        (Severity::Note, "Note"),
    ] {
        let group: Vec<_> = snap
            .findings
            .iter()
            .filter(|f| f.severity == severity)
            .collect();
        if group.is_empty() {
            continue;
        }
        println!("{}\n", p.bold(&format!("{heading}s · {}", group.len())));
        for f in group {
            println!("{} {}", severity_mark(severity, p), p.bold(&f.title));
            println!("   {}", p.dim(&f.detail));
            println!(
                "   {}",
                p.dim(&format!(
                    "{}{}",
                    f.evidence.file,
                    f.evidence.line.map(|l| format!(":{l}")).unwrap_or_default()
                ))
            );
            if let Some(label) = app_database_label(&f.evidence.file) {
                println!(
                    "   {} {}",
                    p.amber("app database"),
                    p.dim(&format!("· change this server inside {label}"))
                );
            }
            if let Some(r) = &f.remediation {
                println!("   {}", p.ok(&format!("$ {r}")));
            }
            println!();
        }
    }
    snap.exit_code()
}

/// The vendor whose database holds this file, when the evidence is an app's own
/// store rather than a config file. Such a server cannot be edited from here.
fn app_database_label(file: &str) -> Option<&'static str> {
    registry::MCP_DB_SOURCES
        .iter()
        .find(|source| {
            atb_core::platform::resolve(&source.path)
                .is_some_and(|path| path == atb_core::paths::expand(file))
        })
        .map(|source| source.label)
}

/// Poll for a daemon this run just started: a fixed delay is either longer than
/// needed or shorter than the start takes.
fn wait_for_usage() -> atb_core::model::UsageState {
    const STEP: std::time::Duration = std::time::Duration::from_millis(200);
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
    let start = std::time::Instant::now();
    loop {
        let usage = atb_core::usage::fetch();
        if usage.available || start.elapsed() >= LIMIT {
            return usage;
        }
        std::thread::sleep(STEP);
    }
}

fn cmd_usage(start_daemon: bool, json: bool, p: &Paint) -> i32 {
    if start_daemon {
        // Explicit, never a side effect of a scan.
        match std::process::Command::new("agentsview")
            .args(["serve", "--background"])
            .status()
        {
            Ok(s) if s.success() => println!("{}", p.dim("started agentsview serve --background")),
            Ok(s) => {
                eprintln!("atb: agentsview exited {}", s.code().unwrap_or(-1));
                return 3;
            }
            Err(e) => {
                eprintln!("atb: cannot run agentsview: {e}");
                return 3;
            }
        }
    }

    // The daemon answers when it is ready, not when its parent returns.
    let usage = if start_daemon {
        wait_for_usage()
    } else {
        atb_core::usage::fetch()
    };

    if json {
        emit_json(&usage);
        return if usage.available { 0 } else { 1 };
    }

    if !usage.available {
        let cause = match usage.cause {
            Some(atb_core::model::UsageCause::NotInstalled) => "Agents View is not installed.",
            Some(atb_core::model::UsageCause::DaemonNotRunning) => {
                "Agents View is installed but its daemon is not running."
            }
            Some(atb_core::model::UsageCause::TokenRejected) => "Agents View rejected the token.",
            Some(atb_core::model::UsageCause::ApiVersionNotUnderstood) => {
                "Agents View answered with an API version this build does not understand."
            }
            Some(atb_core::model::UsageCause::Timeout) => "Agents View did not answer in time.",
            None => "Usage is unavailable.",
        };
        println!("{}", p.amber(cause));
        if let Some(path) = &usage.path {
            println!("   {}", p.dim(path));
        }
        if let Some(endpoint) = &usage.endpoint {
            println!("   {}", p.dim(endpoint));
        }
        if let Some(detail) = &usage.detail {
            println!("   {}", p.dim(detail));
        }
        if matches!(
            usage.cause,
            Some(atb_core::model::UsageCause::DaemonNotRunning)
        ) {
            println!("   {}", p.ok("$ atb usage --start-daemon"));
        }
        return 1;
    }

    let rows: Vec<Vec<String>> = registry::AGENTS
        .iter()
        .filter_map(|agent| usage.by_agent.get(agent.id).map(|entry| (agent, entry)))
        .map(|(agent, entry)| {
            vec![
                agent.name.to_string(),
                entry
                    .sessions
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "—".into()),
                entry
                    .tokens
                    .map(|t| t.to_string())
                    .unwrap_or_else(|| "—".into()),
                entry
                    .cost_usd
                    .map(|c| format!("{c:.2}"))
                    .unwrap_or_else(|| "—".into()),
            ]
        })
        .collect();
    table(&rows, &["agent", "sessions", "tokens", "cost"], p, &[]);

    // Named by Agents View but not in the registry: their usage is inside the
    // fleet total, so naming them keeps the gap between rows and total honest.
    if !usage.unmapped.is_empty() {
        let listed: Vec<String> = usage
            .unmapped
            .iter()
            .map(|harness| match (harness.sessions, harness.tokens) {
                (0, Some(tokens)) => format!("{} ({} tokens)", harness.name, tokens),
                (1, _) => format!("{} (1 session)", harness.name),
                (sessions, _) => format!("{} ({sessions} sessions)", harness.name),
            })
            .collect();
        println!(
            "{}",
            p.dim(&format!(
                "not mapped to a registry row: {}",
                listed.join(", ")
            ))
        );
    }
    if let Some(detail) = usage.sessions_detail.as_deref() {
        println!(
            "{}",
            p.dim(&format!("session counts unknown: Agents View {detail}"))
        );
    }
    0
}

fn cmd_snapshot(out: Option<PathBuf>) -> i32 {
    let snap = scan::scan();
    let text = serde_json::to_string_pretty(&snap).unwrap_or_default();
    match out {
        Some(path) => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::write(&path, text) {
                Ok(_) => {
                    eprintln!("atb: wrote {}", path.display());
                    0
                }
                Err(e) => {
                    eprintln!("atb: {e}");
                    3
                }
            }
        }
        None => {
            println!("{text}");
            0
        }
    }
}

fn cmd_undo(id: Option<String>) -> i32 {
    match write::undo(id.as_deref()) {
        Ok(0) => {
            eprintln!("atb: nothing to undo");
            1
        }
        Ok(n) => {
            println!("restored {n} file(s)");
            0
        }
        Err(e) => {
            eprintln!("atb: {e}");
            3
        }
    }
}

fn cmd_journal(json: bool) -> i32 {
    let entries = write::journal();
    if json {
        emit_json(&entries);
        return 0;
    }
    if entries.is_empty() {
        println!("no writes recorded");
        return 0;
    }
    for e in entries {
        println!("{}  {}  {}", e.id, e.op, e.target);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_codes_do_not_widen_a_cell() {
        assert_eq!(width_of("\x1b[36m●\x1b[0m"), 1);
        assert_eq!(pad("\x1b[36m●\x1b[0m", 3), "\x1b[36m●\x1b[0m  ");
    }

    #[test]
    fn a_place_cell_names_every_copy_once() {
        use atb_core::model::{CopyPlace, SkillCopy};
        let copy = |place: Option<CopyPlace>, broken: bool| SkillCopy {
            dir: String::new(),
            real_path: String::new(),
            hash: String::new(),
            agents: vec![],
            owners: vec![],
            is_symlink: true,
            place,
            valid: true,
            problem: None,
            mismatch: false,
            disabled: false,
            broken,
        };
        assert_eq!(
            places_cell(&[
                copy(Some(CopyPlace::Hub), false),
                copy(Some(CopyPlace::Config), false),
                copy(Some(CopyPlace::Config), false),
            ]),
            "hub, config"
        );
        // Copy order, not a ranking: the cell follows the list.
        assert_eq!(
            places_cell(&[
                copy(Some(CopyPlace::Config), false),
                copy(Some(CopyPlace::Hub), false),
            ]),
            "config, hub"
        );
        assert_eq!(
            places_cell(&[copy(Some(CopyPlace::Outside), false)]),
            "outside"
        );
        assert_eq!(
            places_cell(&[
                copy(None, true),
                copy(None, true),
                copy(Some(CopyPlace::Hub), false),
            ]),
            "broken, hub"
        );
    }

    #[test]
    fn painted_rows_line_up_with_the_header() {
        let p = Paint { on: true };
        let rows = vec![
            vec![p.ok("●"), "Kilo".to_string(), p.amber("5 +12")],
            vec![
                p.dim("○"),
                "A much longer agent name".to_string(),
                "0".to_string(),
            ],
        ];
        let lines = render_table(&rows, &["", "agent", "skills"], &p, &[false, true]);
        let plain: Vec<String> = lines.iter().map(|line| visible(line)).collect();
        let width = plain[0].chars().count();
        assert!(
            plain.iter().all(|line| line.chars().count() == width),
            "lines differ in length: {plain:?}"
        );
        // Columns, not byte offsets: the lamp glyphs are multi-byte.
        let col = |line: &str, needle: &str| {
            line[..line.find(needle).expect("cell present")]
                .chars()
                .count()
        };
        let name = col(&plain[0], "agent");
        assert_eq!(col(&plain[1], "Kilo"), name);
        assert_eq!(col(&plain[2], "A much longer agent name"), name);
        let skills = col(&plain[0], "skills");
        assert_eq!(col(&plain[1], "5 +12"), skills);
        assert_eq!(col(&plain[2], "0"), skills);
    }
}
