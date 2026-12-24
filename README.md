# Agent Toolbox

See every AI agent on your machine, where each keeps its MCP servers and
skills, which credentials sit in plaintext, and what is drifting. For
developers running more than one AI coding agent.

`atb` is the CLI; Agent Toolbox is the desktop app; both run on one Rust core.
Runs locally with no telemetry: the only network calls are `atb skills --verify`
against GitHub and reading Agents View over loopback.

![Agent Toolbox, Overview](docs/screenshots/01-overview.webp)

Version: 0.1.0 · [Changelog](CHANGELOG.md) · [MIT](LICENSE)

## Platforms

Scan paths are declared per platform. Common locations (`~/.claude`, `~/.agents`)
apply everywhere; Unix-shared locations (`~/.local/state`) apply to macOS and
Linux; the rest are platform-only (`~/Library/Application Support`, `%APPDATA%`,
`%LOCALAPPDATA%`). `~/.config` follows the vendor: it applies on Windows where the
vendor documents reading `%USERPROFILE%\.config` there (OpenCode, Amp, Kilo,
Crush, the shared `agents` hub), and is Unix-only where the vendor moves to
`%APPDATA%` (Zed, goose). A scan resolves only the paths for the machine it runs
on, so a Linux box never reports a macOS directory as absent.

Windows support is best effort. The registry carries documented Windows locations
and resolves `.exe`, `.cmd` and `.bat` binaries there, but no Windows host is part
of the test suite, and the packaged desktop app is built for macOS, Linux and Windows.

## Scope

A scan reads personal configuration under `$HOME`: agent config files, the shared
`~/.agents` files, and the local databases of apps that keep their servers there.
Two kinds of configuration are out of scope.

- **Project-specific config.** A repository's `.mcp.json`, a project
  `.claude/skills`, or a project entry inside an agent's own settings. Only the
  general agent and common shared configuration is analysed. Project files are
  often committed and shared, so they need a different safety model.
