---
name: agent-toolbox-add-agent
description: "Use when adding a new agent harness (a vendor product such as Raycast, Cursor or Zed) to Agent Toolbox's scan: the declarative registry row, MCP, skills, model providers, plugins and hooks, the UI brand mark, the local reference docs, and the tests. Covers how to research the vendor's own documentation first, and how to classify a surface as readable configuration versus an encrypted app store that must never be opened."
metadata:
  version: 0.1.0
---

# Adding an agent harness

One new agent is a single registry row plus zero or more *sources* that name it
as an owner, a UI mark, a docs row and tests. The core owns every fact; the CLI,
the Tauri commands and React only read them.

Read before starting:

- `AGENTS.md` and the `agent-toolbox-invariants` skill. They are binding.
- `PRODUCT.md` (decisions D1/D2) and `DESIGN.md` (the vocabulary).
- An existing plan for a recently added agent, in `plans/` or `plans/completed/`.

## 0. The shape you are adding to

- `crates/atb-core/src/registry/agents.rs` — `HARNESSES: &[Harness]`, one row
  per product: identity, detection signals, agent-scoped metadata
  (`discontinued`, `desktop_roots`, `vendor_mcp_cli`, `usage_aliases`) and the
  sources that harness owns exclusively (`mcp_owned`, `skill_owned`,
  `provider_owned`, `plugin_owned`, `hook_owned`).
- `crates/atb-core/src/registry/shared_sources.rs` — `SHARED_MCP`,
  `SHARED_SKILLS`, `SHARED_PROVIDERS`, `SHARED_PLUGINS`, `SHARED_HOOKS`: rows
  with no single owner (empty or multiple `owners`).
- `crates/atb-core/src/registry/mcp_sources.rs` — `MCP_DB_SOURCES`,
  `MCP_BUNDLE_SOURCES`, `OPAQUE_MCP_SOURCES`, `MCP_GATES`.
- `crates/atb-core/src/registry/skill_sources.rs` — `BUILTIN_SKILL_SOURCES`,
  `SKILL_TOGGLE_SOURCES`, `CATALOG_SKILL_SOURCES`.
- `crates/atb-core/src/registry/provider_sources.rs` — `ProviderFormat`
  (`is_db()`), `ProviderSource`, `queryable()`.
- `crates/atb-core/src/registry.rs` and `registry/overlay.rs` —
  `SHARED_READERS`, `USAGE_PROVIDER_ROWS`, assembly of the merged tables from
  `HARNESSES` + `shared_sources.rs`, and the registry consistency tests.
- `ui/src/agent-mark.tsx` (`BRAND_FOR_AGENT`) and `ui/src/agent-marks.ts`
  (`BRAND_PATHS`) — the mark every agent must have.
- `docs/mcps.md`, `docs/skills.md`, `docs/model-providers.md`,
  `docs/plugins-hooks.md` — the local reference docs.

A source's `owners`/`agent` field must name an id in `HARNESSES`; a registry test
fails otherwise. A path read by several products is declared **once** and the
others go in `SHARED_READERS`.

The shells are thin: a new agent is registry data plus, at most, a reader. No
per-agent code belongs in `src-tauri` or `crates/atb-cli`.

## 1. Research the vendor first

Do not write a path from memory or from a blog post. Use the vendor's own
manual/developer docs, and record the URL and the date you read them.

For every surface below, establish:

1. **The user-level (home) path**, not a project path. Project config is out of
   scope; if the vendor documents only a project path, say so.
2. **The format and the key**: JSON / JSONC / TOML / YAML, and the top-level key
   that holds the entries.
3. **What the file holds**: MCP servers, skills, model providers, plugins,
   hooks, or something else.
4. **Whether it is plaintext or an app store.** If it is a database, is it
   encrypted? If it is a credential, is it a Keychain/secret store?
5. **Platforms**: macOS, Windows, Linux, and whether `XDG_*` is honoured.
6. **Dynamic locations**: folders the user adds in the app's settings. Find
   where that setting is stored before promising to read it.

Classify each surface and write the classification down:

| Classification | What to do |
|---|---|
| Plaintext config file | Declare a source and read it |
| Unencrypted app database | Read-only source (`MCP_DB_SOURCES`), never write |
| Encrypted database, Keychain, token store | **Never read.** Record it as opaque so the count is unknown, and document it; no finding. Omitting the surface entirely makes the UI say zero, which is a lie about a store that exists |
| Project-only | Out of scope; document |
| None documented | No source; the count stays unknown, never zero |

