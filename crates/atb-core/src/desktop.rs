//! XDG desktop entries: Linux's counterpart to a macOS `.app` bundle.
//!
//! GNOME, KDE, flatpak and snapd all surface an application the same way — by
//! exporting a `.desktop` file into an XDG applications directory — so one
//! filesystem walk covers every distribution mechanism with no daemon. Walking
//! `$HOME` for `.AppImage` files instead costs seconds and reports updater
//! caches, pending updates and build tools as applications.

use std::path::{Path, PathBuf};

/// One launcher, as declared by its `[Desktop Entry]` group.
pub struct Entry {
    /// The `.desktop` file, for provenance.
    pub file: PathBuf,
    /// `Name=`, the label the desktop menu shows.
    pub name: String,
    /// `Exec=` resolved to a file that exists, when it names one.
    pub exec: Option<PathBuf>,
}

/// The applications directories to read, honouring `$XDG_DATA_HOME` and
/// `$XDG_DATA_DIRS`. Flatpak exports into the latter and snapd into
/// `/var/lib/snapd/desktop`, so both arrive through this one list.
pub fn search_dirs() -> Vec<PathBuf> {
    dirs_from(
        std::env::var("XDG_DATA_HOME").ok().as_deref(),
        std::env::var("XDG_DATA_DIRS").ok().as_deref(),
    )
}

fn dirs_from(data_home: Option<&str>, data_dirs: Option<&str>) -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = Vec::new();
    bases.push(match data_home {
        Some(raw) if !raw.is_empty() => PathBuf::from(raw),
        _ => crate::paths::home().join(".local/share"),
    });
    match data_dirs {
        Some(raw) if !raw.is_empty() => {
            bases.extend(
                raw.split(':')
                    .filter(|part| !part.is_empty())
                    .map(PathBuf::from),
            );
        }
        _ => bases.extend([
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ]),
    }

    let mut dirs: Vec<PathBuf> = Vec::new();
    for base in bases {
        let dir = base.join("applications");
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Every entry the given directories declare, read once so a scan walks the
/// filesystem a single time however many agents it looks up.
pub struct Catalog {
    entries: Vec<Entry>,
}

impl Catalog {
    pub fn load() -> Catalog {
        Catalog::from_dirs(search_dirs())
    }

    /// Read every `*.desktop` file in these applications directories. A missing
    /// or unreadable directory is skipped: an absent source is not an error.
    pub fn from_dirs(dirs: impl IntoIterator<Item = PathBuf>) -> Catalog {
        let mut entries = Vec::new();
        for dir in dirs {
            let Ok(read) = std::fs::read_dir(&dir) else {
                continue;
            };
            for item in read.flatten() {
                let path = item.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("desktop") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let Some(parsed) = parse(&text) else {
                    continue;
                };
                entries.push(Entry {
                    file: path,
                    name: parsed.name,
                    exec: resolve(parsed.exec.as_deref()),
                });
            }
        }
        Catalog { entries }
    }

    /// The first entry whose `Name=` matches, case-insensitively. Earlier
    /// directories win, so a user's entry shadows a system one.
    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
    }
}

struct Parsed {
    name: String,
    exec: Option<String>,
}

/// Read the keys of the `[Desktop Entry]` group and nothing else.
///
/// The other groups are actions and handlers — an AppImage's file carries
/// `Move to Trash`, `Extract to AppDir` and friends, each with its own `Name=`
/// and `Exec=`. Reading those would report "Move to Trash" as an application.
fn parse(text: &str) -> Option<Parsed> {
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut visible = true;
    let mut in_entry = false;

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            // `Name[de]=` is a translation and must not win over the plain key.
            "Name" if name.is_none() => name = Some(value.to_string()),
            "Exec" if exec.is_none() => exec = Some(value.to_string()),
            // Neither is shown in the menu: a URL handler, a removed install
            // whose file outlived it, or an action target.
            "NoDisplay" | "Hidden" if value == "true" => visible = false,
            _ => {}
        }
    }

    if !visible {
        return None;
    }
    Some(Parsed { name: name?, exec })
}

/// The program a desktop entry launches, when it names a file that exists.
///
/// Field codes (`%U`, `%f`) and bare flags are dropped. A bare command name is
/// not resolved: it would name whatever wrapper is first on `$PATH`, which is
/// not necessarily the application. appimaged prefixes its entries with
/// `appimaged wrap <real AppImage>`, so the wrapped program is the one named.
/// An AppImage mounts itself under `/tmp/.mount_*` while it runs, so a file
/// inside that mount is never the install and is passed over.
fn resolve(exec: Option<&str>) -> Option<PathBuf> {
    let tokens = tokenize(exec?);
    // appimaged prefixes its entries with `appimaged wrap <real AppImage>`, so
    // the wrapped program leads the candidates.
    let wrapped = tokens
        .iter()
        .position(|token| token == "wrap")
        .and_then(|at| tokens.get(at + 1));

    wrapped
        .into_iter()
        .chain(tokens.iter())
        .filter(|token| !token.starts_with('%'))
        .map(Path::new)
        .find(|path| path.is_absolute() && path.is_file() && !in_appimage_mount(path))
        .map(Path::to_path_buf)
}

/// The mount a running AppImage extracts itself into. The directory goes away
/// with the app, so it names nothing a scan could report as the install.
fn in_appimage_mount(path: &Path) -> bool {
    // The mount name carries a random suffix, so the check is on the text: a
    // `Path::starts_with` compares whole components and would miss it.
    path.to_str()
        .is_some_and(|text| text.starts_with("/tmp/.mount_"))
}

