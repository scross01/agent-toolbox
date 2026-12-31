# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

<!-- Tauri 2 application (macOS, Linux and Windows) plus a first-class CLI binary
     built from the same Rust core. Windows support is best effort; the
     packaged desktop bundle and CLI are built for macOS, Linux and Windows. The
     UI is a system webview; the product is not a website. -->

## Stack

Tauri 2 — one Rust core compiled into the `atb` CLI and linked into the desktop
shell — with a React + TypeScript UI over Vite. Filesystem scanning, config
parsing and safe writes live in Rust, so the CLI and the app can never disagree
about what is installed. Recorded as the user's explicit choice.

## Users

Developers who run more than one AI coding agent on a single machine, on macOS,
Linux or Windows. They install harnesses casually and without a plan — a CLI from npm
here, a desktop app from a DMG there, an IDE extension after that — and lose
track of three things: which harnesses actually exist, where each one keeps its
MCP servers and skills, and whether any of it is used or merely accumulated.

They are technical. They read config files, they know what a symlink is, and
they trust evidence over summaries. They work with a terminal already open and
expect the window beside it to be quiet, fast and honest.

**Secondary audience:** the same developer in automation — asserting a machine's
agent configuration in a setup script or CI job through `atb --json`.

## Product Purpose

Agent Toolbox is a local-first inventory and management surface for the AI agents
and agent harnesses installed on a machine. It scans known CLI and desktop
harness locations, reports what is installed and where its configuration lives,
outlines each agent's MCP servers and skills, shows how much each agent is
actually used, and makes careful, reversible changes to MCP and skills
configuration — delegating to the vendor's own CLI wherever one exists.

Success means that within seconds a developer can answer *"what agents do I
have, how are they configured, and is anything wrong?"* — and can change one
thing without hand-editing five files in four formats.

## Positioning

Not another MCP server, not a skills installer, not a session browser.
Agent Toolbox is the **read-write map layer above all of them**: it knows where
every harness on this machine keeps its configuration, unifies those
heterogeneous files into one comparable model, and either edits them natively
(with diff, backup and undo) or shells out to the vendor CLI that owns them.

Agents View owns session history. Agent Toolbox owns installation and
configuration truth, and reads Agents View through its documented HTTP API —
read-only, and never its database — only to answer "how much is this agent
actually used?". See [D2](#d2--usage-comes-from-agents-views-http-api-never-its-database).

## Operating Context

- macOS, Linux and Windows. Windows is best effort: its locations are declared
  from vendor documentation, resolved only there, and never exercised by the
  test suite on a Windows host. The packaged desktop app and CLI are built for
  all three platforms; Windows remains best effort.
- The user already has many harnesses installed and will keep installing more.
  Inventory that goes stale or lies is worse than no inventory.
- Configuration formats are genuinely heterogeneous: JSON, JSONC, TOML, YAML
  frontmatter, and SQLite-backed state for desktop apps. Any unified model is a
  projection, and every projection must name its source.
- These files hold live secrets: MCP bearer tokens in `http_headers`, API keys
  in `env` blocks, OAuth state. A config viewer is therefore also a leak vector.
- Skills are shared by three mechanisms at once — a directory convention
  (`.agents/skills`), symlinks into it, and independent copies — which is
  exactly why drift exists.
- Agents View is an expected but optional companion. Its HTTP API is read-only
  input and its database is off limits, and its absence must degrade one panel,
  never the product.
- The terminal is open next to the window. Every capability the GUI offers has
  an `atb` equivalent, and every command the CLI prints is pasteable as-is.

## Capabilities and Constraints