Never open an encrypted store to "check". An app's live database is not a
configuration file, and a key belongs to the user.

If a user-added folder list lives in an encrypted settings database, it cannot be
discovered on disk. The supported dynamic path is the registry overlay,
`~/.config/agent-toolbox/registry.toml` (`[[skills]]`, `[[mcp]]`, …), which is
re-read on every scan; document that instead of guessing the setting's file.

For **every** surface in this skill (MCP, skills, providers, plugins, hooks,
usage), the plan or PR must say either the source you add or one line why there
is none. An omitted section reads as an oversight, not a decision.

## 2. The harness entry

Append to `HARNESSES` in `crates/atb-core/src/registry/agents.rs`:

```rust
Harness {
    id: "vendor",              // lowercase; the id every source and the UI use
    name: "Vendor Product",    // display name
    kind: AgentKind::Desktop,   // Cli | Desktop | IdeExtension
    bins: &["vendor"],         // PATH names, or ~/… paths the vendor installs to
    roots: &[common(".vendor")],// config dirs, with platform helpers
    app: "Vendor",             // macOS bundle name without .app, or ""
    linux_app: "",             // verified Linux desktop-entry Name=, or ""
    discontinued: false,       // true only for a vendor-retired product
    desktop_roots: &[],        // desktop data roots that prove install / hold data
    vendor_mcp_cli: None,      // Some("cli") only for a real `mcp` subcommand
    usage_aliases: &[],        // Agents View label pairs targeting this id
    mcp_owned: &[],            // sources this harness owns exclusively
    skill_owned: &[],
    provider_owned: &[],
    plugin_owned: &[],
    hook_owned: &[],
},
```

- Use `common`, `macos`, `linux`, `windows` from `crate::platform` for every
  root. A path that exists everywhere is `common`, even if that looks odd on one
  OS: Raycast's `~/.config/raycast` is the same on macOS and Windows.
- `roots` are configuration directories, not "every folder the app has". Do not
  add a support directory just because the app writes there.
- Detection is three independent signals (binary, config root, app bundle) and
  is reported per surface; an empty `bins` is normal for a launcher.
- A discontinued product keeps its row with `discontinued: true`, so it is only
  reported while configuration exists.
- `vendor_mcp_cli` only when the vendor has a real `mcp` subcommand to delegate
  to; verify the flags against `--help` before wiring it.
- `desktop_roots` lists a desktop app's data roots when they prove an install or
  hold readable data. Add them only for what you read or detect; an encrypted
  support directory is not a root.
- `usage_aliases` holds only the pairs whose target is this id; add an alias
  only when Agents View is known to name this product differently, because a
  guessed alias misattributes another agent's sessions. `USAGE_PROVIDER_ROWS`
  in `registry.rs` is separate and covers one provider reading several rows.
  A registry test holds every alias to a real id, and a second test pins
  intentional shadowing of a registry id.

## 3. MCP

In the harness's `mcp_owned` slice in `agents.rs`, declare each readable MCP
file it owns exclusively:

```rust
McpSource {
    path: common("~/.vendor/mcp.json"),
    format: McpFormat::Json,     // Json | Jsonc | Toml | Yaml | YamlList
    key: "mcpServers",           // empty for a bare map; dotted for nesting
    owners: &["vendor"],
    label: "Vendor",
},
```

- A vendor database goes in `MCP_DB_SOURCES`; a server bundled with an app in
  `MCP_BUNDLE_SOURCES`. Both are read-only.
- A file with empty or multiple `owners` goes in `SHARED_MCP` in
  `shared_sources.rs`, not on one harness. A file another product only reads
  adds the reader to `SHARED_READERS` for the declared path, with a comment
  saying why.
- Only JSON/JSONC/TOML shapes the writer supports are writable; YAML stays
  read-only (`McpFormat::writable_under`). Do not promise an edit the editor
  would refuse.
- An encrypted store is a documented limitation, not a probe: but do not just
  omit it. `OPAQUE_MCP_SOURCES` in the same file records an MCP store the scan
  cannot read, so the agent's MCP count reads `—` (unknown, never zero) and a
  probe names the store without opening it. `model_providers` already reads
  unknown when an agent has no provider source at all; the other Option counts
  (plugins, hooks) only go unknown when a declared source fails.
- The UI must state unknown, not none: a `None` count renders as `—` with an
  "unknown" explanation, and the agent panel must not say "None configured"
  when the store is opaque.

