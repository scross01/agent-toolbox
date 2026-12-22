# Changelog

## 0.1.0 - 2026-12-21

First public release.

### Added

- `atb` CLI and the Agent Toolbox desktop app over one Rust core.
- Scans agent harnesses for MCP servers, skills, providers, plugins and hooks.
- Detects plaintext credentials and skill drift with file-and-line evidence.
- Reversible MCP edits with a diff, timestamped backup and `atb undo`.
- Usage panel and `atb usage`, read from Agents View over its HTTP API.
- `atb doctor` with the shared severity model, JSON and SARIF output.
