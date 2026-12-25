//! One skill's `SKILL.md`, and the record of where it was installed from.
//!
//! The interface never reads a file itself: it asks for this and renders what it
//! gets. The text is not a config being edited, so nothing is redacted; a skill
//! is a document the user installed and can open in any editor.

use crate::model::{BuiltInSkill, InstallCheck, InstallSource};
use crate::paths;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
pub struct SkillManifest {
    /// The `SKILL.md` that was read, as the user writes the home directory.
    pub file: String,
    pub name: String,
    /// Frontmatter as written, in file order, so a field this build does not
    /// know is still shown instead of dropped. `name` above is the one field a
    /// viewer needs on its own; the rest is presented, not interpreted.
    pub fields: Vec<ManifestField>,
    /// The markdown after the frontmatter block.
    pub body: String,
    /// Where the install record says it came from; absent when nothing recorded
    /// it, which is the normal case for a hand-made or plugin-installed skill.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed_from: Option<InstallSource>,
    /// What the record lets this build say about the files. The sheet asks the
    /// same question as the panel, so it cannot claim "installed from X" alone
    /// while the panel marks the skill as changed or unverified.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_check: Option<InstallCheck>,
    /// The agent whose installation ships this skill. Set only for a built-in:
    /// there is no record to show, and saying which agent carries it is the
    /// true answer where "no install record" would read as an unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub built_in: Option<ManifestBuiltIn>,
}

#[derive(Debug, Serialize)]
pub struct ManifestBuiltIn {
    /// Registry id of the agent that ships it.
    pub agent: String,
}

#[derive(Debug, Serialize)]
pub struct ManifestField {
    pub key: String,
    pub value: String,
}

/// Read the manifest of the copy at `path`, plus its install record.
pub fn read(path: &str) -> Result<SkillManifest, crate::error::CoreError> {
    let sheet = match super::sheet_at(path) {
        Ok(found) => found,
        // A skill the agent ships has no copy in the scan, so it is not found
        // among them: the declared built-in sources are the other place it can
        // sit, and its panel offers the same button.
        Err(not_a_copy) => match built_in_at(path) {
            Some(built) => return read_shipped(&built).map_err(crate::error::CoreError::Refused),
            None => return Err(not_a_copy),
        },
    };
    read_found(sheet).map_err(crate::error::CoreError::Refused)
}

fn read_found(sheet: super::SkillSheet) -> Result<SkillManifest, String> {
    let super::SkillSheet {
        name: scanned,
        copy,
        hub,
    } = sheet;
    if copy.broken {
        return Err(format!(
            "{} is a broken link; there is no SKILL.md to read",
            copy.dir
        ));
    }
    let file = paths::expand(&copy.real_path).join("SKILL.md");
    let text = fs::read_to_string(&file)
        .map_err(|error| format!("cannot read {}: {error}", paths::display(&file)))?;
    let (fields, body) = split_frontmatter(&text);
    // The frontmatter name is what the file calls itself; the scanned name is
    // the fallback when the file has none.
    let name = fields
        .iter()
        .find(|entry| entry.key == "name")
        .map(|entry| entry.value.clone())
        .unwrap_or_else(|| scanned.clone());
    // The scan keys its fact by the directory name; the sheet shows the name
    // the file calls itself. Either key finds the same record, and the scan's
    // key wins so a mismatch cannot make the two views disagree.
    let mut installs = install_lock();
    let installed_from = installs.remove(&scanned).or_else(|| installs.remove(&name));
    let install_check = installed_from
        .as_ref()
        .map(|source| super::check_install(source, hub.as_deref()));
    Ok(SkillManifest {
        file: paths::display(&file),
        name,
        fields,
        body,
        installed_from,
        install_check,
        built_in: None,
    })
}

/// The vendor entry whose directory this is, when the directory is one of the
/// declared built-in sources. Read through the same reader the Skills table
/// uses, so only a directory it calls built in can open this way.
fn built_in_at(path: &str) -> Option<BuiltInSkill> {
    let wanted = paths::expand(path);
    super::read_builtin()
        .skills
        .into_iter()
        .find(|skill| paths::expand(&skill.dir) == wanted)
}

/// A shipped skill's document. Nothing was installed, so there is no record and
/// no verdict: the sheet names the agent that carries it instead of claiming
/// nothing knows where it came from.
fn read_shipped(built: &BuiltInSkill) -> Result<SkillManifest, String> {
    let file = paths::expand(&built.dir).join("SKILL.md");
    let text = fs::read_to_string(&file)
        .map_err(|error| format!("cannot read {}: {error}", paths::display(&file)))?;
    let (fields, body) = split_frontmatter(&text);
    let name = fields
        .iter()
        .find(|entry| entry.key == "name")
        .map(|entry| entry.value.clone())
        .unwrap_or_else(|| built.name.clone());
    Ok(SkillManifest {
        file: paths::display(&file),
        name,
        fields,
        body,
        installed_from: None,
        install_check: None,
        built_in: Some(ManifestBuiltIn {
            agent: built.agent.clone(),
        }),
    })
}