## 4. Skills

In the harness's `skill_owned` slice in `agents.rs`:

```rust
SkillSource {
    path: common("~/.vendor/skills"),
    owners: &["vendor"],
    label: "Vendor",
},
```

- A shared skills directory goes in `SHARED_SKILLS` in `shared_sources.rs`.
- Add the vendor to `SHARED_READERS` for every other skills directory it reads
  (the shared hub, `~/.claude/skills`, `~/.config/agents/skills`, …). Being a
  reader is a fact even when the vendor owns no directory.
- A vendor's shipped library goes in `BUILTIN_SKILL_SOURCES` (reported apart,
  never counted as installed).
- A category-folder library (not one directory per skill) goes in
  `CATALOG_SKILL_SOURCES`; a flat source must stay flat or a skill's own
  `references/` gets counted as installed.
- An off-switch in a settings file is a `SKILL_TOGGLE_SOURCES` entry with its
  format; unknown settings are findings, not silence.
- Skills are scanned for plaintext credentials: a source that reads `SKILL.md`
  inherits that, so a new skill source needs no extra code but its test should
  prove no value is serialized.

## 5. Model providers

In the harness's `provider_owned` slice in `agents.rs`, add the source and, if
the shape is new, a `ProviderFormat` variant in `provider_sources.rs`:

```rust
ProviderSource {
    path: common("~/.vendor/providers.yaml"),
    format: ProviderFormat::VendorYaml,
    agent: "vendor",
    auth_path: None,   // a credential store beside it, read for presence only
    label: "Vendor",
},
```

Then:

1. Register a `TEXT_READERS` row and adapter in
   `crates/atb-core/src/providers/mod.rs` (or add the database variant to
   `ProviderFormat::is_db()`); no shared dispatch match is edited.
2. Write the reader in `crates/atb-core/src/providers/readers/` (one file per
   reading style), returning `Vec<Raw>`.
3. Map the vendor's fields to `ProviderDeclaration`: `name`, `endpoint`
   (normalised later), `auth: ProviderAuth`, `auth_ref` (an env-var *name* is
   not a secret), `active`, `configured`, `redacted`, `snippet`.
4. A literal credential goes in `Raw.inline_secret` and its field label in
   `redacted`; the pipeline then raises the one secret finding. A value that is
   a reference (`${VAR}`, `$VAR`, `{env:VAR}`, `env:VAR`, `<…>`, empty) is not a
   credential and stays visible. Never put a literal in `snippet`; cut the
   snippet from text where every literal you hold is already replaced
   (`safe_raw.replace(value, REDACTED)`), because key-name redaction cannot see
   an `alias: <key>` line.
5. `auth_path` is presence-and-type only: never read an auth store's values.
6. Add a row/section to `docs/model-providers.md` and update its
   `Queryable agents (N)` heading.

## 6. Plugins and hooks

In the harness's `plugin_owned` / `hook_owned` slices in `agents.rs`, declare
the path, the vendor's format enum, the keys, and the owners (shared rows go in
`SHARED_PLUGINS` / `SHARED_HOOKS` in `shared_sources.rs`). These readers are
read-only. A directory format names its manifest and ignored children. Unknown
shapes produce a `ConfigUnrecognised` finding with a target, never an empty
success.

## 7. The mark (icon)

Two files, both required:

- `ui/src/agent-marks.ts` → `BRAND_PATHS`, one 24×24 monochrome entry with
  **every** path of a multi-path logo.
- `ui/src/agent-mark.tsx` → `BRAND_FOR_AGENT`, `vendor: "markname"`.

How to obtain the path, in order of preference:

1. The vendor's own monochrome mark (developer/press assets), with its license.
2. Simple Icons (CC0), e.g. `https://cdn.simpleicons.org/<slug>`; take the
   `d` attribute, not the colour.
3. LobeHub icons (CC0-style), the other source this table was generated from.
4. The vendor favicon glyph, reduced to one colour.
5. Author a mark from the product's branding, and say so in the comment.

Only use a mark that belongs to that product: "amp" is an amplifier in Simple
Icons, so it gets a generated mark instead of a borrowed logo. Never tint a
mark per vendor; identity is name + glyph + position.

A registry test reads both files as text and fails when an agent has no mark or
the mark name is not declared. Keep the map formatting parseable (one entry per
line, `key: "value",`).