- **Cloud-stored connections.** Integrations or connections that an agent
  supports natively and keeps on its server instead of a local file (for
  example, Freebuff Desktop's Exa and Firecrawl integrations). A scan does not
  list, count or edit them. Connect and disconnect them in the agent's own
  interface.

Browser and task agents (Perplexity Comet, Dia, Opera Neon, Manus, Genspark)
and cloud app builders (Bolt.new, Lovable, Replit, v0, Jules, Blitzy) fall
under the second rule: their agent state and integrations live on the vendor's
server, so a scan does not list them. They are not registry rows unless the
vendor documents a local file under `$HOME`; a browser profile alone is not one.

## Requirements

`atb` needs nothing beyond the binary. The one exception is `atb skills --verify`
(and the panel's upstream check): it reads GitHub over HTTPS through the system
`curl`, so `curl` must be on `PATH`. The core carries no TLS stack. Every other
command, including a scan and every write, works without it.

## Install

Each release on the [Releases page](https://github.com/scross01/agent-toolbox/releases) ships the desktop app and the CLI for each platform, plus a `SHA256SUMS` file.

### Desktop app

| File | What it is |
|---|---|
| `Agent-Toolbox-<version>-macos-universal.dmg` | Desktop app for macOS (Intel and Apple Silicon) |
| `Agent-Toolbox-<version>-linux-x86_64.AppImage` | Desktop app for Linux |
| `Agent-Toolbox-<version>-windows-x86_64-setup.exe` | Desktop app installer for Windows |

Open the downloaded app or installer as usual. The desktop app includes all the core features and does not need the CLI.

### CLI (`atb`)

| File | What it is |
|---|---|
| `atb-<version>-macos-universal.tar.gz` | CLI for macOS (Intel and Apple Silicon) |
| `atb-<version>-linux-x86_64.tar.gz` | CLI for Linux |
| `atb-<version>-windows-x86_64.zip` | CLI for Windows |

Unpack the archive and put `atb` on your `PATH`:

```sh
# Linux, replace the version with the one you downloaded
curl -LO https://github.com/scross01/agent-toolbox/releases/download/v0.1.0/atb-0.1.0-linux-x86_64.tar.gz
tar -xzf atb-0.1.0-linux-x86_64.tar.gz
sudo install -m 755 atb /usr/local/bin/atb
```

To check a download, compare its hash against `SHA256SUMS` from the same release:

```sh
sha256sum -c SHA256SUMS --ignore-missing
```

To build from source instead, see [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Try it

```sh
atb scan     # every registered location, in one summary
atb doctor   # findings by severity; exit 2 blocker, 1 attention
atb mcp      # servers by agent; a write needs --apply
```

## CLI (`atb`)

The CLI is the engine the desktop app runs on; it scans this machine's agent directories and needs no config of its own.

`--json` before the subcommand emits JSON instead of a table, and `--no-color` disables colour. Exit codes: `0` clean, `1` attention, `2` blocker, `3` the operation could not complete. `atb usage`, `atb undo` and `atb journal` also use `1` for their own "could not read / nothing to undo" outcome, which is not a finding severity.

| Command | What it does | Flags that matter |
|---|---|---|
| `atb scan` | scans every registered location and prints a summary | |
| `atb agents` | lists detected agents | `--state all\|installed\|config-only\|not-found` |
| `atb mcp` | lists MCP servers and the agents that define them; plans a toggle or a delete | `--agent`, `--disable <NAME>`, `--enable <NAME>`, `--delete <NAME>`, `--file <PATH>`, `--apply`, `--delegate` |
| `atb skills` | lists installed skills, their copies and drift state | `--agent`, `--delete <PATH>`, `--unlink <PATH>`, `--show <PATH>`, `--verify <PATH>`, `--verify-all`, `--apply` |
| `atb plugins` | lists plugins each agent declares or installs | `--agent` |
| `atb hooks` | lists the hooks each agent has configured | `--agent` |
| `atb providers` | lists model providers by normalised endpoint | `--agent` |
| `atb doctor` | reports findings grouped by severity | `--ignored`, `--ignore <ID>`, `--unignore <ID>`, `--sarif` |
| `atb usage` | shows Agents View usage, read from its HTTP API | `--start-daemon` |
| `atb config` | shows or changes the user's own settings | `--agentsview-url <URL>`, `--clear`, `--agentsview-token <TOKEN>`, `--clear-token` |
| `atb snapshot` | writes the snapshot JSON (with usage) | `-o, --out <PATH>` |
| `atb serve` | serves the built UI and a live snapshot over loopback | `--port`, `--dir` |
| `atb undo` | restores a previous write from its backup | `--id <ID>` |
| `atb journal` | lists the write journal | |

A harness or a configuration source the built-in tables miss can be added without a release through `~/.config/agent-toolbox/registry.toml`; `docs/registry.md` documents the accepted tables. `docs/compatibility.md` gives each built-in agent one evidence-linked row for platforms, MCP, skills, providers, plugins, hooks and editability. `atb providers` groups the model providers agents are configured with by normalised endpoint (`docs/model-providers.md` surveys which agents expose that configuration locally). `atb plugins` and `atb hooks` cover extension points; `docs/plugins-hooks.md` records the documented user-level paths against what the scan reads. `docs/skills.md` and `docs/mcps.md` do the same for skill directories, built-ins, per-app skill switches, and MCP server files, databases and bundles.

`atb skills --verify <path>` checks one installed skill against the upstream GitHub folder tree its lock entry names, file by file: content bytes and the executable bit. `--verify-all` runs the same check for every skill with an install record and ends with a one-line count. Both are read-only, use the network, and exit 1 when the files differ, 3 when nothing could be checked (no tree, GitHub unreachable).

`atb serve` serves the built UI and a live snapshot on loopback, defaulting to `ui/dist` from the current directory — build the UI first (see [`CONTRIBUTING.md`](CONTRIBUTING.md)), then:

```sh
atb serve --port 7788
```

It prints the URL to open, carrying a token generated for that run in the URL
fragment: the API and `/snapshot.json` refuse requests without it. The page
reads the fragment into memory, sends it as a bearer header on its own
requests, and clears it from the address bar after the first load. The token is
never stored, and a fragment is never sent to the server.

Writes go through `atb mcp --disable NAME --apply` (without `--apply` you only get a diff), are journaled, and are undone with `atb undo --id <id>`. `--delegate` hands an explicit delete to the vendor's own MCP CLI when it has one; any other verb is refused with it (the vendor command needs the server definition), so a disable is a native edit without the flag.

### Findings and CI

`atb doctor` exits `2` when any active finding is a blocker, `1` when one is attention, and `0` otherwise (a scan that could not complete exits `3`). The rail badge, the Findings page and `--json` all show the same set. A finding can be marked ignored: `atb doctor --ignore <ID>` (or Ignore in the app) keeps it in `--json` with its ignored flag but takes it out of the active counters, the badge and the exit code. `atb doctor --ignored` lists the ignored set, and `--unignore <ID>` restores one. Ids come from `atb doctor --json`.

`atb doctor --sarif` prints the same findings as a SARIF 2.1.0 report for code scanning: one rule per finding kind and one result per active finding, at `error` for a blocker, `warning` for attention and `note` for a note. Ignored findings stay out of the results, as they stay out of the exit code, and are counted in the run's properties. `--sarif` wins over the global `--json`. Upload it with `github/codeql-action/upload-sarif` or your CI's equivalent.

One agent can declare the same server twice: Kilo lists `brave-search` in `~/.config/kilo/kilo.json` and again in its editor's settings. The server name alone then names two rows, so add `--file <PATH>` — the path its `file` column shows — and the plan edits that file. Without `--file`, a name with two rows is refused and both paths are printed; the tool never picks one for you.

```sh
atb mcp --agent kilo --disable brave-search \
  --file '~/Library/Application Support/Code/User/globalStorage/kilocode.kilo-code/settings/mcp_settings.json'
```

## Security

Agent Toolbox reads configuration that can contain live credentials. Report a
vulnerability privately through the repository's Security tab (GitHub private
vulnerability reporting), not in a public issue. Include the `atb --version`
output, the platform, and the smallest config that reproduces it - with every
secret replaced by a placeholder.

## License

MIT - see [LICENSE](LICENSE). Third-party notices are in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