/// Split a document into its frontmatter fields and its markdown body. A file
/// with no frontmatter is all body; nothing is invented for it. A continuation
/// line (indented under a key) stays with that key so a list value is not cut
/// in half.
fn split_frontmatter(text: &str) -> (Vec<ManifestField>, String) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = text.strip_prefix("---") else {
        return (Vec::new(), text.to_string());
    };
    let Some(end) = rest.find("\n---") else {
        return (Vec::new(), text.to_string());
    };
    let block = &rest[..end];
    let after = &rest[end + 4..];
    // One line break belongs to the closing `---`; any more are the blank line
    // a writer leaves under it. A document starts at its first real line.
    let body = after
        .strip_prefix("\r\n")
        .or_else(|| after.strip_prefix('\n'))
        .unwrap_or(after)
        .trim_start_matches(['\n', '\r'])
        .to_string();

    let mut fields: Vec<ManifestField> = Vec::new();
    for line in block.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if indented && !fields.is_empty() {
            let last = fields.last_mut().expect("a field was pushed");
            if !last.value.is_empty() {
                last.value.push('\n');
            }
            last.value.push_str(trimmed);
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        fields.push(ManifestField {
            key: key.trim().to_string(),
            value: value.trim().trim_matches(['"', '\'']).trim().to_string(),
        });
    }
    (fields, body)
}

/// The home fallback of the global install record. `npx skills add` writes one
/// entry per installed name here, unless `$XDG_STATE_HOME` moves it. A skill
/// copied by hand, or installed by a plugin marketplace, has no entry, and that
/// is unknown rather than guessed from the directory.
const INSTALL_LOCK: &str = "~/.agents/.skill-lock.json";

/// The record as a whole, keyed by installed name. A scan reads it once for
/// every skill, and the manifest reader asks the same function, so the panel
/// and the sheet cannot show different sources for one skill.
///
/// The installer picks its file the same way: `$XDG_STATE_HOME/skills/` when
/// the variable is set, otherwise the home path. Both are read here, XDG first,
/// so a leftover file in the other place cannot hide an install, and the entry
/// the installer would have just written wins for a name that is in both.
pub fn install_lock() -> BTreeMap<String, InstallSource> {
    install_lock_at(&install_lock_paths())
}

/// The installer's candidates, in its order. An empty variable is unset, which
/// is how the installer reads it too.
fn install_lock_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(root) = std::env::var_os("XDG_STATE_HOME").filter(|value| !value.is_empty()) {
        paths.push(PathBuf::from(root).join("skills").join(".skill-lock.json"));
    }
    paths.push(paths::expand(INSTALL_LOCK));
    paths
}

/// Merge records in the order given: the first entry for a name wins, and a
/// missing or unreadable file is skipped rather than emptying the record.
fn install_lock_at(files: &[PathBuf]) -> BTreeMap<String, InstallSource> {
    let mut out = BTreeMap::new();
    for file in files {
        let Some(entries) = fs::read_to_string(file)
            .ok()
            .and_then(|text| install_lock_from(&text))
        else {
            continue;
        };
        for (name, source) in entries {
            out.entry(name).or_insert(source);
        }
    }
    out
}

