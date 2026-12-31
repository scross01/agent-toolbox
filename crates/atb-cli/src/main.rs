//! `atb` — the Agent Toolbox CLI.
//!
//! The CLI is the engine, not a subset of the app: every capability has a flag
//! here, output is parseable when piped, and exit codes are the CI contract.
//!
//! Exit codes: 0 clean, 1 attention, 2 blocker — a Broken or Credentials finding
//! (from `Snapshot::exit_code`),
//! 3 the operation could not complete (usage error, write failure, a vendor
//! command that failed). A vendor CLI code returned by `--delegate` is mapped
//! to 3 because it is not an atb finding severity.

use clap::{Parser, Subcommand, ValueEnum};
use std::io::IsTerminal;
use std::path::PathBuf;

mod cmd;
mod out;
mod sarif;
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
    Scan,
    /// List detected agents
    Agents {
        #[arg(long, value_enum, default_value = "all")]
        state: StateFilter,
        /// Limit the list to one role: harness or orchestrator
        #[arg(long, value_enum)]
        role: Option<RoleFilter>,
    },
    /// Show MCP servers and the agents that define them
    Mcp {
        /// Limit the list to one agent; required with --disable, --enable or --delete
        #[arg(long, value_name = "AGENT")]
        agent: Option<String>,
        /// Disable a server: shows a diff unless --apply is passed
        #[arg(long, value_name = "NAME")]
        disable: Option<String>,
        /// Enable a server: shows a diff unless --apply is passed
        #[arg(long, value_name = "NAME")]
        enable: Option<String>,
        /// Remove a server's entry from the agent's config file
        #[arg(long, value_name = "NAME")]
        delete: Option<String>,
        /// The config file to edit, as the `file` column shows it; needed when
        /// the server is declared more than once
        #[arg(long, value_name = "PATH")]
        file: Option<String>,
        /// Write the diff: a timestamped backup is kept and `atb undo` reverts it
        #[arg(long)]
        apply: bool,
        /// Hand a delete to the vendor CLI instead of editing the file
        #[arg(long)]
        delegate: bool,
    },
    /// List model providers by normalised endpoint, and the agents configured with each
    Providers {
        /// Limit the list to one agent
        #[arg(long, value_name = "AGENT")]
        agent: Option<String>,
    },
    /// List installed skills, their copies, their drift state and where each copy resolves
    Skills {
        #[arg(long)]
        agent: Option<String>,
        /// Remove a skill file and every symlink that points at it (PATH is a copy's dir)
        #[arg(long, value_name = "PATH")]
        delete: Option<String>,
        /// Remove one symlink to a skill; the file stays (PATH is the link's dir)
        #[arg(long, value_name = "PATH")]
        unlink: Option<String>,
        /// Print one skill's SKILL.md: frontmatter, markdown and install record
        #[arg(long, value_name = "PATH")]
        show: Option<String>,
        /// Compare one skill with the upstream GitHub tree its record names (read-only)
        #[arg(long, value_name = "PATH")]
        verify: Option<String>,
        /// Compare every skill with an install record (read-only, uses the network)
        #[arg(long)]
        verify_all: bool,
        #[arg(long)]
        apply: bool,
    },
    /// List plugins each agent declares or installs
    Plugins {
        #[arg(long, value_name = "AGENT")]
        agent: Option<String>,
    },
    /// List the hooks each agent has configured
    Hooks {
        #[arg(long, value_name = "AGENT")]
        agent: Option<String>,
    },
    /// Report findings grouped by concern (exit 2 broken or credentials, 1 attention)
    Doctor {
        /// List only the findings marked ignored
        #[arg(long, conflicts_with_all = ["ignore", "unignore"])]
        ignored: bool,
        /// Mark one finding ignored (the id is in `atb doctor --json`)
        #[arg(long, value_name = "ID", conflicts_with = "unignore")]
        ignore: Option<String>,
        /// Remove one finding's ignored mark
        #[arg(long, value_name = "ID")]
        unignore: Option<String>,
        /// Emit a SARIF 2.1.0 report for CI code scanning; wins over --json
        #[arg(long)]
        sarif: bool,
    },
    /// Show Agents View usage, read from its HTTP API
    ///
    /// Exit 1 means the answer could not be read, not an atb finding.
    Usage {
        /// Explicitly start the Agents View daemon. Never done implicitly.
        #[arg(long)]
        start_daemon: bool,
    },
    /// Show or change the user's own settings (the Agents View endpoint and token)
    Config {
        /// Set the endpoint; only an http:// loopback address is accepted
        #[arg(long, value_name = "URL")]
        agentsview_url: Option<String>,
        /// Remove the endpoint override and use the daemon's own record
        #[arg(long)]
        clear: bool,
        /// Set the Agents View bearer token; `-` reads it from stdin. It is
        /// stored in a private file and never printed back
        #[arg(long, value_name = "TOKEN")]
        agentsview_token: Option<String>,
        /// Remove the stored Agents View token
        #[arg(long)]
        clear_token: bool,
    },
    /// Write the snapshot JSON (with usage) for the static UI or a script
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
    ///
    /// Exit 1 means there was nothing to undo, not an atb finding.
    Undo {
        #[arg(long)]
        id: Option<String>,
    },
    /// List the write journal
    ///
    /// Exit 1 means the journal could not be read, not an atb finding.
    Journal,
}

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
pub(crate) enum StateFilter {
    All,
    Installed,
    ConfigOnly,
    NotFound,
}

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
pub(crate) enum RoleFilter {
    Harness,
    Orchestrator,
}

