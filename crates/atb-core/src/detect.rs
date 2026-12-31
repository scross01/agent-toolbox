//! Agent detection.
//!
//! Each installation surface is judged on its own signals. A CLI is installed
//! when its binary is in a known install directory — `$PATH`, Homebrew's `bin`,
//! the vendor's own bin directory, or a Windows executable suffix; a desktop app
//! is installed when its bundle exists on macOS or its verified desktop entry
//! exists on Linux; either is config-only when only a config directory does.
//! Windows has no bundle/entry signal, so a row there is detected by its CLI or
//! its configuration.
//!
//! Configuration roots are filtered to the platform being detected, so a Mac
//! never shows a Windows directory as absent. The two are
//! reported separately because a vendor can ship both, and because a desktop
//! app's configuration frequently lives somewhere the CLI never touches
//! (Freebuff Desktop: `~/Library/Application Support/Freebuff` for the app,
//! `~/.config/manicode` for the CLI; Claude: `~/.claude.json` against the app's
//! own `claude_desktop_config.json`).

use crate::desktop;
use crate::model::{
    Agent, AgentKind, AgentRole, CountColumn, HostState, HostedAgent, InstallState, RootInfo,
    Surface, SurfaceState, UsageState,
};
use crate::paths;
use crate::platform::{self, Os, ScanPath};
use crate::registry::{self, Harness};
use std::path::Path;

fn roots_of(list: &[ScanPath], os: Os) -> Vec<RootInfo> {
    list.iter()
        .filter(|raw| raw.applies_to(os))
        .map(|raw| {
            let path = paths::root(raw.raw);
            RootInfo {
                path: paths::display(&path),
                // `symlink_metadata`, like the scanners: a broken symlink at a
                // config root is something the user can see, and reads as found
                // but unreadable rather than absent.
                exists: paths::exists(&path),
                label: raw.raw.to_string(),
            }
        })
        .collect()
}

/// The one rule every surface shares: a present binary or bundle is installed;
/// otherwise an existing config root is config-only; otherwise it is absent.
fn resolve(present: bool, roots: &[RootInfo]) -> InstallState {
    if present {
        InstallState::Installed
    } else if roots.iter().any(|root| root.exists) {
        InstallState::ConfigOnly
    } else {
        InstallState::NotFound
    }
}

/// The agent's row state: the best of its surfaces.
pub fn aggregate(surfaces: &[SurfaceState]) -> InstallState {
    if surfaces
        .iter()
        .any(|surface| surface.state == InstallState::Installed)
    {
        InstallState::Installed
    } else if surfaces
        .iter()
        .any(|surface| surface.state == InstallState::ConfigOnly)
    {
        InstallState::ConfigOnly
    } else {
        InstallState::NotFound
    }
}

pub fn detect(agent: &Harness, usage: Option<&UsageState>) -> Agent {
    detect_in(
        agent,
        usage,
        &desktop::Catalog::load(),
        Path::new("/Applications"),
        Os::current(),
    )
}

fn detect_in(
    agent: &Harness,
    usage: Option<&UsageState>,
    catalog: &desktop::Catalog,
    apps: &Path,
    os: Os,
) -> Agent {
    // A CLI installed outside `$PATH` — Homebrew's `bin`, or a vendor's own
    // install directory — is still installed; `paths::binary` holds the rule.
    let binary = agent.bins.iter().find_map(|b| paths::binary_on(b, os));
    // macOS names a desktop application as a bundle; Linux names it as a
    // desktop entry. Either is the surface's install signal, and neither is
    // guessed: a directory that only happens to exist is not an installation.
    // Windows has neither signal, so a row there is detected by its CLI or its
    // configuration.
    let bundle = if agent.app.is_empty() || os != Os::Macos {
        None
    } else {
        let bundle = paths::app_bundle_in(apps, agent.app);
        bundle.exists().then_some(bundle)
    };
    let entry = if agent.linux_app.is_empty() || os != Os::Linux {
        None
    } else {
        catalog.find(agent.linux_app)
    };
    let app = bundle
        .clone()
        .or_else(|| entry.map(|entry| entry.file.clone()));
    // The desktop surface names its own executable, which is not always the
    // bundle's name (Unsloth runs `unsloth-studio`); a desktop entry names it in
    // `Exec=`, already resolved to a file that exists.
    let desktop_binary = match &bundle {
        Some(bundle) => paths::bundle_executable(bundle),
        None => entry.and_then(|entry| entry.exec.clone()),
    };

    let cli_roots = roots_of(agent.roots, os);
    let declared_desktop_roots = registry::desktop_roots(agent.id);
    // A vendor that keeps one config for both surfaces declares it on the agent;
    // `desktop_roots` exists only to point at a location the CLI does not use.
    let app_roots = if declared_desktop_roots.is_empty() {
        cli_roots.clone()
    } else {
        roots_of(declared_desktop_roots, os)
    };

    let mut surfaces: Vec<SurfaceState> = Vec::new();

    // A GUI editor's executable is a launcher, not a second CLI surface, so IDE
    // extensions never get one.
    if !agent.bins.is_empty() && agent.kind != AgentKind::IdeExtension {
        surfaces.push(SurfaceState {
            surface: Surface::Cli,
            state: resolve(binary.is_some(), &cli_roots),
            binary: binary.as_deref().map(paths::display),
            app: None,
            roots: cli_roots.clone(),
        });
    }

    // The desktop surface is probed at its own config location, which may be
    // entirely separate from the CLI's.
    if !agent.app.is_empty() || !agent.linux_app.is_empty() || !declared_desktop_roots.is_empty() {
        let surface = if agent.kind == AgentKind::IdeExtension {
            Surface::Ide
        } else {
            Surface::Desktop
        };
        surfaces.push(SurfaceState {
            surface,
            state: resolve(app.is_some(), &app_roots),
            binary: desktop_binary.as_deref().map(paths::display),
            app: app.as_deref().map(paths::display),
            roots: app_roots,
        });
    }

    // An IDE-hosted extension is its own surface beside the host editor: the
    // host's extension directory plus the versioned folder-name prefix. The
    // signal stays declarative in the registry, like every other path here.
    for signal in registry::IDE_EXTENSIONS
        .iter()
        .filter(|signal| signal.agent == agent.id && signal.host.applies_to(os))
    {
        let host = paths::root(signal.host.raw);
        let matched = registry::ide_extension_matches(signal, &host);
        let app_roots = roots_of(std::slice::from_ref(&signal.host), os);
        surfaces.push(SurfaceState {
            surface: Surface::Ide,
            state: if matched.is_empty() {
                InstallState::NotFound
            } else {
                InstallState::Installed
            },
            binary: None,
            app: matched.last().map(|path| paths::display(path)),
            roots: app_roots,
        });
    }

    // Neither a binary nor a bundle is named: the agent is visible only through
    // its configuration (an IDE extension's storage, say).
    if surfaces.is_empty() {
        let surface = if agent.kind == AgentKind::IdeExtension {
            Surface::Ide
        } else {
            Surface::Desktop
        };
        surfaces.push(SurfaceState {
            surface,
            state: resolve(binary.is_some(), &cli_roots),
            binary: binary.as_deref().map(paths::display),
            app: None,
            roots: cli_roots.clone(),
        });
    }

    let state = aggregate(&surfaces);

    // Union of every surface's roots, for callers that only need paths.
    let mut roots = cli_roots;
    for surface in &surfaces {
        for root in &surface.roots {
            if !roots.iter().any(|existing| existing.path == root.path) {
                roots.push(root.clone());
            }
        }
    }

    let primary_binary = surfaces.iter().find_map(|surface| surface.binary.clone());

    let usage_entry = usage.and_then(|usage| usage.by_agent.get(agent.id));

    let roles = agent.roles.to_vec();
    let is_orchestrator = roles.contains(&AgentRole::Orchestrator);
    let hosts = if is_orchestrator {
        Some(
            agent
                .hosts
                .iter()
                .map(|id| HostedAgent {
                    agent: (*id).to_string(),
                    state: HostState::Capable,
                    source: None,
                })
                .collect(),
        )
    } else {
        None
    };
    let no_own_counts = if is_orchestrator {
        let mut columns = Vec::new();
        if agent.mcp_owned.is_empty() {
            columns.push(CountColumn::Mcp);
        }
        if agent.skill_owned.is_empty() {
            columns.push(CountColumn::Skills);
        }
        if agent.provider_owned.is_empty() {
            columns.push(CountColumn::Providers);
        }
        if agent.plugin_owned.is_empty() {
            columns.push(CountColumn::Plugins);
        }
        if agent.hook_owned.is_empty() {
            columns.push(CountColumn::Hooks);
        }
        columns
    } else {
        Vec::new()
    };

    Agent {
        id: agent.id.to_string(),
        name: agent.name.to_string(),
        kind: agent.kind,
        discontinued: registry::discontinued(agent.id),
        roles,
        hosts,
        no_own_counts,
        state,
        binary: primary_binary,
        roots,
        surfaces,
        mcp_servers: Some(0),
        model_providers: None,
        skills: 0,
        plugins: None,
        hooks: None,
        mcp_shared: 0,
        skills_shared: 0,
        last_used: usage_entry.and_then(|u| u.last_used.clone()),
        sessions: usage_entry.and_then(|u| u.sessions),
        tokens: usage_entry.and_then(|u| u.tokens),
        cost_usd: usage_entry.and_then(|u| u.cost_usd),
    }
}