**Scan.** Known harness locations come from a declarative registry seeded from
Agents View's 84-entry registry of agent roots, extended with each harness's
MCP and skills paths. Each location is declared as common to every platform
(`~/.claude`, `~/.agents`), shared by the Unix systems (`~/.local/state`), or
specific to one (`~/Library/Application Support`, `%APPDATA%`, `%LOCALAPPDATA%`).
`~/.config` is Unix-only unless the vendor documents `%USERPROFILE%\.config` on
Windows, which OpenCode, Amp, Kilo and Crush do. A scan resolves only the
locations that apply to the machine it runs on. Detection combines three
signals rather than one:
the binary in a known install location — `$PATH`, Homebrew's `bin`, the vendor's
own bin directory, or the platform's executable suffixes on Windows —
config-root presence, and desktop app presence (the bundle on macOS, the desktop
entry on Linux). All three are reported separately, because
a leftover `~/.cursor` is not an installation.
Executables under `~/.cmuxterm` and in cmux's own bundle
(`/Applications/cmux.app/Contents/Resources/bin`) are skipped by name: cmux puts
per-terminal wrapper scripts in the first and ships the same launch scripts in
the second, so one is never reported as an agent's binary and the real binary
further down `PATH` is used instead. The seance terminal runs as an AppImage and
puts launch-script wrappers under `/usr/share/seance/bin` inside its mount
(`/tmp/.mount_seance*/usr/share/seance/bin`); any executable under that segment
is skipped the same way, because the mount suffix changes on every run. Products their vendor has retired
stay in the registry, but a scan reports one only while configuration for it
still exists; the row is dimmed and labelled `discontinued`, so leftover state
is named without pretending the product is still current.

**Inventory.** Per agent: display name, kind (CLI / desktop / IDE extension),
version where cheaply obtainable, resolved binary path, config roots, and a
state of *installed*, *config only*, or *not found*.

**MCP.** A matrix of servers by agent over a unified shape: `command`/`args`/
`env`, `url`/`headers`, and transport, normalised from each vendor's format.
Rows are grouped by server identity — the normalised endpoint for a remote
server, or the launch command and package for a stdio server. Declared names
are per-agent labels, shown as aliases, and same-named servers with different
identities stay separate rows.
Secrets are detected and redacted by default, and the finding says which file
holds the plaintext. Most vendors declare servers in a config file; Cherry
Studio and Nod keep them in an application database, so those rows are read-only.
Nod's servers come from the PostgreSQL database of its local profile. The scan
queries that database while Nod runs and never starts it; with Nod closed, the
agent's MCP count is unknown, not zero.

**Skills.** Installed skills per agent, per-skill reach across agents, the
symlink and copy relationships between them, duplicate and drift findings,
frontmatter validity, and metadata.