fn main() {
    let cli = Cli::parse();
    if atb_core::paths::home_opt().is_none() {
        eprintln!("atb: cannot determine the home directory (HOME or USERPROFILE)");
        std::process::exit(3);
    }
    let color =
        std::io::stdout().is_terminal() && !cli.no_color && std::env::var_os("NO_COLOR").is_none();

    let paint = out::Paint { on: color };
    let code = match cli.command {
        Command::Scan => cmd::scan::run(cli.json, &paint),
        Command::Agents { state, role } => cmd::agents::run(state, role, cli.json, &paint),
        Command::Mcp {
            agent,
            disable,
            enable,
            delete,
            file,
            apply,
            delegate,
        } => cmd::mcp::run(
            cmd::mcp::Args {
                agent,
                disable,
                enable,
                delete,
                file,
                apply,
                delegate,
            },
            cli.json,
            &paint,
        ),
        Command::Skills {
            agent,
            delete,
            unlink,
            show,
            verify,
            verify_all,
            apply,
        } => cmd::skills::run(
            cmd::skills::Args {
                agent,
                delete,
                unlink,
                show,
                verify,
                verify_all,
                apply,
            },
            cli.json,
            &paint,
        ),
        Command::Plugins { agent } => cmd::plugins::run(agent, cli.json, &paint),
        Command::Hooks { agent } => cmd::hooks::run(agent, cli.json, &paint),
        Command::Providers { agent } => cmd::providers::run(agent, cli.json, &paint),
        Command::Doctor {
            ignored,
            ignore,
            unignore,
            sarif,
        } => cmd::doctor::run(ignored, ignore, unignore, sarif, cli.json, &paint),
        Command::Usage { start_daemon } => cmd::usage::run(start_daemon, cli.json, &paint),
        Command::Config {
            agentsview_url,
            clear,
            agentsview_token,
            clear_token,
        } => cmd::config::run(
            agentsview_url,
            clear,
            agentsview_token,
            clear_token,
            cli.json,
            &paint,
        ),
        Command::Snapshot { out } => cmd::misc::snapshot(out),
        Command::Serve { port, dir } => serve::run(port, dir),
        Command::Undo { id } => cmd::misc::undo(id),
        Command::Journal => cmd::misc::journal(cli.json),
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `--json` is global, so a caller can ask for both formats. `--sarif` is
    /// accepted rather than a clap conflict; `doctor::run` gives it precedence.
    #[test]
    fn doctor_accepts_sarif_alongside_json() {
        let cli = Cli::try_parse_from(["atb", "doctor", "--sarif", "--json"]).expect("parses");
        assert!(matches!(cli.command, Command::Doctor { sarif: true, .. }));
    }
}