The demo snapshot (`ui/src/demo.ts`) is sample data typed against the model:
add the agent there only when the demo should show it, and fix whatever type
errors the build reports rather than casting.

## 8. The local reference docs

Update every one that has a table for the surface:

- `docs/mcps.md` — the "MCP, agent by agent" row, the shared-reader table, and
  "Where discovery diverges" for anything unreadable.
- `docs/skills.md` — the shared-reader table and the agent row.
- `docs/model-providers.md` — the agent section and the count in its heading.
- `docs/plugins-hooks.md` — the plugin and hook rows.

Each row states the documented path(s), what the scan reads, the status
(`match`, `missing`, `partial`, `unverified`, `none documented`, `out of scope`),
and the vendor docs link. Keep the table's existing order and columns. Record
encrypted/opaque stores as limitations in the vendor's voice, never as zero.
Never paste a credential value; a path and a credential type only.

`PRODUCT.md` changes only if a decision or a stated count changes.

## 9. Tests

- The registry's own consistency tests cover the new row's mark, roots, owner
  ids and shared-reader paths automatically. Add one assertion beside the
  existing shared-reader assertions when a new reader is added.
- Add a scratch-home test (never `$HOME`): build the vendor's files under
  `paths::with_home` and assert the normalized rows. Follow
  `a_builtin_source_reports_its_skills_without_a_copy` in
  `crates/atb-core/src/skills/tests.rs` or the provider reader tests in
  `crates/atb-core/src/providers/tests.rs`.
- A whole scan is the strongest single check: `crate::scan::scan_in(&home)`
  (test builds, `crates/atb-core/src/scan.rs`) proves the agent appears as a
  source owner, as a shared reader, and that no secret reaches the serialized
  snapshot, all in one test. Assert on the snapshot, not on internals.
- Serializable-output test: serialize the readout and assert the fixture token
  substring appears nowhere.
- A registry/model change that reaches the UI fixture needs
  `UPDATE_FIXTURE=1 cargo test -p atb-core --test snapshot_contract`, and the
  diff must contain only the intended fields. Regenerate, never hand-edit.
- If the change alters the wire model (a new field or enum variant on
  `Finding`, `Selection`, a row, …), mirror it in `ui/src/types.ts`, regenerate
  the fixture, and update `ui/src/contract.test.ts` when a key changed.

Verify:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --check
npm --prefix ui run build
npm --prefix ui test
npm --prefix ui run lint
cargo test -p atb-core --test snapshot_contract
```

## 10. Checklist

- [ ] Vendor docs read; URL and date recorded; every surface classified
- [ ] `Harness` entry with platform-correct roots, app bundle, metadata and no invented bin
- [ ] MCP sources / shared readers, or a documented encrypted-store limitation
- [ ] Skills sources, shared readers, built-ins and toggles as applicable
- [ ] Provider source + format + reader + redaction, and the docs count updated
- [ ] Plugin and hook sources as applicable
- [ ] Mark added to both UI tables from a product-owned source
- [ ] All four docs tables updated (and any heading count)
- [ ] Scratch-home test + secret-serialization assertion
- [ ] All verification commands green
- [ ] Limitations stated honestly; nothing guessed, nothing encrypted opened

## Traps

- **Encrypted app stores are not config.** SEE/SQLCipher databases, Keychain
  items and `config.json` tokens are off limits even when they hold exactly the
  fact you want. Document and move on.
- **The app owns its database.** A server in a vendor DB is read-only: name the
  app in the panel, never re-derive its label from other rows.
- **Shared hubs are declared once.** A second source entry for the same path
  double-counts; use `SHARED_READERS`.
- **Symlink farms are healthy.** Same content and same real path is shared, not
  duplicated.
- **APFS is case-insensitive**: resolve before comparing paths.
- **Unknown is not zero**: unreadable, encrypted or malformed is a finding (or a
  documented limitation), never an empty list.
- **A blank YAML value is null, not `""`.** A field or alias left empty for a
  settings UI parses as null; treat both as empty or the key looks absent.
- **References are not credentials**: `${VAR}`, `$VAR`, `{env:VAR}`, `env:VAR`,
  `%VAR%`, `<…>`, `your-…`, `xxx…`, `example…`, `changeme` and the redaction
  marker. Prose is not a credential either: a detector keyed on a sentence
  ("The token: expires…") is a false blocker.
- **The overlay is for the user's additions**, not a place to encode vendor
  facts that belong in the registry.
- **Do not install skills globally while developing**: it changes the inventory
  the product reports.
