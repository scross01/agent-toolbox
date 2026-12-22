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

## Requirements

`atb` needs nothing beyond the binary. The one exception is `atb skills --verify`
(and the panel's upstream check): it reads GitHub over HTTPS through the system
`curl`, so `curl` must be on `PATH`. The core carries no TLS stack. Every other
command, including a scan and every write, works without it.

## Install

```sh
cargo build --release -p atb-cli    # -> target/release/atb
```

The desktop app is on [Releases](https://github.com/scross01/agent-toolbox/releases)
for macOS, Linux (AppImage) and Windows.

## Try it

```sh
atb scan     # every registered location, in one summary
atb doctor   # findings by severity; exit 2 blocker, 1 attention
atb mcp      # servers by agent; a write needs --apply
```

## Desktop app

The shell does not ship a frontend of its own; it gets one in one of two ways. Pick one — they are not interchangeable.

### Dev (hot reload)

The Tauri CLI runs the Vite dev server itself. A debug build embeds no frontend and loads `http://127.0.0.1:5273`, so that server has to be up, or the window opens blank white.

Prerequisites for the desktop app: Node `^20.19 || >=22.12` and a Rust toolchain (the exact version is pinned in `rust-toolchain.toml`).

```sh
npm ci                     # once: the Tauri CLI
npm --prefix ui ci         # once: the interface's dependencies
npm run desktop:dev        # starts Vite (127.0.0.1:5273), then the app
```

Port 5273 is pinned by `strictPort` in `ui/vite.config.ts`, so Vite fails instead of moving to another port if 5273 is taken.

### Bundled app (no dev server)

```sh
npm ci
npm --prefix ui ci
npm run desktop:build -- --bundles app
open "target/release/bundle/macos/Agent Toolbox.app"
```

That builds `ui/dist`, compiles release with the `custom-protocol` feature — the switch from the dev URL to the embedded frontend — and packages the app with its name and icon. A release build without the feature still points at `http://127.0.0.1:5273` and renders blank.

For a bare binary without the bundle: `cargo build --release -p atb-desktop --features custom-protocol`, then `./target/release/atb-desktop`.

### Linux prerequisites

Rust comes from Homebrew (`brew install rust`) or rustup, and the Tauri shell
needs the WebKitGTK 4.1 development headers:

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev \
  libjavascriptcoregtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

Homebrew's `pkg-config` arrives with brew's `rust` and searches only Homebrew's
own prefix, so the GTK and WebKit `.pc` files under `/usr` are invisible and the
build stops in `gdk-sys`. Point it at them before building:

```sh
export PKG_CONFIG_PATH=/usr/lib/x86_64-linux-gnu/pkgconfig:/usr/share/pkgconfig
```

Linux bundles are `deb`, `rpm` and `appimage`; the GitHub release ships the
AppImage (`npm run desktop:build -- --bundles appimage`).

AppImage needs one more thing. Tauri hands the AppDir to `linuxdeploy`, whose GTK
plugin installs GLib's schemas with
`cp /usr/share/glib-2.0/schemas --archive --parents --target-directory=<AppDir>/`.
Where the system `cp` is uutils coreutils (Ubuntu 26.04 packages it as
`coreutils-from-uutils`; `cp --version` says "uutils coreutils"), that call answers
`cp: … are the same file` and copies nothing, so the bundle aborts with
`failed to run linuxdeploy`. Put GNU coreutils in front of it for the build:

```sh
brew install coreutils
export PATH="/home/linuxbrew/.linuxbrew/opt/coreutils/libexec/gnubin:$PATH"

npm run desktop:build -- --bundles deb,appimage
```

The desktop app finds Homebrew-installed CLIs under `$HOMEBREW_PREFIX/bin`, which
a session's `PATH` does not include, and `HOMEBREW_PREFIX` is the only source it
reads. `brew shellenv` exports it for shells, so `atb` from a terminal already
sees those CLIs; a GUI launch inherits the session environment instead, so give
the session the variable once:

```sh
mkdir -p ~/.config/environment.d
cat > ~/.config/environment.d/10-homebrew.conf <<'CONF'
HOMEBREW_PREFIX=/home/linuxbrew/.linuxbrew
CONF

# apply it to the running session, without waiting for the next login
systemctl --user set-environment HOMEBREW_PREFIX=/home/linuxbrew/.linuxbrew
```

On Ubuntu's GNOME session an application is started by the systemd user manager —
the built app's parent process is `systemd --user` — so both take effect on the
next launch, and an instance already running keeps the environment it started
with.

## CLI (`atb`)

The CLI is the engine the desktop app runs on; it scans this machine's agent directories and needs no config of its own.

```sh
cargo build --release -p atb-cli          # -> target/release/atb
cargo run -p atb-cli -- skills            # dev run; CLI args go after --
```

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

`atb serve` serves the built UI and a live snapshot on loopback, defaulting to `ui/dist` from the current directory — build the UI first (see above), then:

```sh
./target/release/atb serve --port 7788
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