/// Split an `Exec=` value into arguments, honouring single and double quotes,
/// which a path with spaces always carries.
fn tokenize(exec: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;

    for ch in exec.chars() {
        match quote {
            Some(open) if ch == open => quote = None,
            Some(_) => {
                current.push(ch);
                started = true;
            }
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
                started = true;
            }
            None if ch.is_whitespace() => {
                if started {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => {
                current.push(ch);
                started = true;
            }
        }
    }
    if started {
        tokens.push(current);
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Tests may not touch the developer's real applications directories, so
    /// every one that reads files writes them into a scratch directory.
    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("atb-desktop-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn applications_directories_follow_xdg_data_dirs() {
        let dirs = dirs_from(
            Some("/home/u/.local/share"),
            Some("/usr/share:/home/u/.local/share:/var/lib/flatpak/exports/share"),
        );
        assert_eq!(
            dirs,
            vec![
                PathBuf::from("/home/u/.local/share/applications"),
                PathBuf::from("/usr/share/applications"),
                PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            ]
        );
    }

    #[test]
    fn unset_xdg_variables_fall_back_to_the_standard_directories() {
        let dirs = dirs_from(None, None);
        assert_eq!(
            dirs,
            vec![
                crate::paths::home().join(".local/share/applications"),
                PathBuf::from("/usr/local/share/applications"),
                PathBuf::from("/usr/share/applications"),
            ]
        );
    }

    #[test]
    fn desktop_actions_are_not_a_second_application() {
        let text = "[Desktop Entry]\n\
                    Type=Application\n\
                    Name=Cherry Studio\n\
                    Exec=\"/apps/appimaged\" wrap \"/apps/cherry.AppImage\" %U\n\
                    [Desktop Action trash]\n\
                    Name=Move to Trash\n\
                    Exec=gio trash \"/apps/cherry.AppImage\"\n";
        let parsed = parse(text).expect("the entry is declared");
        assert_eq!(parsed.name, "Cherry Studio");
        assert_eq!(
            parsed.exec.as_deref(),
            Some("\"/apps/appimaged\" wrap \"/apps/cherry.AppImage\" %U")
        );
    }

    #[test]
    fn a_localised_name_does_not_beat_the_plain_one() {
        let text = "[Desktop Entry]\nName[de]=Kirschstudio\nName=Cherry Studio\n";
        assert_eq!(parse(text).unwrap().name, "Cherry Studio");
    }

    #[test]
    fn an_entry_without_a_name_is_not_an_application() {
        assert!(parse("[Desktop Entry]\nExec=/usr/bin/thing\n").is_none());
    }

    #[test]
    fn no_display_and_hidden_entries_are_skipped() {
        assert!(parse("[Desktop Entry]\nName=URL handler\nNoDisplay=true\n").is_none());
        assert!(parse("[Desktop Entry]\nName=Removed\nHidden=true\n").is_none());
        assert!(parse("[Desktop Entry]\nName=Shown\nNoDisplay=false\n").is_some());
    }

    #[test]
    fn a_quoted_exec_resolves_past_field_codes() {
        let dir = scratch("quoted");
        let app = dir.join("Cherry Studio.AppImage");
        fs::write(&app, "").unwrap();

        let exec = format!("\"{}\" %U", app.display());
        assert_eq!(resolve(Some(&exec)), Some(app.clone()));

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_appimaged_wrapper_resolves_to_the_wrapped_application() {
        let dir = scratch("wrap");
        let wrapper = dir.join("appimaged.AppImage");
        let app = dir.join("cherry.AppImage");
        fs::write(&wrapper, "").unwrap();
        fs::write(&app, "").unwrap();

        let exec = format!("\"{}\" wrap \"{}\" %U", wrapper.display(), app.display());
        assert_eq!(resolve(Some(&exec)), Some(app.clone()));

        fs::remove_dir_all(&dir).unwrap();
    }

    /// A running AppImage mounts itself under `/tmp/.mount_*`, and an entry may
    /// name a file inside that mount. That file leaves with the app, so `resolve`
    /// passes it over: the AppImage is the install, not its contents.
    #[test]
    fn an_appimage_mount_is_not_the_install() {
        assert!(in_appimage_mount(Path::new(
            "/tmp/.mount_OpenCode3fA2/usr/bin/opencode-desktop"
        )));
        assert!(!in_appimage_mount(Path::new(
            "/home/u/Applications/OpenCode.AppImage"
        )));
    }

    #[test]
    fn an_exec_pointing_at_nothing_names_no_program() {
        assert_eq!(resolve(Some("/tmp/atb-not-here/Cherry")), None);
        // A bare command would resolve to a wrapper on $PATH, not the app.
        assert_eq!(resolve(Some("gio trash %U")), None);
        assert_eq!(resolve(None), None);
    }

    #[test]
    fn a_catalog_finds_entries_by_name_and_skips_hidden_ones() {
        let dir = scratch("catalog");
        fs::write(
            dir.join("cherry.desktop"),
            "[Desktop Entry]\nName=Cherry Studio\nExec=/nowhere/Cherry\n",
        )
        .unwrap();
        fs::write(
            dir.join("handler.desktop"),
            "[Desktop Entry]\nName=Cherry Studio Handler\nNoDisplay=true\nExec=/nowhere/h\n",
        )
        .unwrap();
        fs::write(dir.join("notes.txt"), "not a desktop file").unwrap();

        let catalog = Catalog::from_dirs([dir.clone()]);

        let found = catalog.find("cherry studio").expect("matched by name");
        assert_eq!(found.name, "Cherry Studio");
        assert_eq!(found.exec, None, "an absent Exec target is not a binary");
        assert!(catalog.find("Cherry Studio Handler").is_none());

        fs::remove_dir_all(&dir).unwrap();
    }
}
