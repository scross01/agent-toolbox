# Agent compatibility matrix

One row for each built-in agent in `crates/atb-core/src/registry/agents.rs`. Detection is not support: a row describes what the scan reads and what it can edit, not whether a vendor product is installed. The reference documents are the evidence: [MCP servers](mcps.md), [skills](skills.md), [model providers](model-providers.md), and [plugins and hooks](plugins-hooks.md).

The table is bounded by `<!-- agents:start -->` and `<!-- agents:end -->`. `crates/atb-core/tests/compatibility.rs` parses only that bounded table and holds its IDs to `atb_core::registry::AGENTS`.

## Status vocabulary

- `verified` — a dated and versioned observation or fixture evidence confirms the capability in this build. Every `supported` entry below meets this bar; no row claims support from detection alone.
- `supported` — the vendor documents the user-level surface and this build reads it with fixture tests, at the `verified` level above.
- `experimental` — partial or unverified reading; the reference document names the gap.
- `unsupported` — the vendor documents no user-level surface for this build, or none is in scope.
- `unknown` — the vendor documents a surface but this build reads none of it, so the count is shown as `—`, never zero.
- `opaque` — the vendor keeps the surface in an encrypted or application-only store this build never opens.
- `out of scope` — the vendor documents only project-level or cloud-side configuration.

Editability is about the built-in MCP sources: `writable` means a JSON, JSONC or simple-key TOML source the native toggle can preview, back up, write and undo; `read-only` means YAML, a nested-key TOML source, a bare map, an application database, a managed bundle or an opaque store; `none` means there is no built-in writable MCP source for that row. Shared hubs and other agents’ files are never written through a different row.

## Built-in agents

