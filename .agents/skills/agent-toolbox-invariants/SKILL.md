---
name: agent-toolbox-invariants
description: "Use when implementing or changing Agent Toolbox (the `atb` CLI and Tauri desktop app): the scanner, agent registry, MCP matrix, skills matrix, severity findings, config writes, or the Agents View usage panel. Encodes the project's binding invariants from PRODUCT.md decisions D1/D2 and the DESIGN.md vocabulary, so new code cannot quietly reopen a settled decision, leak a secret, or write a config file it does not own."
metadata:
  version: 0.2.0
---

# Agent Toolbox invariants

Operating constraints for anyone — human or agent — writing code in this repository.

## Read first

- `PRODUCT.md` — what this is, and the two binding decisions **D1** (one severity
  model in the core) and **D2** (Usage comes from Agents View's HTTP API, never its
  database).
- `DESIGN.md` — the vocabulary: five lamps, three severities, four port states.

Both are binding, not descriptive. If a change requires one of them to be false,
stop and ask. Never edit a decision to make code fit.

## Non-negotiables

### 1. Severity is assigned in the core, exactly once

- Three values only: `blocker`, `attention`, `note`. A finding's severity is a
  property of its **kind**, never of the agent or the file it was found in.
- A finding also carries one **concern**, assigned beside severity from the same
  kind: `broken`, `credentials`, `attention`, `note`. `broken` and `credentials`
  are both `blocker` severity and exit `2`. Group and filter by concern; never
  derive it in a shell.
- Assigned where the finding is constructed in Rust. The CLI, the Tauri commands
  and React may read it; none may set, escalate or suppress it.
- Filters are presentation. A filter never changes the rail badge, the StateStrip
  counters, the Findings total, or an exit code.
- Exit codes: `0` clean, `1` attention, `2` blocker (a `broken` or `credentials`
  concern), `3` scan could not complete. `3` is a run outcome and is never
  attached to a finding.
- `--json` emits the **unfiltered** set the exit code was computed from, plus
  `"filtered": true` when a human-facing view was narrowed.
- Verify with two tests: adding a `blocker` to a fixture exits `2`; applying a
  filter leaves both the JSON set and the exit code unchanged.

### 2. Never open the Agents View database

- Use its HTTP API (`/api/ping`, `/api/v1/agents?include_one_shot=1`,
  `/api/v1/usage/summary`, with `/api/v1/analytics/summary` as the older
  fallback) or `agentsview … --json`. Never `~/.agentsview/sessions.db`.
- Keep the reason in view while coding: a large live WAL-backed database, a
  writable daemon that already owns it, and an internal schema with no
  compatibility promise (the on-disk usage cache has revised its schema
  repeatedly).
- Probing is passive: `/api/ping` only. Starting its daemon is an explicit user
  action (`--start-daemon`, or the panel's `Start Agents View`) — never on scan,
  never on page load, never to make a panel look complete.
- Read its `auth_token` at call time into memory, use it for that request, drop it.
  It must not reach app state, logs, exports, error reports or the undo journal.
- Four causes, four messages (the `UsageCause` enum): not installed / daemon not
  running / token rejected / API version not understood. Never collapse them
  into one.

### 3. Unknown is not zero

Render `—` and "unknown", never `0`. This applies to Usage counts, unreadable
configs, and any agent whose sources could not be parsed. A vendor config that
cannot be parsed or read is a `Broken` finding (`ConfigUnparseable`,
`ConfigUnreadable`, `ConfigUnrecognised`) with a path and an error — never an
empty server list. The user's own `registry.toml` overlay is the exception:
`RegistryUnparseable` / `RegistryEntryRefused` are `attention`, because the
built-in tables still stand. An encrypted or opaque store is kept unknown with a
probe naming it; it is never opened, never given a zero count, and (unlike a
malformed plaintext file) raises no parse finding.

### 4. The vendor's file is the only truth

No canonical store, no shadow registry, no cached "source of truth" for MCP
config. Read the file; edit the file. If you find yourself adding a cache that can
disagree with disk, delete it instead of reconciling it.

### 5. Secrets are never persisted

- Detect them: bearer tokens in `http_headers`, keys in `env`, `Authorization`
  values, anything key-shaped with entropy.
- Redact by default. Reveal only on explicit user action, and never in exports,
  logs, screenshots, telemetry or the undo journal.
- Never write a secret value anywhere — not the undo journal, not a diff's "after"
  state if that state can be exported, not an error message.
- Verify by serialising every finding and summary to JSON in a test and asserting
  the fixture's token substring appears nowhere in the output.

### 6. Every write is reversible and previewed

Fixed order, no exceptions — including "just disabling one server":
**dry-run diff → timestamped backup → write → undo entry.**

- Prefer delegation when a vendor CLI owns the verb (see the table below).
- Native editing is correct only where no vendor CLI exists — and then it must
  preserve the file's shape.

### 7. Native edits preserve the file

- TOML: use `toml_edit` (format-preserving). Never round-trip `serde` into a
  whole-file rewrite.
- JSON / JSONC: preserve comments and key order. If preservation is not possible,
  show the full-file diff and say so in the DiffSheet rather than rewriting quietly.
- Write atomically: temp file in the same directory, then rename. Never
  truncate-then-write.
- Never write *through* a symlink into a shared copy. Resolve it, show the real
  path in the DiffSheet, and target it deliberately.

### 8. Scope is global, and the refusal is explicit

v1 targets `$HOME` only. Repo-level `.mcp.json` and committed `.claude/skills` are
out of scope. Refuse with a message that names the path — do not silently ignore it
and do not silently edit it.

## Delegation table

Prefer the vendor. The registry's `vendor_mcp_cli` field (read via
`registry::vendor_mcp_cli(id)`) names the binary that owns an MCP verb when one
exists. Confirm each command against `<tool> --help` when you wire it: this table
is a hypothesis until then, and a wrong command is worse than no delegation.

