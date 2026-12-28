---
name: agent-toolbox-add-agent
description: "Use when adding a new agent harness (a vendor product such as Raycast, Cursor or Zed) to Agent Toolbox's scan: the declarative registry row, MCP, skills, model providers, plugins and hooks, the UI brand mark, the local reference docs, and the tests. Covers how to research the vendor's own documentation first, and how to classify a surface as readable configuration versus an encrypted app store that must never be opened."
metadata:
  version: 0.2.0
---

# Adding an agent harness

One new agent is usually a single registry row plus zero or more *sources* that
name it as an owner, a UI mark, docs rows and tests (a vendor with two genuinely
different engines may take two rows — see §2). The core owns every fact; the
CLI, the Tauri commands and React only read them.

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
- `crates/atb-core/src/registry/mcp_sources.rs` — `MCP_DB_SOURCES` (each with a
  `McpDbKind`: `Sqlite` or `Postgres`), `MCP_BUNDLE_SOURCES`,
  `OPAQUE_MCP_SOURCES`, `MCP_GATES`.
- `crates/atb-core/src/registry/skill_sources.rs` — `BUILTIN_SKILL_SOURCES`,
  `SKILL_TOGGLE_SOURCES`, `CATALOG_SKILL_SOURCES` (the category-folder list;
  `SkillSource::is_catalog()` tests a source against it).
- `crates/atb-core/src/registry/provider_sources.rs` — `ProviderFormat`
  (`is_db()`), `ProviderSource`, `queryable()`.
- `crates/atb-core/src/registry/ide_extensions.rs` — `IDE_EXTENSIONS`: the
  `IdeExtension { agent, host, prefix }` signals for a product that installs as a
  VS Code-style extension under a versioned folder prefix.
- `crates/atb-core/src/registry.rs` (the module root) and
  `crates/atb-core/src/registry/overlay.rs`. The format enums and source structs
  for MCP, plugins, hooks and skill toggles are defined in `registry.rs`
  (`McpFormat`, `McpSource`, `McpDbSource`, `McpBundleSource`, `PluginFormat`,
  `PluginSource`, `HookFormat`, `HookSource`, `SkillToggleFormat`,
  `SkillToggleSource`); `ProviderFormat`/`ProviderSource` are the exception, in
  `provider_sources.rs`. `registry.rs` also holds `SHARED_READERS` /
  `shared_readers()`, `USAGE_PROVIDER_ROWS`, `tables()`/`reload()`, assembly of
  the merged tables from `HARNESSES` + `shared_sources.rs`, and the registry
  consistency tests. `overlay.rs` parses and merges the user `registry.toml`.
- `ui/src/agent-mark.tsx` (`BRAND_FOR_AGENT`) and `ui/src/agent-marks.ts`
  (`BRAND_PATHS`) — the mark every agent must have.
- `docs/compatibility.md` — the bounded per-agent support matrix
  (`<!-- agents:start -->` … `<!-- agents:end -->`); one row per built-in agent,
  enforced by `crates/atb-core/tests/compatibility.rs`.
- `docs/mcps.md`, `docs/skills.md`, `docs/model-providers.md`,
  `docs/plugins-hooks.md` — the surface reference docs. `docs/registry.md`
  documents the overlay and only changes when its schema does.

A source's `owners`/`agent` field must name an id in `HARNESSES`; a registry test
fails otherwise. A file with no single owner (empty or several `owners`) is a
shared source in `shared_sources.rs`; a path one product owns but others only
read is declared once on the owner and the extra readers go in `SHARED_READERS`
in `registry.rs`, with a comment saying why. Every owned skill, plugin or hook
source must sit under one of its owner's declared `roots`/`desktop_roots` (a
rootless legacy row may share another row's home); a registry test fails
otherwise.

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
`~/.config/agent-toolbox/registry.toml`, with `[[agents]]`, `[[mcp]]`,
`[[skills]]`, `[[plugins]]`, `[[hooks]]` and `[[usage_aliases]]` tables (it does
not add provider sources); `reload()` rebuilds the table when the file changes,
so an edit lands on the next scan. Document that instead of guessing the
setting's file.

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