<!-- agents:start -->
| ID | Platforms | MCP | Skills | Providers | Plugins | Hooks | Editability | Evidence |
|---|---|---|---|---|---|---|---|---|
| cody | macOS, Linux, Windows | supported | unsupported | unknown | unsupported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| claude | macOS, Linux, Windows | experimental | supported | supported | supported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| codex | macOS, Linux, Windows | supported | experimental | supported | supported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| opencode | macOS, Linux, Windows | supported | supported | supported | supported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| zot | macOS, Linux, Windows | supported | supported | supported | unknown | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| kilo | macOS, Linux, Windows | supported | supported | supported | unknown | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| crush | macOS, Linux, Windows | experimental | supported | supported | unknown | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| vibe | macOS, Linux, Windows | supported | supported | supported | supported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| poolside | macOS, Linux | unknown | supported | supported | unsupported | supported | none | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| continue | macOS, Linux, Windows | supported | supported | supported | unsupported | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| ollama | macOS, Linux, Windows | unsupported | supported | supported | unsupported | unsupported | none | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| copilot | macOS, Linux, Windows | supported | experimental | supported | experimental | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| qwen | macOS, Linux, Windows | supported | supported | supported | supported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| amp | macOS, Linux, Windows | supported | supported | unknown | supported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| aider | macOS, Linux, Windows | unsupported | unsupported | supported | unsupported | unsupported | none | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| goose | macOS, Linux, Windows | supported | supported | supported | supported | unsupported | read-only | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| augment | macOS, Linux, Windows | supported | supported | supported | unsupported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| cursor | macOS, Linux, Windows | supported | supported | supported | supported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| zed | macOS, Linux, Windows | supported | supported | supported | unsupported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| windsurf | macOS, Linux, Windows | supported | experimental | unknown | unsupported | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| antigravity | macOS, Linux, Windows | supported | experimental | unknown | unsupported | unsupported | none | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| factory | macOS, Linux, Windows | supported | supported | supported | experimental | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| forge | macOS, Linux, Windows | experimental | experimental | supported | unknown | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| kimi | macOS, Linux, Windows | supported | supported | supported | unsupported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| iflow | macOS, Linux, Windows | supported | supported | supported | unsupported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| zencoder | macOS, Linux, Windows | supported | supported | supported | unsupported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| openhands | macOS, Linux, Windows | supported | supported | supported | unsupported | out of scope | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| kiro | macOS, Linux, Windows | supported | supported | supported | unsupported | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| trae | macOS, Linux, Windows | supported | supported | supported | unsupported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| junie | macOS, Linux, Windows | supported | supported | supported | supported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| mimocode | macOS, Linux, Windows | supported | experimental | supported | experimental | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| nanocoder | macOS, Linux, Windows | supported | supported | supported | out of scope | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| vscode | macOS, Linux, Windows | experimental | experimental | supported | experimental | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| cline | macOS, Linux, Windows | supported | supported | supported | supported | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| roocode | macOS, Linux, Windows | supported | supported | supported | unsupported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| zcode | macOS, Linux, Windows | supported | supported | supported | experimental | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| hermes | macOS, Linux | supported | supported | supported | supported | supported | read-only | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| commandcode | macOS, Linux, Windows | experimental | supported | supported | experimental | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| pi | macOS, Linux, Windows | supported | supported | supported | experimental | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| qoder | macOS, Linux, Windows | supported | supported | supported | experimental | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| codebuddy | macOS, Linux, Windows | supported | supported | supported | supported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| cherry | macOS, Linux, Windows | supported | supported | supported | unsupported | unsupported | read-only | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| jan | macOS, Linux, Windows | supported | supported | supported | out of scope | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| chatgpt | macOS | supported | unsupported | supported | unsupported | unsupported | none | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| openworker | macOS, Linux | supported | supported | supported | unsupported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| warp | macOS, Linux, Windows | supported | supported | supported | unsupported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| muse | macOS, Linux | supported | experimental | supported | unknown | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| nod | macOS | supported | unsupported | supported | unsupported | unsupported | read-only | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| freebuff | macOS, Linux | supported | experimental | supported | unsupported | unknown | read-only | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| freebuff-cli | macOS, Linux, Windows | supported | supported | supported | unsupported | unsupported | none | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| antigravity-cli | macOS, Linux, Windows | supported | supported | supported | supported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| jcode | macOS, Linux, Windows | supported | supported | supported | unsupported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| omp | macOS, Linux, Windows | experimental | supported | supported | experimental | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| smallcode | macOS, Linux, Windows | supported | supported | supported | supported | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| augure-cli | macOS, Linux | supported | supported | supported | unsupported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| augure-desktop | macOS | supported | supported | supported | experimental | unsupported | read-only | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| unsloth | macOS, Linux, Windows | unknown | unknown | supported | unsupported | unsupported | none | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| hanzo | macOS, Linux, Windows | supported | experimental | supported | unsupported | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| codebuff | macOS, Linux, Windows | experimental | supported | supported | unsupported | unsupported | none | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| deepseek-harness | macOS, Linux, Windows | unsupported | unsupported | supported | unknown | unsupported | none | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| grok | macOS, Linux, Windows | supported | experimental | supported | experimental | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| minimax | macOS, Linux, Windows | supported | supported | supported | supported | unsupported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| devin | macOS, Linux, Windows | supported | experimental | supported | unsupported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| tabnine | macOS, Linux, Windows | supported | supported | supported | supported | supported | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| rovodev | macOS, Linux, Windows | supported | supported | supported | unsupported | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| aider-desk | macOS, Linux, Windows | supported | supported | supported | supported | unknown | read-only | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| openinterpreter | macOS, Linux, Windows | supported | experimental | supported | experimental | experimental | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| gptme | macOS, Linux | supported | supported | supported | experimental | unknown | read-only | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| openclaw | macOS, Linux, Windows | supported | supported | supported | unknown | unknown | writable | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
| raycast | macOS, Linux, Windows | opaque | supported | supported | unknown | unsupported | read-only | [mcps](mcps.md) [skills](skills.md) [providers](model-providers.md) [plugins/hooks](plugins-hooks.md) [registry](../crates/atb-core/src/registry/agents.rs) |
<!-- agents:end -->

## Platform exceptions

Platforms list where the registry row declares roots or install signals; source-only paths are noted as exceptions below. Notable exceptions:

- Windows support is best effort: no Windows host is part of the test suite, and the packaged desktop app is built for macOS and Linux only.
- macOS-only rows: augure-desktop, chatgpt and nod. Their vendor sources can include shared files or database paths declared for other platforms (Augure Desktop's provider source uses a common path; ChatGPT shares Codex's MCP file; Nod's database paths include Linux and Windows), but their registry row declares no Windows or Linux detection signal.
- Unix-only rows: augure-cli, freebuff, hermes, muse, openworker and poolside. Codebuff is a binary on PATH with no config root; its shared provider store is `~/.config/manicode`.
- The `gptme` desktop app is the desktop surface of the `gptme` row (`gptme.app` on macOS, `Name=gptme` on Linux), sharing `~/.config/gptme` with the CLI. Its Tauri app-config directory (`org.gptme.tauri`) holds only a crash log, written when the sidecar crashes, so it is declared as the app-only root on macOS and Linux only; Windows has no verified desktop install signal and stays unlisted, as do the CLI and its owned sources, which stay Unix-only (the shared `~/.agents` and `~/.claude` skill hubs are unchanged). Android is out of scope.
- Reconciliation note: `docs/mcps.md` lists poolside's `~/.config/poolside/settings.yaml` as `match`, but `mcp_sources.rs` declares no poolside MCP source. This matrix records `unknown` until a source is added.
- Environment-relocated homes are not expanded (`CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `COPILOT_HOME`, `ZOT_HOME` and the others named in `docs/mcps.md` and `docs/skills.md`). The scan reads the default location only.
- Linux Flatpak mirrors are read for Cherry Studio and Jan where the reference docs name them; they are community packaging paths, not extra vendor documentation.
- The Goose desktop app is the desktop surface of the single `goose` row (`Goose.app` on macOS, `Name=Goose` on Linux), sharing `~/.config/goose/config.yaml` with the CLI; its XDG data and state directories (`~/.local/share/goose`, `~/.local/state/goose`) are declared as the desktop roots on macOS and Linux. No Windows data or state directory is documented, so none is declared. Its file-based secret storage (`secrets.yaml`) is a plaintext store named in the MCP secret notes, not a separate MCP source.
- The GitHub Copilot app is the desktop surface of the single `copilot` row; its bundled `app-skills/` path is unverified on macOS, and its app-only BYOK providers and WebView settings are opaque and not read.
- VS Code shares the Copilot harness files under `~/.copilot`, which stay owned by `copilot`; the `vscode` row owns only its own MCP and provider files and `~/.vscode/agent-plugins/installed.json`. Its Local harness is deprecated and not read.
- Sourcegraph Cody reaches EOL on 31 January 2027; its row is active today, and on 1 February 2027 `discontinued: true` will make a scan report it only while `~/.sourcegraph` exists. Its MCP stores are `~/.sourcegraph/cody_settings.json` (HOCON, read-only) and VS Code user `settings.json` `cody.mcpServers` (JSONC); it has no documented user skills, plugins or hooks, and its Sourcegraph auth lives in OS secure storage or env vars, so providers are unknown. Cody is distinct from Amp.

## Overlays and community provenance

A user overlay in `~/.config/agent-toolbox/registry.toml` is not a built-in row and is not listed in this table. An overlay adds or extends an agent after the built-in tables; see [the registry overlay](registry.md). Example overlay (outside the table delimiters):

```toml
[[agents]]
id = "my-agent"
name = "My Agent"
roots = ["~/.my-agent"]
```

Community-maintained locations and packaging paths (for example the Cherry Studio and Jan Flatpak mirrors) are recorded with that provenance in the reference docs. They do not upgrade a row to vendor-verified support, and an overlay row keeps user provenance rather than becoming a built-in row.

## Maintenance

Every registry change must update this matrix in the same change. Keep the `<!-- agents:start -->` and `<!-- agents:end -->` markers stable; `crates/atb-core/tests/compatibility.rs` fails when a built-in ID is missing, duplicated, extra or malformed, or when the bounded table has a row outside the delimiters.