fn install_lock_from(text: &str) -> Option<BTreeMap<String, InstallSource>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let skills = value.get("skills")?.as_object()?;
    let mut out = BTreeMap::new();
    for (name, entry) in skills {
        let text_of = |key: &str| {
            entry
                .get(key)
                .and_then(|value| value.as_str())
                .map(str::to_string)
        };
        // An entry with no source names nothing to show, so it is not an answer.
        if let Some(source) = text_of("source") {
            out.insert(
                name.clone(),
                InstallSource {
                    source,
                    commit: text_of("commit"),
                    skill_path: text_of("skillPath"),
                    // Project locks and older global locks hold this; a v3
                    // global lock holds a git tree hash instead, which names a
                    // folder upstream and cannot be checked against these files.
                    computed_hash: text_of("computedHash"),
                    skill_folder_hash: text_of("skillFolderHash"),
                },
            );
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_and_body_are_split() {
        let text = "---\nname: demo\ndescription: \"Does a thing\"\nlicense: MIT\n---\n\n# Demo\n\nText.\n";
        let (fields, body) = split_frontmatter(text);
        assert_eq!(
            fields
                .iter()
                .map(|field| field.key.as_str())
                .collect::<Vec<_>>(),
            ["name", "description", "license"]
        );
        assert_eq!(fields[1].value, "Does a thing");
        assert_eq!(body, "# Demo\n\nText.\n");
    }

    /// A value written as an indented list stays with its key instead of
    /// becoming an unknown field of its own.
    #[test]
    fn a_nested_value_stays_with_its_key() {
        let text =
            "---\nname: demo\ndescription: one\nmetadata:\n  author: me\n  site: x\n---\nbody\n";
        let (fields, body) = split_frontmatter(text);
        assert_eq!(fields.len(), 3, "{fields:?}");
        assert_eq!(fields[2].key, "metadata");
        assert_eq!(fields[2].value, "author: me\nsite: x");
        assert_eq!(body, "body\n");
    }

    /// A shipped skill opens its own SKILL.md: the panel's Show button points at
    /// a directory the scan does not hold as a copy, and that directory is in a
    /// declared built-in source. The sheet then says which agent carries it, not
    /// that no install record was found.
    #[test]
    fn a_shipped_skill_opens_without_an_install_record() {
        let home =
            std::env::temp_dir().join(format!("atb-builtin-manifest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let dir = home.join(".codex/skills/.system/demo");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            "---\nname: demo\ndescription: A shipped one\n---\n# Demo\n",
        )
        .unwrap();

        let manifest = crate::paths::with_home(&home, || read(&crate::paths::display(&dir)))
            .expect("a built-in opens");
        assert_eq!(manifest.name, "demo");
        assert_eq!(manifest.body, "# Demo\n");
        assert!(manifest.installed_from.is_none());
        assert!(manifest.install_check.is_none());
        assert_eq!(
            manifest.built_in.as_ref().map(|built| built.agent.as_str()),
            Some("codex")
        );

        // A directory outside the declared sources still says it is not a copy.
        let stray = crate::paths::with_home(&home, || {
            read(&crate::paths::display(&home.join("elsewhere")))
        });
        assert!(
            stray
                .unwrap_err()
                .to_string()
                .starts_with("no skill copy at")
        );

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_file_without_frontmatter_is_all_body() {
        let (fields, body) = split_frontmatter("# just markdown\n");
        assert!(fields.is_empty());
        assert_eq!(body, "# just markdown\n");
    }

    /// The installer reads `$XDG_STATE_HOME/skills/.skill-lock.json` when the
    /// variable is set and falls back to `~/.agents`. Both are read here, XDG
    /// first: a leftover home file cannot hide an install, and the record the
    /// installer would have just written wins for a name that is in both.
    #[test]
    fn the_xdg_record_comes_first_and_the_home_record_fills_the_gaps() {
        let dir = std::env::temp_dir().join(format!("atb-lock-order-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let xdg = dir.join("xdg.json");
        let home = dir.join("home.json");
        fs::write(
            &xdg,
            r#"{"version":3,"skills":{"shared":{"source":"xdg/one"}}}"#,
        )
        .unwrap();
        fs::write(
            &home,
            r#"{"version":2,"skills":{"shared":{"source":"home/one"},"only_home":{"source":"home/two"}}}"#,
        )
        .unwrap();

        let merged = install_lock_at(&[xdg, home.clone()]);
        assert_eq!(merged["shared"].source, "xdg/one");
        assert_eq!(merged["only_home"].source, "home/two");

        // A missing file is skipped, not fatal.
        let merged = install_lock_at(&[dir.join("absent.json"), home]);
        assert_eq!(merged["shared"].source, "home/one");

        let _ = fs::remove_dir_all(&dir);
    }

    /// The install record is a lock file field for field; an entry that names no
    /// source is not an answer.
    #[test]
    fn the_install_record_is_read_from_the_lock() {
        let lock = r#"{"version": 2, "skills": {
            "find-skills": {
                "source": "vercel-labs/skills",
                "sourceType": "github",
                "sourceUrl": "https://github.com/vercel-labs/skills.git",
                "ref": "main",
                "commit": "57217cf86ba38148a57af9e90d14a4c049558330",
                "skillPath": "skills/find-skills/SKILL.md",
                "computedHash": "14ad5f957e52425793e98b49f23cdde27af5f6ccac573b51d58ebdcf6bcb3898"
            },
            "nameless": { "sourceType": "local" }
        }}"#;

        let all = install_lock_from(lock).expect("the file parses");
        let source = all.get("find-skills").expect("the entry is there");
        assert_eq!(source.source, "vercel-labs/skills");
        assert_eq!(
            source.commit.as_deref(),
            Some("57217cf86ba38148a57af9e90d14a4c049558330")
        );
        assert_eq!(
            source.skill_path.as_deref(),
            Some("skills/find-skills/SKILL.md")
        );
        assert!(
            source.computed_hash.is_some(),
            "the hash is kept to compare"
        );

        assert!(!all.contains_key("nameless"), "no source is not an entry");
        assert!(!all.contains_key("not-installed"));
        assert!(install_lock_from("not json").is_none());
    }
}