| Verb | Owner | Notes |
|---|---|---|
| skills install / update / remove / check / list | `npx skills` | `-g` global, `-a <agent>`, `--copy` to avoid symlinks, `--json` where supported |
| MCP add / remove / list for Claude Code | its `mcp` subcommand | verify flags before wiring |
| MCP add / remove / list for Codex | its `mcp` subcommand | TOML-backed; verify flags |
| MCP for an agent with no CLI | Agent Toolbox native edit | diff + backup + undo, format-preserving |
| session usage | Agents View HTTP API | read-only, passive probe |

Show the exact command before running it, stream its output, keep stderr verbatim
on failure, and never rewrite a delegated command's exit code.

## Architecture guardrails

- The Rust core owns discovery, parsing, normalisation and writes. The CLI and the
  Tauri commands are both thin callers. If the UI needs a fact, the core must
  already produce it.
- React never parses a config file, never expands `~`, never touches the
  filesystem. It receives normalised rows plus provenance.
- Every row carries provenance: absolute path, plus line where a line exists. A row
  that cannot name its source is a bug.
- Detection is three independent signals — binary on `PATH`, config root present,
  app bundle present — reported separately, with state `installed` /
  `config only` / `not found`. A leftover `~/.cursor` is not an installation.

## Traps that will bite

- **Case-insensitive APFS.** macOS is case-insensitive by default, so keying
  duplicate or drift detection on a raw path string produces false "different file"
  results. Normalise and resolve before comparing.
- **Symlink farms are healthy.** `.claude/skills/x → ../../.agents/skills/x` is the
  normal sharing mechanism. Same content *and* same real path means shared, not
  duplicated. Only distinct real paths are duplicates.
- **`npx skills` agent ids ≠ our agent ids.** Keep an explicit mapping
  (`claude-code`, `codex`, `cursor`, …) in the registry; never derive one from the
  other.
- **JSONC comments.** Stripping a user's comments from `opencode.json` is data
  loss, not normalisation.
- **Unreadable ≠ absent.** Permission-denied, encrypted (Cursor/Trae state) and
  malformed files are findings with evidence, not empty results.
- **Don't test against `$HOME`.** Tests read a fixture corpus; they never scan the
  developer's real machine.
- **Never install skills globally while developing this.** It mutates the very
  inventory the product reports and corrupts the baseline recorded in
  `PRODUCT.md → Evidence on Hand`. Project-scoped `.agents/skills` only.

## Vocabulary you must not invent

- Five lamps, four port states, three severities, four concerns. A sixth state
  means changing `DESIGN.md` first.
- `●` is not a severity — it is the healthy state, on rows with no finding.
- No per-vendor colour. Agent identity is name + glyph + position.
- Primary action is ink-filled; there is no accent-blue button in this product.
- Status is never colour-only: a glyph plus a word in the group header or
  `aria-label`.

## Definition of done

- [ ] `cargo clippy` and the Rust tests pass; the UI typechecks.
- [ ] Every new finding kind declares: severity, evidence requirements, remediation
      text, and a test.
- [ ] Every new write path has a dry-run test, a backup assertion and an undo
      assertion.
- [ ] No new path where a secret can reach serialised output.
- [ ] New UI states exist for: empty, scanning, unreadable, redacted, and
      failure-with-retry.
- [ ] `PRODUCT.md` and `DESIGN.md` still describe what the code does. If not, stop
      and ask.
