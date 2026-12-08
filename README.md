# Agent Toolbox

The `atb` CLI and `atb-desktop` (Tauri 2) desktop shell, both on top of `atb-core`.

## Desktop app

The shell does not ship a frontend of its own; it gets one in one of two ways. Pick one — they are not interchangeable.

### Dev (hot reload)

The Tauri CLI runs the Vite dev server itself. A debug build embeds no frontend and loads `http://127.0.0.1:5273`, so that server has to be up, or the window opens blank white.

```sh
npm install          # once — installs the Tauri CLI
npm run desktop:dev  # starts Vite (127.0.0.1:5273), then the app
```

Port 5273 is pinned by `strictPort` in `ui/vite.config.ts`, so Vite fails instead of moving to another port if 5273 is taken.

### Bundled app (no dev server)

```sh
npm install
npm run desktop:build -- --bundles app
open "target/release/bundle/macos/Agent Toolbox.app"
```

That builds `ui/dist`, compiles release with the `custom-protocol` feature — the switch from the dev URL to the embedded frontend — and packages the app with its name and icon. A release build without the feature still points at `http://127.0.0.1:5273` and renders blank.

For a bare binary without the bundle: `cargo build --release -p atb-desktop --features custom-protocol`, then `./target/release/atb-desktop`.

## CLI (`atb`)

The CLI is the engine the desktop app runs on; it scans this machine's agent directories and needs no config of its own.

```sh
cargo build --release -p atb-cli          # -> target/release/atb
cargo run -p atb-cli -- skills            # dev run; CLI args go after --
```

`atb scan`, `atb agents`, `atb skills`, `atb mcp`, `atb doctor`, `atb usage` read state; `atb doctor` exits 2 on a blocker and 1 on an attention finding, so it works as a CI gate. `--json` before the subcommand emits JSON instead of a table.

`atb serve` serves the built UI and a live snapshot on loopback, defaulting to `ui/dist` from the current directory — build the UI first (see above), then:

```sh
./target/release/atb serve --port 7788
```

Writes go through `atb mcp --disable NAME --apply` (without `--apply` you only get a diff), are journaled, and are undone with `atb undo --id <id>`.
