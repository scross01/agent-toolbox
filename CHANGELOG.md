# Changelog

## 0.2.0 - 2026-12-31

### Added

- New agent rows: Sourcegraph Cody (HOCON MCP reader), Paseo, T3 Code,
  FreeMilk, Zero, LM Studio and Bionic, plus Antigravity surfaces and the
  legacy Gemini CLI row.
- Desktop app declarations for Amp, Factory, OpenClaw, ChatGPT and Mistral
  Vibe Desktop; Windsurf is now Devin Desktop.
- MCP servers are grouped by identity: the normalised endpoint for a remote
  server, or the launch command and package for a stdio server. Declared names
  are shown as per-agent aliases.
- Readers for HOCON, plist, Poolside YAML, OpenCode V1 and mixed MCP configs,
  and FreeMilk's integration list.
- The MCP matrix can hide config-only columns; model provider agents are
  coloured by install state.

### Changed

- The workspace uses Rust edition 2024 and resolver 3.
- Breaking: snapshot JSON changed. `McpServer` adds `id`, `display_name` and
  `subtitle` and removes `managed`; `McpEditState::Managed` is removed; and
  `FindingTarget::McpServerOverview` adds `id`.
- Findings now group by concern instead of the misleading `Blocker` rank:
  `Broken` and `Credentials` replace `Blockers` in the app, the CLI and the
  docs. Breaking: `Finding` adds `concern` (`broken`, `credentials`, `attention`,
  `note`), and the snapshot counters replace `blockers` with `broken` and
  `credentials`. Severity, lamps and exit codes are unchanged.

## 0.1.0 - 2026-12-21

First public release.

### Added

- `atb` CLI and the Agent Toolbox desktop app over one Rust core.
- Scans agent harnesses for MCP servers, skills, providers, plugins and hooks.
- Detects plaintext credentials and skill drift with file-and-line evidence.
- Reversible MCP edits with a diff, timestamped backup and `atb undo`.
- Usage panel and `atb usage`, read from Agents View over its HTTP API.
- `atb doctor` with the shared severity model, JSON and SARIF output.