### One row per product, not per surface

A CLI, its desktop app and an IDE extension that share one engine and one config
tree are **one** `Harness` row. The desktop app's own data directories go in
`desktop_roots` and its bundle/entry in `app`/`linux_app`; do not add a second
row for the app (a registry test pins that the Desktop app gets no separate
row). Platform-specific paths are separate sources on the same row, each tagged
with its OS helper (`macos`, `windows`, `linux`, `unix`, `common`).

Split into two rows only when the engines and config trees are genuinely
different products: `augure-cli` vs `augure-desktop`, `freebuff` (Desktop) vs
`freebuff-cli`, or `antigravity-cli` (CLI + App) vs `antigravity` (IDE + VS Code
extension). A legacy row may have empty `roots` and share another row's home
(`gemini` shares `antigravity-cli`'s `~/.gemini`); the under-root test allows a
rootless owner whose sources sit under another declared root.

A product that installs as a VS Code-style extension also gets an
`IDE_EXTENSIONS` signal in `ide_extensions.rs`: `IdeExtension { agent, host,
prefix }`, where `host` is the editor's extensions directory and `prefix` the
versioned folder-name prefix (the folder name carries the installed version, so
no literal path names it). The row still owns its MCP/skills/… sources; the
extension signal is install detection only.

## 3. MCP

In the harness's `mcp_owned` slice in `agents.rs`, declare each readable MCP
file it owns exclusively:

```rust
McpSource {
    path: common("~/.vendor/mcp.json"),
    format: McpFormat::Json,     // Json | Jsonc | Toml | Yaml | YamlList | Hocon | T3Json | FreeMilkJson
    key: "mcpServers",           // empty for a bare map; dotted for nesting
    owners: &["vendor"],
    label: "Vendor",
},
```

- A vendor database goes in `MCP_DB_SOURCES` with its `McpDbKind` (`Sqlite` or
  `Postgres`); a server an app bundles in a wrapper file goes in
  `MCP_BUNDLE_SOURCES`. Both are read-only. A `Postgres` source (Nod) is reached
  through the app's own loopback server while the app runs: query it read-only,
  start nothing, and create no profile or database. A bundle row names its
  server through `configKey`; it has no command or endpoint and is never toggled
  from here.
- A file with empty or multiple `owners` goes in `SHARED_MCP` in
  `shared_sources.rs`, not on one harness. A file another product only reads
  adds the reader to `SHARED_READERS` for the declared path, with a comment
  saying why.
- Writability is `McpFormat::writable_under(key)`, pinned by a registry test:
  `Json`, `Jsonc` and `T3Json` are writable; `Toml` is writable only under a
  simple key (a dotted nested key stays read-only); `Yaml`, `YamlList`, `Hocon`
  and `FreeMilkJson`, and any source with an empty key, are read-only. Do not
  promise an edit the editor would refuse.
- A global off switch across layered user config files is an `MCP_GATES` entry:
  `McpGate { agent, key, layers, default_enabled }`, with `layers` ordered
  strongest to weakest; the first layer that sets the dotted `key` decides, and
  project files are out of scope.
- Never just omit an encrypted or Keychain-backed store. Record it in
  `OPAQUE_MCP_SOURCES` (`agent`, `path`, `reason`): the scan keeps the agent's
  MCP count unknown (`—`, never zero) and records a probe naming the store and
  reason, but it never opens or reads the store. Document the limitation in the
  vendor's voice. `model_providers` already reads unknown when an agent has no
  provider source at all; the other Option counts (plugins, hooks) only go
  unknown when a declared source fails.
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
- An off-switch is a `SKILL_TOGGLE_SOURCES` entry: a `SkillToggleSource { path,
  agent, key, format, ignore_case, label }`. `format` is one of `YamlNames`,
  `JsonNames`, `JsonSkillOverrides`, `TomlSkillConfig`, `TomlSkillFilters`,
  `JsonOffPaths` or `PlistSwitches`; set `ignore_case` for agents that match a
  skill name in any letter case (Copilot CLI, Qwen Code). Most switches live in
  a settings file, but two do not: `JsonOffPaths` reads a `skills.json` `off`
  list of `<source>/<path>` ids recorded beside the skills, and `PlistSwitches`
  reads whole-hub bool switches from a macOS UserDefaults
  `~/Library/Preferences/<bundle>.plist` under a key prefix (an absent switch is
  on). A toggle's `agent` must own or read a skill — a registry test holds it —
  and unknown settings are findings, not silence.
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

1. Add the `ProviderFormat` variant in `provider_sources.rs`. For a text format,
   write `read_<vendor>` in `crates/atb-core/src/providers/readers/` (one file
   per reading style), add a `read_<vendor>_adapter` in
   `crates/atb-core/src/providers/mod.rs`, and register one
   `(ProviderFormat, TextReader)` row in `TEXT_READERS`; `read_source`
   dispatches by table lookup, so no shared match arm grows. `TEXT_READERS`
   must cover every non-DB variant (a comment and test pin the count). For an
   application database, add the variant to `ProviderFormat::is_db()` and the
   read-only DB dispatch beside the existing `*Db` readers; never open an
   encrypted database.
2. The reader returns `Vec<Raw>`; `Raw` carries the `ProviderDeclaration` plus
   `inline_secret` and the merge/secret-only flags the pipeline needs.
3. Map the vendor's fields to `ProviderDeclaration`: `name`, `endpoint`
   (normalised later), `auth: ProviderAuth`, `auth_ref` (an env-var *name* is
   not a secret), `active`, `configured`, `redacted`, `snippet`.
4. A literal credential goes in `Raw.inline_secret` and its field label in
   `redacted`; the pipeline then raises the one secret finding. A value that is
   a reference (`${VAR}`, `$VAR`, `{env:VAR}`, `env:VAR`, `<…>`, empty) is not a
   credential and stays visible. Never put a literal in `snippet`; cut the
   snippet from text where every literal you hold is already replaced
   (`safe_raw.replace(value, secrets::REDACTED)`), because key-name redaction
   cannot see an `alias: <key>` line.
5. `auth_path` is presence-and-type only: never read an auth store's values.
6. Add a row/section to `docs/model-providers.md` and update its
   `Queryable agents (N)` heading.

## 6. Plugins and hooks

In the harness's `plugin_owned` / `hook_owned` slices in `agents.rs`, declare
the path, the vendor's format enum, the keys, and the owners (shared rows go in
`SHARED_PLUGINS` / `SHARED_HOOKS` in `shared_sources.rs`). These readers are
read-only. `PluginSource` also carries `disabled_keys` (read by the allow-list
formats), `ignore` (directory children that are not plugins), `manifest` (a file
a child directory must contain), and `default_enabled` (the state when the
config is silent); `HookSource` carries `ignore` for keys under the hook map
that are metadata, not events (Codex's `[hooks.state]`). Unknown shapes produce a
`ConfigUnrecognised` blocker finding with a target, never an empty success.

A new `PluginFormat`, `HookFormat` or `McpFormat` variant is not
overlay-expressible until `overlay.rs` maps its kebab-case string in
`plugin_format_of`, `hook_format_of` or `format_of` (the overlay module's doc
comment lists the current strings). Add the enum in `registry.rs`, its reader,
and the overlay mapping together.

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

A registry test in `registry.rs` reads both files as text: every `Harness` id
must be a `BRAND_FOR_AGENT` key, and every mark name it maps to must be a
`BRAND_PATHS` key. Mark keys are brand/simple-icons slugs, not always agent ids,
and several agents may share one mark (`freebuff`, `freebuff-cli` and `codebuff`
→ `"codebuff"`; `augure-cli`/`augure-desktop` → `"augure"`; `chatgpt` →
`"openai"`; `vibe` → `"mistral"`). Keep the map formatting parseable (one
`id: "mark",` entry per line).

The demo snapshot (`ui/src/demo.ts`) is sample data typed against the model:
add the agent there only when the demo should show it, and fix whatever type
errors the build reports rather than casting.

## 8. The local reference docs

`docs/compatibility.md` is required for every new agent: add one row to the
bounded matrix between `<!-- agents:start -->` and `<!-- agents:end -->`, with
all nine columns filled (`ID`, `Platforms`, `MCP`, `Skills`, `Providers`,
`Plugins`, `Hooks`, `Editability`, `Evidence`); no cell may be empty. Its status
vocabulary is `verified`, `supported`, `experimental`, `unsupported`, `unknown`,
`opaque`, `out of scope`, and editability is `writable`, `read-only` or `none`.
`crates/atb-core/tests/compatibility.rs` parses only that bounded table and
holds its ids to the registry, so a missing or malformed row fails `cargo test`.

Then update every surface doc that has a table for the surface:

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
- Add a scratch-home test (never `$HOME`): create a temp directory, write the
  vendor's files under it, and point a scan at it. The whole-scan seam is
  `crate::scan::scan_in(&home)` (test builds, `crates/atb-core/src/scan.rs`);
  for a narrower reader test wrap the calls in `paths::with_home(&home, || …)`
  (`crates/atb-core/src/paths.rs`), which overrides the home for that closure.
  Follow `a_builtin_source_reports_its_skills_without_a_copy` in
  `crates/atb-core/src/skills/tests.rs` or the provider reader tests in
  `crates/atb-core/src/providers/tests.rs`.
- A whole scan is the strongest single check: `scan_in(&home)` proves the agent
  appears as a source owner, as a shared reader, and that no secret reaches the
  serialized snapshot, all in one test. Assert on the snapshot, not on internals.
- Serializable-output test: serialize the readout and assert the fixture token
  substring appears nowhere.
- A new agent row also needs its `docs/compatibility.md` matrix row or
  `cargo test -p atb-core --test compatibility` fails. A registry/model change
  that reaches a UI fixture needs the matching regeneration, and the diff must
  contain only the intended fields — regenerate, never hand-edit:
  `UPDATE_FIXTURE=1 cargo test -p atb-core --test snapshot_contract` (snapshot
  JSON → `ui/src/snapshot.fixture.json`) and
  `UPDATE_FIXTURE=1 cargo test -p atb-core --test vocabulary` (vocabulary →
  `ui/src/vocabulary.fixture.json`).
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
- [ ] `Harness` entry with platform-correct roots, app bundle, metadata and no invented bin; one row per product across CLI/desktop/IDE surfaces, split rows only for genuinely different engines, and an `IDE_EXTENSIONS` signal if it installs as a VS Code-style extension
- [ ] MCP sources / shared readers, or a documented encrypted-store limitation
- [ ] Skills sources, shared readers, built-ins and toggles as applicable
- [ ] Provider source + format + reader + redaction, and the docs count updated
- [ ] Plugin and hook sources as applicable; any new MCP/plugin/hook format variant has its reader and its overlay string mapping in `overlay.rs`
- [ ] Mark added to both UI tables from a product-owned source
- [ ] `docs/compatibility.md` matrix row (all nine cells) plus all four surface docs updated (and any heading count)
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
- **One product is one row across its surfaces.** The CLI, desktop app and IDE
  extension of one engine share a `Harness` row (`desktop_roots` and
  platform-specific paths carry the app-only data); split into two rows only
  for two engines/config trees (`augure-cli`/`augure-desktop`,
  `freebuff`/`freebuff-cli`, `antigravity-cli`/`antigravity`).
- **A new format variant touches three places**: the enum in `registry.rs`, the
  reader plus its `TEXT_READERS` row (or `is_db()` for a database), and the
  kebab-case overlay map in `overlay.rs`; miss the last and `registry.toml`
  cannot express the format.
- **Sources sit under an owner root.** A skill, plugin or hook path outside
  every declared `roots`/`desktop_roots` fails a registry test; a rootless
  legacy row may share another row's home.
- **The overlay is for the user's additions**, not a place to encode vendor
  facts that belong in the registry.
- **Do not install skills globally while developing**: it changes the inventory
  the product reports.
