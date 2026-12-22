# Contributing to Agent Toolbox

Read `AGENTS.md`, `PRODUCT.md` (decisions D1 and D2), and `DESIGN.md` before you
change behaviour. They are binding: the core owns every fact, severity is
assigned once in the core, and Agents View is read over HTTP only.

## Checks

Run the smallest check that covers your change. For the fast inner loop, test
only the crates you touched - `cargo test -p atb-core -p atb-cli` does not build
the Tauri desktop shell, and `cargo test -p atb-desktop` does. Run
`cargo test --workspace` before committing. Before committing, the
pre-commit gates are:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm --prefix ui run lint
npm --prefix ui run typecheck
npm --prefix ui test
```

On Linux with Homebrew's Rust, export
`PKG_CONFIG_PATH=/usr/lib/x86_64-linux-gnu/pkgconfig:/usr/share/pkgconfig`
before any Cargo command.

## Third-party notices

`THIRD_PARTY_NOTICES.md` is generated, not edited by hand. When `Cargo.lock` or
`ui/package-lock.json` changes, run

```sh
node scripts/third-party-notices.mjs
```

and commit the regenerated file. `node scripts/third-party-notices.mjs --check`
fails when the committed file is stale; the pre-commit hook runs it.

The manual UI and CLI interaction checks are in
[`docs/interaction-checks.md`](docs/interaction-checks.md).

## Adding or changing an agent

1. Research the vendor's own user-level documentation first. Do not guess a
   path. Record the source URL and the date you checked it.
2. Add or update the row in `crates/atb-core/src/registry/agents.rs`, then add
   the sources you verified in `mcp_sources.rs`, `skill_sources.rs`,
   `provider_sources.rs`, `plugin_sources.rs` and `hook_sources.rs`. A source
   must sit under a root its owning agent declares.
3. Add the UI brand mark and tests required by the
   `agent-toolbox-add-agent` skill.
4. Update the reference docs (`docs/mcps.md`, `docs/skills.md`,
   `docs/model-providers.md`, `docs/plugins-hooks.md`).
5. Update `docs/compatibility.md` in the same change. Its bounded table must
   list every built-in ID once, with evidence; `cargo test -p atb-core --test
   compatibility` fails when a row is missing, duplicated, extra or malformed.

Do not edit `PRODUCT.md` or `DESIGN.md` decisions to fit code. If a change needs
one to be false, stop and ask.