/// A discontinued product is listed only while some configuration for it still
/// exists. Its registry row then names leftover state; without that evidence the
/// row would be a row about nothing, so it is dropped rather than shown as absent.
fn listed(agent: &Agent) -> bool {
    !agent.discontinued || agent.roots.iter().any(|root| root.exists)
}

/// Detect every agent from one registry table (see `mcp::read_all`).
pub fn detect_all(tables: &registry::Merged, usage: Option<&UsageState>) -> Vec<Agent> {
    // One walk of the applications directories, however many agents look up an
    // entry in it.
    let catalog = desktop::Catalog::load();
    let os = platform::Os::current();
    let mut agents: Vec<Agent> = tables
        .agents()
        .iter()
        .map(|a| detect_in(a, usage, &catalog, Path::new("/Applications"), os))
        .filter(listed)
        .collect();
    // Installed first, then config-only, then absent; by name within a group.
    let rank = |s: InstallState| match s {
        InstallState::Installed => 0,
        InstallState::ConfigOnly => 1,
        InstallState::NotFound => 2,
    };
    agents.sort_by(|a, b| rank(a.state).cmp(&rank(b.state)).then(a.name.cmp(&b.name)));
    agents
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FreeMilk is a Mac Catalyst app with no CLI: its bundle and its data
    /// directory are the macOS signals, and neither installs it on Linux or
    /// Windows, where its paths do not apply. The same scratch home is used for
    /// every platform, so the scoping is what the test measures.
    #[test]
    fn freemilk_is_a_macos_desktop_install_and_absent_elsewhere() {
        let home = std::env::temp_dir().join(format!("atb-detect-freemilk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let data = home.join("Library/Application Support/FreeMilk");
        std::fs::create_dir_all(&data).unwrap();
        let apps = home.join("apps");
        let bundle = apps.join("FreeMilk.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>FreeMilk</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/FreeMilk"), "").unwrap();

        let catalog = crate::desktop::Catalog::from_dirs([]);
        let def = registry::agent("freemilk").expect("freemilk is a registry agent");
        crate::paths::with_home(&home, || {
            let surface = |agent: &Agent| {
                agent
                    .surfaces
                    .iter()
                    .find(|surface| surface.surface == Surface::Desktop)
                    .cloned()
                    .expect("a desktop surface")
            };

            let mac = detect_in(&def, None, &catalog, &apps, Os::Macos);
            assert_eq!(mac.state, InstallState::Installed);
            let mac_surface = surface(&mac);
            assert!(
                mac_surface
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("FreeMilk.app"))
            );
            assert!(
                mac_surface
                    .binary
                    .as_deref()
                    .is_some_and(|path| path.ends_with("MacOS/FreeMilk"))
            );

            // The same bundle and data directory on another platform: the row
            // declares macOS only, so neither signal applies there.
            for os in [Os::Linux, Os::Windows] {
                let other = detect_in(&def, None, &catalog, &apps, os);
                assert_eq!(
                    other.state,
                    InstallState::NotFound,
                    "freemilk installs nothing on {}",
                    os.label()
                );
                assert_eq!(surface(&other).state, InstallState::NotFound);
            }
        });

        // The data directory alone is the config-only state on macOS.
        std::fs::remove_dir_all(&bundle).unwrap();
        crate::paths::with_home(&home, || {
            let mac = detect_in(&def, None, &catalog, &apps, Os::Macos);
            assert_eq!(mac.state, InstallState::ConfigOnly);
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A desktop entry is the Linux install signal: one verified entry makes the
    /// desktop surface installed even though no `.app` bundle exists.
    #[test]
    fn a_verified_desktop_entry_reads_as_an_installed_desktop_app() {
        let dir = std::env::temp_dir().join(format!("atb-detect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("cherry.desktop"),
            "[Desktop Entry]\nName=Cherry Studio\nExec=/nowhere/Cherry\n",
        )
        .unwrap();

        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        let def = registry::agent("cherry").expect("cherry is a registry agent");
        let agent = detect_in(&def, None, &catalog, &apps, Os::Linux);

        assert_eq!(agent.state, InstallState::Installed);
        let surface = agent
            .surfaces
            .iter()
            .find(|surface| surface.surface == Surface::Desktop)
            .expect("a desktop surface");
        assert!(
            surface
                .app
                .as_deref()
                .is_some_and(|path| path.ends_with("cherry.desktop"))
        );
        assert_eq!(
            surface.binary, None,
            "an absent Exec target names no binary"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// OpenCode ships a desktop AppImage beside its CLI, and its entry is the
    /// only signal for that surface: without `linux_app` the row looked like a
    /// CLI-only install while the app was running.
    #[test]
    fn opencode_desktop_app_is_detected_from_its_entry() {
        let dir = std::env::temp_dir().join(format!("atb-detect-opencode-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("appimagekit_opencode.desktop"),
            "[Desktop Entry]\nName=OpenCode\n\
             Exec=\"/nowhere/appimaged\" wrap \"/nowhere/opencode-desktop.AppImage\" %U\n",
        )
        .unwrap();

        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        let def = registry::agent("opencode").expect("opencode is a registry agent");
        let agent = detect_in(&def, None, &catalog, &apps, Os::Linux);

        let surface = agent
            .surfaces
            .iter()
            .find(|surface| surface.surface == Surface::Desktop)
            .expect("a desktop surface");
        assert_eq!(surface.state, InstallState::Installed);
        assert!(
            surface
                .app
                .as_deref()
                .is_some_and(|path| path.ends_with("appimagekit_opencode.desktop"))
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Antigravity has four surfaces split across two rows: the App bundle is
    /// the desktop surface of `antigravity-cli` (the `agy` CLI row), and the
    /// IDE App bundle plus the VS Code extension are the two surfaces of
    /// `antigravity` (the Antigravity IDE row).
    #[test]
    fn antigravity_surfaces_are_detected_from_bundle_and_extension() {
        let dir =
            std::env::temp_dir().join(format!("atb-detect-antigravity-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        for (bundle_name, executable) in [
            ("Antigravity", "Antigravity"),
            ("Antigravity IDE", "Antigravity IDE"),
        ] {
            let bundle = apps.join(format!("{bundle_name}.app"));
            std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
            std::fs::write(
                bundle.join("Contents/Info.plist"),
                format!("<dict><key>CFBundleExecutable</key><string>{executable}</string></dict>"),
            )
            .unwrap();
            std::fs::write(bundle.join("Contents/MacOS").join(executable), "").unwrap();
        }
        std::fs::create_dir_all(home.join(".gemini/config")).unwrap();
        std::fs::create_dir_all(home.join(".vscode/extensions/google.google-antigravity-1.14.0"))
            .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        let ide = registry::agent("antigravity").expect("the IDE row");
        let cli = registry::agent("antigravity-cli").expect("the CLI row");
        let mut cli = cli.clone();
        cli.bins = &["~/.no-such-agy-bin"];
        crate::paths::with_home(&home, || {
            let ide = detect_in(&ide, None, &catalog, &apps, Os::Macos);
            let desktop = ide
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the IDE row has a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Antigravity IDE.app")),
                "{:?}",
                desktop.app
            );
            let extension = ide
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Ide)
                .expect("the IDE row has an IDE extension surface");
            assert_eq!(extension.state, InstallState::Installed);
            assert!(
                extension
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("google.google-antigravity-1.14.0")),
                "{:?}",
                extension.app
            );

            let cli = detect_in(&cli, None, &catalog, &apps, Os::Macos);
            let desktop = cli
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the CLI row has a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Antigravity.app")),
                "{:?}",
                desktop.app
            );
            let cli_surface = cli
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("the CLI row has a CLI surface");
            assert!(
                cli_surface.roots.iter().any(|root| root.label == ".gemini"),
                "{:?}",
                cli_surface.roots
            );
        });

        // Without the extension folder the IDE surface is absent, not unknown.
        let no_ext = dir.join("home-no-ext");
        std::fs::create_dir_all(no_ext.join(".gemini/config")).unwrap();
        crate::paths::with_home(&no_ext, || {
            let ide = detect_in(&ide, None, &catalog, &apps, Os::Macos);
            let extension = ide
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Ide)
                .expect("the IDE row still declares its extension surface");
            assert_eq!(extension.state, InstallState::NotFound);
            let desktop = ide
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the desktop surface is unaffected");
            assert_eq!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The macOS desktop app is a bundle in the applications directory, and its
    /// executable comes from `Info.plist`. OpenCode's entry was declared only on
    /// Linux, so a Mac running the app reported a CLI-only row.
    #[test]
    fn opencode_desktop_bundle_is_detected_on_macos() {
        let dir = std::env::temp_dir().join(format!("atb-detect-bundle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let apps = dir.join("apps");
        let bundle = apps.join("OpenCode.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>OpenCode</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/OpenCode"), "").unwrap();

        let catalog = crate::desktop::Catalog::from_dirs([]);
        let def = registry::agent("opencode").expect("opencode is a registry agent");
        let agent = detect_in(&def, None, &catalog, &apps, Os::Macos);

        let surface = agent
            .surfaces
            .iter()
            .find(|surface| surface.surface == Surface::Desktop)
            .expect("a desktop surface");
        assert_eq!(surface.state, InstallState::Installed);
        assert!(
            surface
                .app
                .as_deref()
                .is_some_and(|path| path.ends_with("OpenCode.app"))
        );
        assert!(
            surface
                .binary
                .as_deref()
                .is_some_and(|path| path.ends_with("MacOS/OpenCode"))
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A Mac bundle present in the applications directory is not a Linux
    /// installation: the platform the scan is for decides which signal counts.
    #[test]
    fn a_mac_bundle_does_not_install_a_linux_desktop_surface() {
        let dir = std::env::temp_dir().join(format!("atb-detect-os-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let apps = dir.join("apps");
        let bundle = apps.join("Cherry Studio.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>Cherry</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/Cherry"), "").unwrap();

        let catalog = crate::desktop::Catalog::from_dirs([]);
        let def = registry::agent("cherry").expect("cherry is a registry agent");
        let agent = detect_in(&def, None, &catalog, &apps, Os::Linux);
        let surface = agent
            .surfaces
            .iter()
            .find(|surface| surface.surface == Surface::Desktop)
            .expect("a desktop surface");
        assert_eq!(surface.app, None, "the macOS bundle is ignored on Linux");
        assert!(
            !surface
                .roots
                .iter()
                .any(|root| root.path.contains("Application Support"))
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The GitHub Copilot app is a desktop surface of the shared `copilot` row:
    /// a visible Linux entry or macOS bundle installs it, and on Windows its
    /// data directory alone shows it; the desktop roots stay separate from the
    /// shared `.copilot` CLI root.
    #[test]
    fn copilot_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("copilot").expect("copilot is a registry agent");

        // Linux: visible desktop entry.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-copilot-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        let entry = dir.join("appimagekit_copilot.desktop");
        std::fs::write(
            &entry,
            "[Desktop Entry]\nName=GitHub Copilot\nExec=\"/nowhere/appimaged\" wrap \"/nowhere/GitHub-Copilot.AppImage\" %U\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("appimagekit_copilot.desktop"))
            );
            assert_eq!(desktop.roots.len(), 1);
            assert_eq!(desktop.roots[0].path, "~/.local/share/com.github.githubapp");
            assert!(!desktop.roots[0].label.contains(".copilot"));
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert!(cli.roots.iter().any(|root| root.path == "~/.copilot"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // macOS: application bundle.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-copilot-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("GitHub Copilot.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>GitHub Copilot</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/GitHub Copilot"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("GitHub Copilot.app"))
            );
            assert!(desktop.roots.iter().any(|root| {
                root.path
                    .ends_with("Library/Application Support/com.github.githubapp")
            }));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: the data directory is the only evidence.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-copilot-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join("AppData/Roaming/com.github.githubapp/app-skills"))
            .unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::ConfigOnly);
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path.ends_with("AppData/Roaming/com.github.githubapp"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The Goose desktop app is the desktop surface of the shared `goose` row:
    /// a macOS bundle or Linux `Name=Goose` entry installs it, while a home
    /// with only the shared `~/.config/goose` stays config-only.
    #[test]
    fn goose_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("goose").expect("goose is a registry agent");

        // macOS: the Goose.app bundle in the applications directory.
        let dir = std::env::temp_dir().join(format!("atb-detect-goose-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("Goose.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>Goose</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/Goose"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Goose.app"))
            );
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path == "~/.local/share/goose")
            );
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path == "~/.local/state/goose")
            );
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert!(cli.roots.iter().any(|root| root.path == "~/.config/goose"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named Goose.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-goose-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("goose.desktop"),
            "[Desktop Entry]\nName=Goose\nExec=/usr/lib/goose/Goose %U\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("goose.desktop"))
            );
            assert_eq!(desktop.roots.len(), 2);
            assert!(
                desktop
                    .roots
                    .iter()
                    .all(|root| root.path != "~/.config/goose")
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Config only: the shared ~/.config/goose does not install the desktop
        // surface. `bins` is redirected to a missing path only to keep the
        // host PATH out of the test; the real row still declares `goose`.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-goose-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".config/goose")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(home.join(".config/goose/config.yaml"), "extensions: {}\n").unwrap();
        let mut config_only = def.clone();
        config_only.bins = &["~/.no-such-goose-bin"];
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&config_only, None, &catalog, &apps, Os::Linux);
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert_eq!(cli.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
            assert_eq!(agent.state, InstallState::ConfigOnly);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Windows has no bundle or desktop-entry signal, so the goose row still
    /// reports a desktop surface (the app exists there) but it grounds against
    /// the CLI's roots and never invents an installation.
    #[test]
    fn goose_reports_a_desktop_surface_on_windows() {
        let mut def = registry::agent("goose")
            .expect("goose is a registry agent")
            .clone();
        // Keep the host PATH out of the test, as the config-only case does.
        def.bins = &["~/.no-such-goose-bin"];
        let dir = std::env::temp_dir().join(format!("atb-detect-goose-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Windows);
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none(), "no bundle/entry signal on Windows");
            assert!(desktop.binary.is_none());
            assert_eq!(desktop.state, cli.state);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The gptme desktop app is the desktop surface of the shared `gptme` row:
    /// the macOS bundle and Linux desktop entry install it, Windows uses the
    /// app-config directory, and a config-only ~/.config/gptme stays config-only.
    #[test]
    fn gptme_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("gptme").expect("gptme is a registry agent");

        // Linux: visible desktop entry.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-gptme-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("gptme.desktop"),
            "[Desktop Entry]\nName=gptme\nExec=/nowhere/gptme %u\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("gptme.desktop"))
            );
            assert_eq!(desktop.roots.len(), 1);
            assert_eq!(desktop.roots[0].path, "~/.config/org.gptme.tauri");
            assert!(!desktop.roots[0].label.contains(".config/gptme"));
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert!(cli.roots.iter().any(|root| root.path == "~/.config/gptme"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: config-only ~/.config/gptme stays config-only. Point bins at a
        // missing path under the scratch home so a real gptme on the host PATH
        // cannot change the result without removing the Cli surface.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-gptme-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".config/gptme")).unwrap();
        std::fs::write(home.join(".config/gptme/config.toml"), "").unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        let mut config_only = def.clone();
        config_only.bins = &["~/.no-such-gptme-bin"];
        crate::paths::with_home(&home, || {
            let agent = detect_in(&config_only, None, &empty, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert_eq!(cli.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // macOS: application bundle.
        let dir = std::env::temp_dir().join(format!("atb-detect-gptme-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("gptme.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>gptme</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/gptme"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("gptme.app"))
            );
            assert!(desktop.roots.iter().any(|root| {
                root.path
                    .ends_with("Library/Application Support/org.gptme.tauri")
            }));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no bundle or desktop-entry signal is declared, and a
        // crash-log-only directory is not an install signal.
        let dir = std::env::temp_dir().join(format!("atb-detect-gptme-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join("AppData/Roaming/org.gptme.tauri")).unwrap();
        std::fs::write(
            home.join("AppData/Roaming/org.gptme.tauri/crash-log.jsonl"),
            "",
        )
        .unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::NotFound);
            assert!(
                desktop.roots.is_empty(),
                "no Windows desktop root is declared"
            );
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert!(cli.roots.is_empty(), "the .config root is Unix-only");
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Claude Desktop is the desktop surface of the `claude` row: the Linux
    /// beta entry `Name=Claude`, its `.config/Claude` root and the macOS
    /// `Claude.app` bundle install it; Windows has no app signal but its
    /// config root still detects the app.
    #[test]
    fn claude_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("claude").expect("claude is a registry agent");
        // Keep the host PATH out of every case; the real row keeps `claude`.
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-claude-bin"];

        // Linux: visible desktop entry named Claude.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-claude-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("com.anthropic.Claude.desktop"),
            "[Desktop Entry]\nName=Claude\nExec=/usr/bin/claude-desktop %U\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("com.anthropic.Claude.desktop"))
            );
            assert_eq!(desktop.roots.len(), 1);
            assert_eq!(desktop.roots[0].path, "~/.config/Claude");
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert!(cli.roots.iter().any(|root| root.path == "~/.claude"));
            assert_eq!(agent.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: a config-only ~/.config/Claude is the desktop surface's root.
        let dir = std::env::temp_dir().join(format!(
            "atb-detect-claude-linux-config-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".config/Claude")).unwrap();
        std::fs::write(
            home.join(".config/Claude/claude_desktop_config.json"),
            r#"{"mcpServers":{}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::ConfigOnly);
            assert_eq!(desktop.roots.len(), 1);
            assert_eq!(desktop.roots[0].path, "~/.config/Claude");
            assert_eq!(agent.state, InstallState::ConfigOnly);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // macOS: application bundle.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-claude-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("Claude.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>Claude</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/Claude"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Claude.app"))
            );
            assert_eq!(desktop.roots.len(), 1);
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path.ends_with("Library/Application Support/Claude"))
            );
            assert!(
                !desktop
                    .roots
                    .iter()
                    .any(|root| root.path.ends_with(".config/Claude"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no bundle or entry signal; the app data root detects it.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-claude-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join("AppData/Roaming/Claude")).unwrap();
        std::fs::write(
            home.join("AppData/Roaming/Claude/claude_desktop_config.json"),
            r#"{"mcpServers":{}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none(), "no bundle/entry signal on Windows");
            assert_eq!(desktop.state, InstallState::ConfigOnly);
            assert_eq!(desktop.roots.len(), 1);
            assert_eq!(desktop.roots[0].path, "~/AppData/Roaming/Claude");
            assert_eq!(agent.state, InstallState::ConfigOnly);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Vibe Desktop is the desktop surface of the single `vibe` row: its macOS
    /// bundle and Linux `Name=Vibe` entry install it, while a home with only
    /// the shared `~/.vibe` stays config-only and Windows has no desktop signal.
    #[test]
    fn vibe_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("vibe").expect("vibe is a registry agent");

        // Linux: visible desktop entry named Vibe.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-vibe-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("ai.mistral.lechat.desktop.desktop"),
            "[Desktop Entry]\nName=Vibe\nExec=/nowhere/le-chat-desktop %U\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("ai.mistral.lechat.desktop.desktop"))
            );
            assert_eq!(desktop.roots.len(), 1);
            assert_eq!(desktop.roots[0].path, "~/.config/le-chat-desktop");
            assert!(!desktop.roots[0].label.contains(".vibe"));
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert!(cli.roots.iter().any(|root| root.path == "~/.vibe"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: config-only ~/.vibe stays config-only. `bins` is redirected to
        // a missing path only to keep the host PATH out of the test; the real
        // row still declares `bins: &["vibe"]`.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-vibe-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".vibe")).unwrap();
        std::fs::write(home.join(".vibe/config.toml"), "").unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        let mut config_only = def.clone();
        config_only.bins = &["~/.no-such-vibe-bin"];
        crate::paths::with_home(&home, || {
            let agent = detect_in(&config_only, None, &empty, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert_eq!(cli.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // macOS: application bundle Vibe.app.
        let dir = std::env::temp_dir().join(format!("atb-detect-vibe-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("Vibe.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>Vibe</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/Vibe"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Vibe.app"))
            );
            assert!(desktop.roots.iter().any(|root| {
                root.path
                    .ends_with("Library/Application Support/le-chat-desktop")
            }));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no verified bundle, entry or app-only root is declared.
        let dir = std::env::temp_dir().join(format!("atb-detect-vibe-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        let mut windows = def.clone();
        windows.bins = &["~/.no-such-vibe-bin"];
        crate::paths::with_home(&home, || {
            let agent = detect_in(&windows, None, &empty, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
            assert!(desktop.roots.is_empty());
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn root(exists: bool) -> RootInfo {
        RootInfo {
            path: "~/.thing".into(),
            exists,
            label: ".thing".into(),
        }
    }

    fn surface(surface: Surface, state: InstallState) -> SurfaceState {
        SurfaceState {
            surface,
            state,
            binary: None,
            app: None,
            roots: Vec::new(),
        }
    }

    /// A broken symlink at a config root is visible to the user, so it reads as
    /// found: the same rule the scanners use.
    #[cfg(unix)]
    #[test]
    fn a_broken_symlink_root_is_found_not_absent() {
        let dir = std::env::temp_dir().join(format!("atb-detect-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let link = dir.join("root");
        std::os::unix::fs::symlink(dir.join("missing-target"), &link).unwrap();
        let raw: &'static str = Box::leak(link.to_str().unwrap().to_string().into_boxed_str());

        let roots = roots_of(&[crate::platform::common(raw)], Os::current());
        assert!(roots[0].exists, "a link that is there is not absent");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_present_binary_beats_an_absent_config() {
        assert_eq!(resolve(true, &[root(false)]), InstallState::Installed);
        assert_eq!(resolve(true, &[]), InstallState::Installed);
    }

    #[test]
    fn config_without_a_binary_is_config_only() {
        assert_eq!(resolve(false, &[root(true)]), InstallState::ConfigOnly);
        assert_eq!(resolve(false, &[root(false)]), InstallState::NotFound);
    }

    fn agent_with(discontinued: bool, root_exists: bool) -> Agent {
        Agent {
            id: "x".into(),
            name: "X".into(),
            kind: AgentKind::Cli,
            discontinued,
            roles: vec![AgentRole::Harness],
            hosts: None,
            no_own_counts: Vec::new(),
            state: InstallState::NotFound,
            binary: None,
            roots: vec![root(root_exists)],
            surfaces: Vec::new(),
            mcp_servers: Some(0),
            model_providers: None,
            skills: 0,
            plugins: None,
            hooks: None,
            mcp_shared: 0,
            skills_shared: 0,
            last_used: None,
            sessions: None,
            tokens: None,
            cost_usd: None,
        }
    }

    #[test]
    fn a_discontinued_agent_is_listed_only_while_its_configuration_exists() {
        // A current product is listed on every signal, including "not found".
        assert!(listed(&agent_with(false, false)));
        // A retired one is evidence: its leftover configuration, never its absence.
        assert!(listed(&agent_with(true, true)));
        assert!(!listed(&agent_with(true, false)));
    }

    /// The ChatGPT app is the Codex desktop app: its macOS data root proves a
    /// config-only install when the bundle is missing, and the bundle makes it
    /// installed with the root attached to the desktop surface.
    #[test]
    fn chatgpt_desktop_root_is_detected_on_macos() {
        let dir = std::env::temp_dir().join(format!("atb-detect-chatgpt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join("Library/Application Support/Codex/Default")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        let def = registry::agent("chatgpt").expect("chatgpt is a registry agent");

        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the ChatGPT desktop surface");
            assert_eq!(desktop.state, InstallState::ConfigOnly);
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| { root.path.ends_with("Library/Application Support/Codex") })
            );

            let bundle = apps.join("ChatGPT.app");
            std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
            std::fs::write(
                bundle.join("Contents/Info.plist"),
                "<dict><key>CFBundleExecutable</key><string>ChatGPT</string></dict>",
            )
            .unwrap();
            std::fs::write(bundle.join("Contents/MacOS/ChatGPT"), "").unwrap();
            let agent = detect_in(&def, None, &catalog, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::Installed);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the ChatGPT desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("ChatGPT.app"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Windsurf was renamed Devin Desktop: Devin.app and the Linux Name=Devin
    /// entry are its install signals, with new and legacy IDE data roots.
    #[test]
    fn devin_desktop_is_detected_from_its_bundle_and_linux_entry() {
        let dir = std::env::temp_dir().join(format!("atb-detect-devin-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join("Library/Application Support/Devin/User")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        let def = registry::agent("windsurf").expect("windsurf is a registry agent");

        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let ide = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Ide)
                .expect("the Devin Desktop IDE surface");
            assert_eq!(ide.state, InstallState::ConfigOnly);
            assert!(
                ide.roots
                    .iter()
                    .any(|root| root.path.ends_with("Library/Application Support/Devin"))
            );
            assert!(
                ide.roots
                    .iter()
                    .any(|root| root.path.ends_with("Library/Application Support/Windsurf"))
            );

            let bundle = apps.join("Devin.app");
            std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
            std::fs::write(
                bundle.join("Contents/Info.plist"),
                "<dict><key>CFBundleExecutable</key><string>Devin</string></dict>",
            )
            .unwrap();
            std::fs::write(bundle.join("Contents/MacOS/Devin"), "").unwrap();
            let agent = detect_in(&def, None, &catalog, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::Installed);
            let ide = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Ide)
                .expect("the Devin Desktop IDE surface");
            assert_eq!(ide.state, InstallState::Installed);
            assert!(
                ide.app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Devin.app"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        let dir =
            std::env::temp_dir().join(format!("atb-detect-devin-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".config/Devin/User")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("devin-desktop.desktop"),
            "[Desktop Entry]\nName=Devin\nExec=/usr/share/devin-desktop/devin-desktop %F\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::Installed);
            let ide = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Ide)
                .expect("the Devin Desktop IDE surface");
            assert_eq!(ide.state, InstallState::Installed);
            assert!(
                ide.app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("devin-desktop.desktop"))
            );
            assert!(
                ide.roots
                    .iter()
                    .any(|root| root.path.ends_with(".config/Devin"))
            );
            assert!(
                ide.roots
                    .iter()
                    .any(|root| root.path.ends_with(".config/Windsurf"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// OpenClaw desktop companions share ~/.openclaw with the CLI: the macOS
    /// bundle and Linux `Name=OpenClaw` entry install them, while a shared
    /// config root or an app-only data root stays config-only.
    #[test]
    fn openclaw_desktop_companions_are_detected_from_bundle_entry_and_roots() {
        let def = registry::agent("openclaw").expect("openclaw is a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-openclaw-bin"];

        // macOS: shared ~/.openclaw is config-only; the app-only data root is
        // enough for the desktop surface to show config-only as well.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-openclaw-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".openclaw")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the OpenClaw desktop surface");
            assert_eq!(desktop.state, InstallState::NotFound);

            std::fs::create_dir_all(home.join("Library/Application Support/OpenClaw")).unwrap();
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the OpenClaw desktop surface");
            assert_eq!(desktop.state, InstallState::ConfigOnly);
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path.ends_with("Library/Application Support/OpenClaw"))
            );

            let bundle = apps.join("OpenClaw.app");
            std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
            std::fs::write(
                bundle.join("Contents/Info.plist"),
                "<dict><key>CFBundleExecutable</key><string>openclaw</string></dict>",
            )
            .unwrap();
            std::fs::write(bundle.join("Contents/MacOS/openclaw"), "").unwrap();
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::Installed);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the OpenClaw desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("OpenClaw.app"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named OpenClaw.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-openclaw-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("OpenClaw.desktop"),
            "[Desktop Entry]\nName=OpenClaw\nExec=/usr/bin/openclaw-desktop\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the OpenClaw desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("OpenClaw.desktop"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no bundle or entry signal; the Hub data root is config-only.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-openclaw-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join("AppData/Roaming/OpenClawTray")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the OpenClaw desktop surface");
            assert!(desktop.app.is_none(), "no bundle/entry signal on Windows");
            assert_eq!(desktop.state, InstallState::ConfigOnly);
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path.ends_with("AppData/Roaming/OpenClawTray"))
            );
            assert_eq!(agent.state, InstallState::ConfigOnly);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The Factory desktop app shares ~/.factory with the Droid CLI: its macOS
    /// bundle and Linux `Name=Factory` entry install it, while a shared config
    /// root or an app-only data root stays config-only.
    #[test]
    fn factory_desktop_app_is_detected_from_bundle_entry_and_roots() {
        let def = registry::agent("factory").expect("factory is a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-factory-bin"];

        // macOS: shared ~/.factory stays on the CLI surface; the bundle
        // installs the desktop surface, with its verified app-only roots.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-factory-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".factory")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the Factory desktop surface");
            assert_eq!(desktop.state, InstallState::NotFound);

            let bundle = apps.join("Factory.app");
            std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
            std::fs::write(
                bundle.join("Contents/Info.plist"),
                "<dict><key>CFBundleExecutable</key><string>Factory</string></dict>",
            )
            .unwrap();
            std::fs::write(bundle.join("Contents/MacOS/Factory"), "").unwrap();
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::Installed);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the Factory desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Factory.app"))
            );
            assert!(desktop.roots.iter().any(|root| {
                root.path
                    .ends_with("Library/Application Support/ai.factory.desktop")
            }));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named Factory, with its app-only root.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-factory-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".config/Factory")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("factory-desktop.desktop"),
            "[Desktop Entry]\nName=Factory\nExec=/usr/lib/factory-desktop/factory-desktop %U\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the Factory desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("factory-desktop.desktop"))
            );
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path.ends_with(".config/Factory"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no bundle or entry signal and no verified app-only root.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-factory-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".factory")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the Factory desktop surface");
            assert!(desktop.app.is_none(), "no bundle/entry signal on Windows");
            assert!(
                desktop.roots.is_empty(),
                "no Windows desktop root is declared"
            );
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert_eq!(cli.state, InstallState::ConfigOnly);
            assert_eq!(agent.state, InstallState::ConfigOnly);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The Amp desktop app shares ~/.config/amp and ~/.local/share/amp with
    /// the CLI: its macOS bundle and Linux `Name=Amp` entry install it, while
    /// the Linux app-only root stays a config-only signal.
    #[test]
    fn amp_desktop_app_is_detected_from_bundle_entry_and_root() {
        let def = registry::agent("amp").expect("amp is a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-amp-bin"];

        // macOS: shared ~/.config/amp stays on the CLI surface; the bundle
        // installs the desktop surface.
        let dir = std::env::temp_dir().join(format!("atb-detect-amp-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".config/amp")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the Amp desktop surface");
            assert_eq!(desktop.state, InstallState::NotFound);

            let bundle = apps.join("Amp.app");
            std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
            std::fs::write(
                bundle.join("Contents/Info.plist"),
                "<dict><key>CFBundleExecutable</key><string>Amp</string></dict>",
            )
            .unwrap();
            std::fs::write(bundle.join("Contents/MacOS/Amp"), "").unwrap();
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::Installed);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the Amp desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Amp.app"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: an app-only root is config-only; the entry makes it installed.
        let dir = std::env::temp_dir().join(format!("atb-detect-amp-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".config/amp-desktop/logs")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the Amp desktop surface");
            assert_eq!(desktop.state, InstallState::ConfigOnly);
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path.ends_with(".config/amp-desktop"))
            );
        });
        std::fs::write(
            dir.join("amp-desktop.desktop"),
            "[Desktop Entry]\nName=Amp\nExec=/opt/amp/amp-desktop %U\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the Amp desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("amp-desktop.desktop"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no bundle or entry signal and no app-only root.
        let dir = std::env::temp_dir().join(format!("atb-detect-amp-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".config/amp")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("the Amp desktop surface");
            assert!(desktop.app.is_none(), "no bundle/entry signal on Windows");
            assert!(
                desktop.roots.is_empty(),
                "no Windows desktop root is declared"
            );
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert_eq!(cli.state, InstallState::ConfigOnly);
            assert_eq!(agent.state, InstallState::ConfigOnly);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// LM Studio and Bionic share the LM Studio home. That same root must
    /// detect a config-only install on every platform, not only when the app
    /// bundle or desktop entry exists.
    #[test]
    fn lmstudio_and_bionic_shared_home_is_config_only_on_every_platform() {
        let dir = std::env::temp_dir().join(format!("atb-detect-lmstudio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".lmstudio/apps/bionic/.internal")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        for os in [Os::Macos, Os::Linux, Os::Windows] {
            crate::paths::with_home(&home, || {
                for id in ["lmstudio", "bionic"] {
                    let def = registry::agent(id).expect("a registry agent");
                    let agent = detect_in(&def, None, &catalog, &apps, os);
                    assert_eq!(
                        agent.state,
                        InstallState::ConfigOnly,
                        "{id} on {}",
                        os.label()
                    );
                    let desktop = agent
                        .surfaces
                        .iter()
                        .find(|surface| surface.surface == Surface::Desktop)
                        .expect("a desktop surface");
                    assert_eq!(desktop.state, InstallState::ConfigOnly);
                }
            });
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn aggregate_reports_installed_when_either_surface_is() {
        let both = [
            surface(Surface::Cli, InstallState::Installed),
            surface(Surface::Desktop, InstallState::NotFound),
        ];
        assert_eq!(aggregate(&both), InstallState::Installed);

        let config_only = [
            surface(Surface::Cli, InstallState::ConfigOnly),
            surface(Surface::Desktop, InstallState::NotFound),
        ];
        assert_eq!(aggregate(&config_only), InstallState::ConfigOnly);

        let none = [surface(Surface::Desktop, InstallState::NotFound)];
        assert_eq!(aggregate(&none), InstallState::NotFound);
    }

    /// Interpreter (Interpreter Workstation) is the desktop surface of the
    /// `openinterpreter` row: its macOS bundle and Linux `Name=Interpreter`
    /// entry install it while the shared ~/.openinterpreter stays config-only.
    #[test]
    fn interpreter_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("openinterpreter").expect("a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-openinterpreter-bin"];

        // macOS: application bundle Interpreter.app.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-interpreter-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("Interpreter.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>Interpreter</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/Interpreter"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Interpreter.app"))
            );
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path == "~/.openinterpreter")
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named Interpreter.
        let dir = std::env::temp_dir().join(format!(
            "atb-detect-interpreter-linux-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("interpreter.desktop"),
            "[Desktop Entry]\nName=Interpreter\nExec=/usr/bin/interpreter-desktop\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("interpreter.desktop"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: config-only ~/.openinterpreter is not a desktop install.
        let dir = std::env::temp_dir().join(format!(
            "atb-detect-interpreter-config-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".openinterpreter")).unwrap();
        std::fs::write(home.join(".openinterpreter/config.toml"), "").unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no verified bundle or entry signal.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-interpreter-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none());
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Cursor was renamed Grok Build: the `cursor` row declares Grok Build.app
    /// and Name=Grok Build, while the shared ~/.cursor stays config-only.
    #[test]
    fn grok_build_desktop_is_detected_from_its_bundle_and_entry() {
        let def = registry::agent("cursor").expect("cursor is a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-cursor-bin"];

        // macOS: application bundle Grok Build.app.
        let dir = std::env::temp_dir().join(format!("atb-detect-groks-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("Grok Build.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>grok-build</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/grok-build"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Grok Build.app"))
            );
            assert!(desktop.roots.iter().any(|root| root.path == "~/.cursor"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named Grok Build.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-groks-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("grok-build.desktop"),
            "[Desktop Entry]\nName=Grok Build\nExec=/usr/bin/grok-build %U\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("grok-build.desktop"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // macOS/Linux config-only: ~/.cursor/mcp.json is not a bundle.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-groks-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".cursor")).unwrap();
        std::fs::write(home.join(".cursor/mcp.json"), "{}").unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Macos);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no verified bundle or entry signal.
        let dir = std::env::temp_dir().join(format!("atb-detect-groks-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none());
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The DeepSeek Harness desktop app is the desktop surface of the
    /// `deepseek-harness` row and shares ~/.dsh with the CLI.
    #[test]
    fn deepseek_harness_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("deepseek-harness").expect("a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-deepseek-bin"];

        // macOS: application bundle DeepSeek Harness.app.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-deepseek-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("DeepSeek Harness.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>DeepSeek Harness</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/DeepSeek Harness"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("DeepSeek Harness.app"))
            );
            assert!(desktop.roots.iter().any(|root| root.path == "~/.dsh"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named DeepSeek Harness.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-deepseek-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("deepseek-harness.desktop"),
            "[Desktop Entry]\nName=DeepSeek Harness\nExec=/opt/DeepSeek Harness/deepseek-harness\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("deepseek-harness.desktop"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: config-only ~/.dsh/settings.yaml is not a desktop install.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-deepseek-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".dsh")).unwrap();
        std::fs::write(home.join(".dsh/settings.yaml"), "").unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no verified bundle or entry signal.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-deepseek-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none());
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Jcode Desktop is the desktop surface of the `jcode` row: its macOS
    /// bundle and Linux `Name=Jcode` entry install it while ~/.jcode stays
    /// config-only.
    #[test]
    fn jcode_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("jcode").expect("jcode is a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-jcode-bin"];

        // macOS: application bundle Jcode.app.
        let dir = std::env::temp_dir().join(format!("atb-detect-jcode-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("Jcode.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>jcode</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/jcode"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Jcode.app"))
            );
            assert!(desktop.roots.iter().any(|root| root.path == "~/.jcode"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named Jcode.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-jcode-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("jcode.desktop"),
            "[Desktop Entry]\nName=Jcode\nExec=jcode-desktop\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("jcode.desktop"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: config-only ~/.jcode/mcp.json is not a desktop install.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-jcode-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".jcode")).unwrap();
        std::fs::write(home.join(".jcode/mcp.json"), "{}").unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no verified bundle or entry signal.
        let dir = std::env::temp_dir().join(format!("atb-detect-jcode-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none());
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// WorkBuddy Code (formerly CodeBuddy) installs WorkBuddy Code.app and
    /// Name=WorkBuddy Code on the `codebuddy` row and shares ~/.codebuddy.
    #[test]
    fn workbuddy_code_ide_is_detected_from_bundle_and_entry() {
        let def = registry::agent("codebuddy").expect("codebuddy is a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-codebuddy-bin"];

        // macOS: application bundle WorkBuddy Code.app.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-workbuddy-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("WorkBuddy Code.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>WorkBuddy Code</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/WorkBuddy Code"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("WorkBuddy Code.app"))
            );
            assert!(desktop.roots.iter().any(|root| root.path == "~/.codebuddy"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named WorkBuddy Code.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-workbuddy-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("workbuddy-code.desktop"),
            "[Desktop Entry]\nName=WorkBuddy Code\nExec=/opt/workbuddy-code/workbuddy-code\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("workbuddy-code.desktop"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: config-only ~/.codebuddy/.mcp.json is not a desktop install.
        let dir = std::env::temp_dir().join(format!(
            "atb-detect-workbuddy-config-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".codebuddy")).unwrap();
        std::fs::write(home.join(".codebuddy/.mcp.json"), "{}").unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no verified bundle or entry signal.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-workbuddy-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none());
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Kimi Code Desktop is the desktop surface of the `kimi` row: its macOS
    /// bundle and Linux `Name=Kimi Code` entry install it, and its app-only UI
    /// state roots are macOS and Windows only.
    #[test]
    fn kimi_code_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("kimi").expect("kimi is a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-kimi-bin"];

        // macOS: application bundle Kimi Code.app with its app-only UI root.
        let dir = std::env::temp_dir().join(format!("atb-detect-kimi-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("Kimi Code.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>kimi-code</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/kimi-code"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Kimi Code.app"))
            );
            assert!(desktop.roots.iter().any(|root| {
                root.path
                    .ends_with("Library/Application Support/kimi-code-app")
            }));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named Kimi Code. No Linux app-only root
        // is declared, so the desktop surface has no roots; the shared
        // ~/.kimi-code stays on the CLI surface.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-kimi-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("kimi-code.desktop"),
            "[Desktop Entry]\nName=Kimi Code\nExec=kimi-code\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("kimi-code.desktop"))
            );
            assert!(
                desktop.roots.is_empty(),
                "no Linux app-only root is declared"
            );
            let cli = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Cli)
                .expect("a CLI surface");
            assert!(cli.roots.iter().any(|root| root.path == "~/.kimi-code"));
            assert!(cli.roots.iter().any(|root| root.path == "~/.kimi"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: config-only ~/.kimi-code/mcp.json is not a desktop install.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-kimi-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".kimi-code")).unwrap();
        std::fs::write(home.join(".kimi-code/mcp.json"), "{}").unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no bundle or entry signal; the app-only root is config-only.
        let dir = std::env::temp_dir().join(format!("atb-detect-kimi-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none());
            assert_ne!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path.ends_with("AppData/Roaming/kimi-code-app"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Poolside Assistant for desktop is a macOS app on the `poolside` row and
    /// shares ~/.config/poolside with the CLI; Linux and Windows have no
    /// desktop surface.
    #[test]
    fn poolside_desktop_app_is_detected_on_macos() {
        let def = registry::agent("poolside").expect("poolside is a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-poolside-bin"];

        // macOS: application bundle Poolside.app.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-poolside-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("Poolside.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>Poolside</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/Poolside"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Poolside.app"))
            );
            assert!(
                desktop
                    .roots
                    .iter()
                    .any(|root| root.path == "~/.config/poolside")
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: no desktop app, so no desktop surface; a config-only
        // ~/.config/poolside stays CLI-only.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-poolside-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".config/poolside")).unwrap();
        std::fs::write(home.join(".config/poolside/settings.yaml"), "").unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none());
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no desktop app or bundle signal.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-poolside-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none());
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Qwen Code Desktop is the desktop surface of the `qwen` row: its macOS
    /// bundle and Linux `Name=Qwen Code Desktop` entry install it while
    /// ~/.qwen stays config-only.
    #[test]
    fn qwen_code_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("qwen").expect("qwen is a registry agent");
        let mut no_bin = def.clone();
        no_bin.bins = &["~/.no-such-qwen-bin"];

        // macOS: application bundle Qwen Code Desktop.app.
        let dir = std::env::temp_dir().join(format!("atb-detect-qwen-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("Qwen Code Desktop.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>qwen-code-desktop</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/qwen-code-desktop"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Qwen Code Desktop.app"))
            );
            assert!(desktop.roots.iter().any(|root| root.path == "~/.qwen"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named Qwen Code Desktop.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-qwen-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("qwen-code-desktop.desktop"),
            "[Desktop Entry]\nName=Qwen Code Desktop\nExec=qwen-code-desktop\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("qwen-code-desktop.desktop"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: config-only ~/.qwen/settings.json is not a desktop install.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-qwen-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".qwen")).unwrap();
        std::fs::write(home.join(".qwen/settings.json"), "{}").unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no verified bundle or entry signal.
        let dir = std::env::temp_dir().join(format!("atb-detect-qwen-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&no_bin, None, &empty, &apps, Os::Windows);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none());
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Intent is an orchestrator desktop app: `Intent.app` on macOS and
    /// `Name=Intent` on Linux install it, while `~/.intent` alone stays
    /// config-only and Windows has no verified bundle or entry signal.
    #[test]
    fn intent_desktop_surfaces_are_detected_on_each_platform() {
        let def = registry::agent("intent").expect("intent is a registry agent");

        // macOS: application bundle Intent.app.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-intent-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        let bundle = apps.join("Intent.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(
            bundle.join("Contents/Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>Intent</string></dict>",
        )
        .unwrap();
        std::fs::write(bundle.join("Contents/MacOS/Intent"), "").unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Macos);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("Intent.app"))
            );
            assert!(desktop.roots.iter().any(|root| root.path == "~/.intent"));
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: visible desktop entry named Intent.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-intent-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            dir.join("intent.desktop"),
            "[Desktop Entry]\nName=Intent\nExec=intent %U\n",
        )
        .unwrap();
        let catalog = crate::desktop::Catalog::from_dirs([dir.clone()]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &catalog, &apps, Os::Linux);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_eq!(desktop.state, InstallState::Installed);
            assert!(
                desktop
                    .app
                    .as_deref()
                    .is_some_and(|path| path.ends_with("intent.desktop"))
            );
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Linux: config-only ~/.intent is not a desktop install.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-intent-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".intent/skills")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &empty, &apps, Os::Linux);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();

        // Windows: no verified bundle or entry signal; ~/.intent stays config-only.
        let dir =
            std::env::temp_dir().join(format!("atb-detect-intent-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let apps = dir.join("apps");
        std::fs::create_dir_all(home.join(".intent")).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        let empty = crate::desktop::Catalog::from_dirs([]);
        crate::paths::with_home(&home, || {
            let agent = detect_in(&def, None, &empty, &apps, Os::Windows);
            assert_eq!(agent.state, InstallState::ConfigOnly);
            let desktop = agent
                .surfaces
                .iter()
                .find(|surface| surface.surface == Surface::Desktop)
                .expect("a desktop surface");
            assert!(desktop.app.is_none());
            assert_ne!(desktop.state, InstallState::Installed);
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
