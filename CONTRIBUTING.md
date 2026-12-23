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

## Building locally

Users get prebuilt apps and CLIs from GitHub Releases; these steps are for
development.

### CLI

```sh
cargo build --release -p atb-cli          # -> target/release/atb
cargo run -p atb-cli -- skills            # dev run; CLI args go after --
```

### Desktop app

The shell does not ship a frontend of its own; it gets one in one of two ways. Pick one — they are not interchangeable.

#### Dev (hot reload)

The Tauri CLI runs the Vite dev server itself. A debug build embeds no frontend and loads `http://127.0.0.1:5273`, so that server has to be up, or the window opens blank white.

Prerequisites for the desktop app: Node `^20.19 || >=22.12` and a Rust toolchain (the exact version is pinned in `rust-toolchain.toml`).

```sh
npm ci                     # once: the Tauri CLI
npm --prefix ui ci         # once: the interface's dependencies
npm run desktop:dev        # starts Vite (127.0.0.1:5273), then the app
```

Port 5273 is pinned by `strictPort` in `ui/vite.config.ts`, so Vite fails instead of moving to another port if 5273 is taken.

#### Bundled app (no dev server)

On macOS:

```sh
npm ci
npm --prefix ui ci
npm run desktop:build -- --bundles app
open "target/release/bundle/macos/Agent Toolbox.app"
```

That builds `ui/dist`, compiles release with the `custom-protocol` feature — the switch from the dev URL to the embedded frontend — and packages the app with its name and icon. A release build without the feature still points at `http://127.0.0.1:5273` and renders blank.

On Linux, build an AppImage instead (`npm run desktop:build -- --bundles appimage`); see the Linux prerequisites below.

For a bare binary without the bundle: `cargo build --release -p atb-desktop --features custom-protocol`, then `./target/release/atb-desktop`.

#### Linux prerequisites

##### Default Ubuntu setup

Use rustup for Rust (it picks the version pinned in `rust-toolchain.toml`) and
Ubuntu's packages for the Tauri shell. The system `pkg-config` already searches
`/usr`, so the build needs no environment changes:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev \
  libjavascriptcoregtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

Linux bundles are `deb`, `rpm` and `appimage`; the GitHub release ships the
AppImage (`npm run desktop:build -- --bundles appimage`).

AppImage needs one more thing. Tauri hands the AppDir to `linuxdeploy`, whose GTK
plugin installs GLib's schemas with
`cp /usr/share/glib-2.0/schemas --archive --parents --target-directory=<AppDir>/`.
GNU coreutils supports that call, and it is the default on Ubuntu. If the system
`cp` is uutils coreutils instead (Ubuntu 26.04 packages it as
`coreutils-from-uutils`; `cp --version` says "uutils coreutils"), that call
answers `cp: … are the same file` and copies nothing, so the bundle aborts with
`failed to run linuxdeploy`. Put GNU coreutils in front of it for the build:

```sh
sudo apt install coreutils
export PATH="/usr/bin:$PATH"

npm run desktop:build -- --bundles deb,appimage
```

##### Homebrew as an alternate

If you install local packages with Homebrew (Linuxbrew), Rust can also come from
`brew install rust`, and `brew install coreutils` supplies the GNU `cp` for the
AppImage build above:

```sh
brew install rust coreutils
export PATH="/home/linuxbrew/.linuxbrew/opt/coreutils/libexec/gnubin:$PATH"
```

Homebrew's `pkg-config` arrives with brew's `rust` and searches only Homebrew's
own prefix, so the GTK and WebKit `.pc` files under `/usr` are invisible and the
build stops in `gdk-sys`. Point it at them before any Cargo command:

```sh
export PKG_CONFIG_PATH=/usr/lib/x86_64-linux-gnu/pkgconfig:/usr/share/pkgconfig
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
