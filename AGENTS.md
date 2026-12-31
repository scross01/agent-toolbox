# AGENTS.md

Working notes for coding agents in this repository. They summarise where things
live and what must not break; `PRODUCT.md`, `DESIGN.md` and the invariants skill
below are the authority when this file and they disagree.

## Layout

| Path | What it is |
|---|---|
| `crates/atb-core` | The engine: registry, detection, config parsing, MCP and skills models, findings, writes. Every fact the product shows is produced here. |
| `crates/atb-cli` | Package `atb-cli`, binary `atb`. A thin caller of the core; every GUI capability has a flag here. |
| `src-tauri` | Tauri 2 shell package `atb-desktop`. Its `#[tauri::command]`s are thin callers of the core. |
| `ui` | React + TypeScript + Vite. Renders core output; it never reads files or parses configs. |

`Cargo.toml` at the root is a workspace of all three Rust crates.

## Read before changing behaviour

- `PRODUCT.md` — the product, and two binding decisions: **D1** (one severity
  model, assigned in the core) and **D2** (usage from Agents View's HTTP API,
  never its database).
- `DESIGN.md` — the vocabulary: five lamps, four port states, three severities,
  the palette, the layout shell, the copy rules.
- `.agents/skills/agent-toolbox-invariants/SKILL.md` — the operational form of
  both, with the traps that have already bitten (APFS case-insensitivity,
  healthy symlink farms, JSONC comments, `npx skills` ids).

If a change needs a decision to be false, stop and ask. Never edit a decision to
make code fit.

## Commands

```sh
cargo build                                   # workspace, debug
cargo test --workspace                        # core and CLI tests
cargo clippy --workspace --all-targets
cargo run -p atb-cli -- skills                # CLI args go after --
npm --prefix ui install                      # once, before the UI build
npm --prefix ui run build                     # tsc --noEmit + vite build
npm run desktop:build -- --bundles app        # Tauri CLI: bundled .app
```

`pre-commit install` once, to run the same gates (fmt, clippy, UI lint, UI typecheck, UI tests) before each commit.

On Linux, Homebrew's `pkg-config` (a dependency of brew's `rust`) sees only
Homebrew's prefix, so the workspace build stops in `gdk-sys`; export
`PKG_CONFIG_PATH=/usr/lib/x86_64-linux-gnu/pkgconfig:/usr/share/pkgconfig` before
any `cargo` command there. The other Linux prerequisites are in `CONTRIBUTING.md`.

The Tauri CLI is a dev dependency of the root `package.json` (`npm install`,
then `npm run desktop:dev` or `desktop:build`). Both desktop paths are in
`CONTRIBUTING.md`; a cargo-only release build needs `--features custom-protocol`, or
the binary points at the dev URL and renders blank.

`cargo fmt --check` and `cargo clippy` both run clean; keep them that way rather
than reformatting unrelated files.

## Do not lose hand-written content

The `plans/` directory is hand-written and is not in git. It holds active
plans, spikes and the `README.md` index with run history and notes. Treat
those files as irreplaceable.

- Read a file before you change it. Never replace a file you have not read.
- Use an exact-match edit (`str_replace`) for edits to existing files. Use a
  full-file write only for a new file, or when the user asks to replace the
  file.
- Before any full replacement of a hand-written file, copy it to a
  timestamped backup (for example `README.md.bak-2026-12-19`) and tell the
  user the backup path.
- `plans` is in `.gitignore` and is a symlink to a sync folder. Be careful:
  writing through the symlink changes the real file outside the repository.
  Check the link target before edits under `plans/`.
- When you rebuild an index or summary, keep all existing history and notes.
  Add new items; do not drop old ones.

## Non-negotiables

The invariants skill has the full list and the reasoning. The short version:

- **The core owns the facts.** CLI and Tauri commands stay thin; React gets
  normalised rows plus provenance and never expands `~` or touches the
  filesystem.
- **Every row names its source** — absolute path, plus a line where one exists.
- **Severity is assigned once, in the core,** as a property of the finding kind.
  Its concern (`broken`, `credentials`, `attention`, `note`) is assigned beside
  it from the same kind. The CLI and UI may read both, never set, escalate or
  suppress them. Filters are presentation: they must not change the rail badge,
  counters, or exit codes (`0` clean, `1` attention, `2` broken or credentials,
  `3` scan incomplete).
- **Agents View is HTTP only.** `/api/v1/agents` and `/api/v1/analytics/*`, or
  `agentsview … --json`; never `~/.agentsview/sessions.db`. Probing is passive
  (`/api/ping`); starting its daemon is an explicit user action.
- **Secrets are detected, redacted by default, and never persisted** — not in
  app state, logs, exports, error reports or the undo journal.
- **Every write is previewed and reversible:** dry-run diff → timestamped backup
  → atomic write → undo entry. Preserve the file's format (`toml_edit` for TOML,
  comments and key order for JSONC) and never write through a symlink.
- **Scope is `$HOME`.** Repository-level configs are out of scope; refuse by
  naming the path.
- **Unknown is `—`, never `0`.** Unreadable, encrypted and malformed sources are
  findings with evidence, not empty results.

## Tests

- Tests are `#[cfg(test)]` modules beside the code they cover. Three
  integration tests pin the contracts between the core, the CLI and the
  interface:
  - `crates/atb-core/tests/snapshot_contract.rs` pins the snapshot JSON handed
    to `ui/src/snapshot.fixture.json`, so a field renamed in the Rust model or in
    `ui/src/types.ts` fails a test. Regenerate it with
    `UPDATE_FIXTURE=1 cargo test -p atb-core --test snapshot_contract` after an
    intended model change.
  - `crates/atb-core/tests/vocabulary.rs` pins the vocabulary JSON handed to
    `ui/src/vocabulary.fixture.json`; regenerate it with
    `UPDATE_FIXTURE=1 cargo test -p atb-core --test vocabulary`.
  - `crates/atb-cli/tests/cli.rs` runs the real binary against a scratch home
    (no fixture to regenerate).
- Keep them hermetic: no test scans `$HOME`, reads the developer's real agent
  configs, or writes outside a scratch directory. A test that needs a whole scan
  calls `scan::scan_in(&home)` (test builds only): every path helper resolves
  against that directory through `paths::home`, and the registry table is built
  from the same home, so the developer's files are unreachable. Never install
  skills globally while working here — it changes the inventory the product
  reports.
- New finding kind ⇒ severity, concern, evidence, remediation text and a test. New write
  path ⇒ dry-run, backup and undo assertions. New UI state ⇒ empty, scanning,
  unreadable, redacted, failure-with-retry.
- The demo fixture in `ui/src/` is typed against `Skill`/`Agent`, so
  `npm --prefix ui run build` fails if it drifts from the core model; keep it
  compiling rather than casting around it.

## Dependency notes

- `atb-core` links the synchronous `postgres` client for Nod's local profile,
  which pulls `tokio` into both shipped binaries. `cargo tree -p atb-core -i tokio`
  shows it comes only through postgres. If binary size ever matters, put both
  Nod consumers behind one default-on `nod` feature rather than gating one.
- The scheduled audit workflow (`.github/workflows/audit.yml`) runs
  `cargo-deny check advisories` and `npm audit`; an accepted advisory is listed
  in `deny.toml` with a reason.