**Built-in skills.** Skills a vendor ships inside its agent's own installation
(MiniMax Code's `.builtin-skills`, Codex's and Augure's `.system`, Antigravity
CLI's `builtin/skills`), listed in the skills table itself, with the agent's
mark in the built-in tint and the directory each lives in. They carry no state
and no count: the user did not install them, and an update can replace them. An
agent that has the skill both ways wears one doubled mark, the built-in copy
layered behind the installed one, and a shipped skill the agent's own settings
switch off keeps its muted mark.

**Plugins and hooks.** Per agent: the plugins its own configuration declares
or installs (package entries, marketplaces and local plugin files), and the
hooks it has configured on each event, with the file each came from. A hook
row is presence, not payload: the command is not read. Plugin and hook entries
are read-only in v1. A source that cannot be read leaves that agent's count
unknown, never zero.

**Model providers.** Which model providers each agent is configured with,
grouped by normalised endpoint — the endpoint (OpenAI/Codex style: scheme,
host, port, path prefix, operation suffix and trailing API version removed) is the provider's unique
identifier, so one provider configured in three agents is one row naming
all three. Declarations are read from each agent's own global file where it
keeps one (Codex-style `[model_providers.*]` TOML, OpenCode-style provider
maps, Vibe's `[[providers]]`, Zed's `api_url`s, Pi's `models.json`, Cherry
Studio's database, and the rest of the surveyed set in
`docs/model-providers.md`), including OAuth sign-ins and auth-store entries
whose types are read without their values. An agent whose configuration is
cloud-side, encrypted or otherwise not in a queryable local file reports
its provider count as unknown, never zero. Inline provider keys are
plaintext-credential findings, redacted everywhere, exactly like MCP
credentials.

**Usage.** Read-only, over Agents View's documented HTTP API: session count, last
used, models, tokens and cost per agent. Never opens its SQLite archive, and
never starts its daemon as a side effect. Degrades to an explanatory empty
state, naming the path and endpoint probed, when Agents View is absent.

**Writes.** Two paths, chosen per target. *Native:* dry-run diff, timestamped
backup, and an undo log, because vendors without a CLI deserve an editor too.
*Delegated:* an explicit MCP delete handed to the vendor's own
`mcp remove <name>`, with the exact command shown and output streamed, so the
vendor's own validation applies. Skills are not delegated: `npx skills`
resolves the real agent directories even under a scratch home, so it cannot
be sandboxed until it honours an explicit directory override. Adding a server
(`mcp add`) is a design question, not a shipped verb. Secrets are never
written by the app and never persisted outside the file being read. The
native path never widens permissions: the
edited file keeps its mode, the backup is `0600`, and a bare `atb undo` restores
the newest plan; a second undo restores the one before it.

**Scope.** Global (home directory) configuration only in v1. Repository-level
configs are explicitly out of scope, because they are usually committed and
shared, which changes the safety model. This covers project-specific config in a
local location too: a workspace file in a project directory, or a project entry
inside an agent's own settings. Only general agent and common shared
configuration is analysed. Cloud-stored configuration is out of scope as well:
integrations or connections that an agent supports natively and keeps on its
server have no local file, so a scan does not list, count or edit them.
Connecting and disconnecting stay in the agent's own interface.

**Model.** There is no canonical config store. Each vendor's file is the truth
and the app edits it in place. A second source of truth would create drift
instead of removing it.

**Registry.** Shipped declaratively and user-overridable:
`~/.config/agent-toolbox/registry.toml` adds a harness (`[[agents]]` with its
id, name, kind, binary names and roots) and appends MCP, skill, plugin or hook
sources (`[[mcp]]`, `[[skills]]`, `[[plugins]]`, `[[hooks]]`), so a user can add
a harness or correct a path
without waiting for a release. The file is read after the built-in tables, and a
path that does not sit under `$HOME` is refused rather than guessed.

**CLI.** `atb scan`, `atb agents`, `atb mcp`, `atb providers`, `atb skills`,
`atb plugins`, `atb hooks`, `atb doctor`, `atb usage`, `atb config` — with
`--json` and meaningful exit
codes for automation. `atb config --agentsview-url <URL>` sets the endpoint the Usage panel edits and
`--clear` removes it, `--agentsview-token` (or `-` for stdin) sets the stored token and
`--clear-token` removes it, and with no flag it prints the current view. A token is
never printed back. The
CLI is the engine, not a subset of the app. Every `atb mcp` row is marked for
editability with one of four words: `file` (writable here), `shared` (read in
from another agent's file), `read` (a file we can read but not edit) or `app`
(held in an application's own database, so it changes inside that app).
`atb doctor` repeats that `app database` note on any finding about such a
server, so a terminal user never reaches for a toggle that cannot work.

## Decisions

Two open questions were settled before any code, because both shape the core
rather than one screen. They are recorded here as binding, with the reasoning,
so later work argues with the evidence instead of re-litigating the choice.

### D1 — One severity model, owned by the core

**Decision.** A finding carries exactly one of three severities, assigned where
the finding is created in the Rust core — never by the CLI, never by the UI.
`atb doctor`, the GUI Findings list, the rail badge count and `atb --json` are
four renderings of one `Vec<Finding>` produced by one scan.

| Severity | Meaning | GUI lamp | `atb doctor` exit |
|---|---|---|---|
| `blocker` | Exposed, broken or unreadable right now. The finding's **concern** names which: `broken` (a broken skill symlink, a config that fails to parse or cannot be read) or `credentials` (a plaintext secret). | `✕ Broken` / `✕ Credentials`, seal-red | `2` |
| `attention` | Inconsistent but not dangerous: skill drift, a server whose definition diverges across agents. A disabled server is a deliberate setting, shown as a port state and never raised as a finding. | `⚠ Drift` / `◐`, amber | `1` |
| `note` | Worth stating, nothing to do: an agent detected but never used, a probed path that is absent, an encrypted source that cannot be inspected. | `○`, muted | `0` |

Exit code `3` is reserved for a scan that could not complete. That is a run
outcome, not a severity, and it is never attached to a finding.

**Concerns (amendment 2026-12-31).** A finding also carries one *concern*,
assigned in the core from its kind beside severity: `broken`, `credentials`,
`attention` or `note`. Concern splits the blocker rank for the reader without
changing rank, lamp or exit code. `atb doctor`, the Findings list, its filter
chips and the state strip group and filter by concern; the order is `Broken`,
then `Credentials`, then `Attention`, then `Note`. The counters are `broken`,
`credentials`, `attention` and `notes`; there is no `blockers` counter.

**Reasoning.** A split model lets the window read "3 findings" while `atb doctor`
exits `0` — the most corrosive failure available to a tool whose only claim is
that its evidence can be trusted. Severity is also the CLI's only
machine-readable signal to CI, so it has to live below both surfaces; deriving it
twice would guarantee the two drift the first time a check is added. Severity is
a property of the finding *kind* (secret-in-plaintext, skill-drift,
broken-symlink), never of the agent or the file it belongs to, so the same
condition grades the same way regardless of which harness it was found in.

**Consequence.** Adding a finding kind means declaring its severity and its
concern in the core, which is also where its evidence requirements and
remediation text live. The GUI
may filter findings but cannot escalate or suppress one: an active filter changes
neither the badge count nor the exit code. A filter is presentation, and `--json`
always emits the unfiltered set with a `filtered` marker when a filter applied.

**Amendment (2026-12-14).** A finding may be marked *ignored* by the user.
Ignoring is not a severity and does not remove the finding: it keeps its
severity, its row and its place in `--json`, but it is left out of the active
counters, the rail badge and the exit code. It is always reachable under the
Findings page's Ignored view, which states its count and offers one-click
un-ignore. This is the one suppression the GUI may perform, because it is
persisted user intent rather than a view filter, and the finding is never
hidden without a visible ignored count.

### D2 — Usage comes from Agents View's HTTP API, never its database

**Decision.** The Usage destination and `atb usage` read Agents View's documented
HTTP API (`/api/v1/agents`, `/api/v1/analytics/*`), through the daemon its own
CLI already knows how to find, or by shelling out to `agentsview … --json` where
a command covers the query. Agent Toolbox never opens
`~/.agentsview/sessions.db`.

**Harness names.** `usage_aliases` on the `HARNESSES` entries in
`crates/atb-core/src/registry/agents.rs` declares the labels that mean an
existing agent (`kilo-legacy` → `kilo`, `open-code-review` → `opencode`,
`augure-code` → `augure-cli`, `freebuff` → `freebuff-cli`,
`freebuff-desktop` → `freebuff`, `vscode-copilot` → `vscode`,
`cursor-ide` → `cursor`), so their sessions attach to the right row. An alias
is consulted before the registry id, because Agents View's `freebuff` is the
CLI while the registry id `freebuff` is Freebuff Desktop. That table is the
default layer: a user may declare `[[usage_aliases]]` entries in
`registry.toml`, and those are consulted first, so a wrong built-in mapping can
be corrected without a release. A harness name that matches neither an alias
nor a registry id is left unmapped rather than guessed onto an unrelated agent,
and is listed in the usage response so the gap is visible instead of silent.

**Totals.** Session counts come from `/api/v1/agents?include_one_shot=1`. The
flag is required: Agents View hides the sessions it classifies as one-shot
unless asked, and they spent tokens like any other — on this machine that was
Command Code's whole history and five of Pi's twelve sessions. Hidden, a harness
loses its row while its tokens stay in the fleet total, and every other count is
short. Output tokens and cost only appear on the usage summary, which is read
with `?from=1970-01-01` so it covers the whole archive rather than the default
30 days: `agentTotals[].outputTokens` and `cost.microdollars` per agent, and
`totals.outputTokens` for the fleet, which is used instead of summing rows
because agents can carry no token data. A daemon that lacks the usage endpoint
falls back to the older analytics summary. `last_used` comes from the newest day
an agent appears in that summary's `daily[].agentBreakdowns`, the only per-agent
activity the API exposes. An agent the summary names but `/api/v1/agents` omits
(usage that outlived its transcripts) is kept with zero sessions, so its tokens
do not sit under no row.

**Session counts.** The summary's `sessionCounts` is not used: it counts usage
records, not indexed sessions (3,573 against 1,658 indexed sessions on this
machine). `/api/v1/agents?include_one_shot=1` agrees with
`/api/v1/sessions?include_one_shot=1` per agent.

**One read.** `atb scan` is a filesystem read and never calls the daemon. The
window's snapshot uses `scan_with_usage`, so usage is fetched once and the rows,
totals and usage-dependent findings share that answer; opening the app does not
probe again. `atb doctor` uses the same scan; `atb usage` reads only usage. The
probe is bounded, so an unreachable daemon delays the first render by at most
that limit and then reports its own cause.

**Endpoint.** The daemon's runtime record is the default, but ports move: the
endpoint can be set to any loopback `http://host[:port]` in
`~/.config/agent-toolbox/config.toml` (`agentsview_url`), which takes precedence
over the record. The Usage panel edits those settings through the same core the CLI
reads — the file is TOML and stays the source of truth, so a hand edit and a GUI
save cannot disagree. An optional bearer token can be stored beside it in
`agentsview.token` (mode `0600`) for a daemon whose token is not the one in its
own config; it is write-only in every surface and never echoed back. Off-machine
and `https://` endpoints are refused rather than silently attempted, because the
probe never leaves loopback.

**Reasoning.**

- *There is a contract.* Agents View publishes its API as **additive-only**: new
  fields may appear at any time, existing fields are never renamed or removed,
  types are stable, and unknown fields are safe to ignore. Its SQLite schema
  offers no such promise.
- *The schema demonstrably churns.* The usage cache has shipped v1 through v24,
  and several generations of `usage-cache-*.db` and their lease files still sit
  in `~/.agentsview`. Pinning Agent Toolbox to those tables would turn every
  Agents View upgrade into a possible breakage in an unrelated product.
- *There is a single owner of the archive.* Agents View's documentation is
  explicit that when a writable daemon owns the archive, a client reports the
  connection error rather than opening a second handle. Opening `sessions.db`
  ourselves would break that rule against a 1.8 GB database with a live WAL
  being appended to while we read it.
- *Discovery, lifecycle and auth are already solved.* Its CLI finds the daemon
  through runtime records, and a local daemon may require a bearer token from its
  shared config. Speaking HTTP or shelling out inherits both; a direct reader
  would have to reimplement them and would then be the component that leaks the
  token.

**Rejected alternatives.** Direct SQLite reads — fastest, and it couples the
product to a private schema that is guaranteed to move. Embedding a copy of the
session browser — duplicates a tool that already exists. Parsing raw agent
transcripts to compute usage ourselves — that is Agents View's entire job.

**Degradation.** Usage is the only optional destination. If `agentsview` is not
installed, its daemon is not running, its token is rejected, or its API version
is not understood, the panel names the path and endpoint probed, shows the
verbatim error, and offers the command that fixes it. Nothing else in the
product changes state; in particular the install inventory, MCP matrix and skills
matrix never depend on Agents View answering.

**No silent daemon start.** Probing is passive: Agent Toolbox may check
`/api/ping` on a daemon it discovers, but never starts one as a side effect of
opening a page or running a scan. Starting Agents View's daemon is an explicit
action — the panel's `Start Agents View` control or `atb usage --start-daemon` —
because launching a background service is exactly the kind of side effect a
read-only view must not take on its own. This is what keeps Principle 6 true for
the one integration that could otherwise violate it.

**Token handling.** A daemon token is read from Agents View's own configuration
at call time, held in memory for that request, and never written to
Agent Toolbox state, logs, exports or the undo journal. A token the user chooses
to store from the endpoint control is the one deliberate exception: it lives in
a private `0600` file beside the config, outside `config.toml`, so the settings
write's backup and journal never copy it. No surface returns it to a client, and
clearing it deletes the file.

## Brand Commitments

Name **Agent Toolbox**; command **`atb`**. Voice is factual, specific and
unhurried: no hype, no anthropomorphising of agents, no exclamation marks. A
finding always names its evidence — file, path, line or command. Terms are the
industry's terms (harness, MCP server, skill, drift), never invented synonyms.

## Evidence on Hand

This development machine is the reference corpus, and real fixtures from it
should drive examples, screenshots and test data:

- **~9 CLI harnesses on PATH** — `claude`, `codex`, `opencode`, `kilo`, `crush`,
  `vibe` (Mistral), `pool` (Poolside), `continue`, `ollama`.
- **13 AI desktop apps** in `/Applications` — ChatGPT, Claude, Cursor, Kilo, Zed,
  Cherry Studio, Jan, Ollama, OpenWorker, Muse, Nod, Xiaomi MiMo AI (the MiMoCode
  desktop app) and ZCode — with Visual Studio Code as the editor hosting the
  Copilot, Cline and Roo Code surfaces.
- **10 MCP config files**, including `~/.claude.json` (context7, solidcraft),
  `~/.codex/config.toml` (node_repl, computer-use, context7, firecrawl,
  solidcraft), `~/.cursor/mcp.json`, `~/.agents/mcp.json`,
  `Code/User/mcp.json` for VS Code, and configs for opencode, antigravity (agy),
  copilot and kimi.
- **12 skills directories**, with a working symlink pattern
  (`.claude/skills/impeccable → ../../.agents/skills/impeccable`) and duplicated
  skill sets across `.agents`, `.zcode`, `.vibe`, `.kilocode`, `.cursor`,
  `.gemini`, `.factory` and `.agent`.
- **One live bearer token inline** in `~/.codex/config.toml` — the real-world
  case the secret detection exists for.

No benchmark, testimonial, customer, or pricing claim exists and none may be
invented. Screens and docs must use this class of data, labelled synthetic where
it is not from this machine.

## Product Principles

1. **Evidence over claims.** Every row can name the file, path or command it came
   from. No row is a summary without a source.
2. **Installed, configured and used are three different states.** Never collapse
   them, anywhere in the interface or the output.
3. **Nothing is lost.** Every write has a preview, a backup and an undo before it
   has an effect.
4. **Say what you don't know.** Unreadable, encrypted, malformed or absent
   sources are reported as such, never guessed at or silently skipped.
5. **Delegate the verbs, own the map.** Installing, updating and removing belong
   to vendor tools. Knowing where everything is and how it differs belongs here.
6. **Read-only by default for anything irreversible or remote.**

## Accessibility & Inclusion

Keyboard-complete: every route, table, row and action reachable without a
pointer, with visible focus and a documented shortcut set. Tables navigable by
row with `j`/`k` and openable with `Enter`. Status is never carried by colour
alone — every lamp has an icon and a word. AA contrast in both themes, including
muted table text. Reduced-motion is respected by default rather than offered as
an option. Dense text stays at 12px minimum with 18px line height, and the
interface remains usable at 200% zoom.
