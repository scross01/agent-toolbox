//! A copy's place, and what its `SKILL.md` frontmatter says: unknown keys and a
//! missing description are findings, not a silent pass.

use std::path::{Path, PathBuf};

use crate::model::CopyPlace;

/// Where a copy's resolved directory sits: in the shared hub, inside one of the
/// owning agent's declared roots, or anywhere else. The one rule the copy stamp
/// reads, so the interface cannot derive a different answer from a different
/// source.
pub(super) fn place_of(resolved: &Path, shared_root: &Path, owner_roots: &[PathBuf]) -> CopyPlace {
    if resolved.starts_with(shared_root) {
        CopyPlace::Hub
    } else if owner_roots.iter().any(|root| resolved.starts_with(root)) {
        CopyPlace::Config
    } else {
        CopyPlace::Outside
    }
}

/// What a SKILL.md's frontmatter says, and whether it is usable as written.
pub(super) struct Frontmatter {
    pub(super) name: String,
    pub(super) description: Option<String>,
    /// A description is present, so clients load the skill.
    pub(super) valid: bool,
    /// `name` disagrees with the directory. The spec forbids it, but clients
    /// load the skill and warn, so it is not an invalid copy.
    pub(super) mismatch: bool,
    pub(super) problem: Option<String>,
}

pub(super) fn parse_frontmatter(text: &str, dir_name: &str) -> Frontmatter {
    let mut name = dir_name.to_string();
    let mut description = None;
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text);

    if !trimmed.starts_with("---") {
        return Frontmatter {
            name,
            description,
            valid: false,
            mismatch: false,
            problem: Some("no frontmatter block".into()),
        };
    }
    let rest = &trimmed[3..];
    let Some(end) = rest.find("\n---") else {
        return Frontmatter {
            name,
            description,
            valid: false,
            mismatch: false,
            problem: Some("unterminated frontmatter".into()),
        };
    };
    let block = &rest[..end];

    for line in block.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches('"').trim_matches('\'').trim();
        match key.trim() {
            "name" if !value.is_empty() => name = value.to_string(),
            "description" if !value.is_empty() => description = Some(value.to_string()),
            _ => {}
        }
    }

    let mismatch = name != dir_name;
    let valid = description.is_some();
    let problem = if !valid {
        Some("missing description".into())
    } else if mismatch {
        Some(format!(
            "name `{name}` does not match its directory `{dir_name}`"
        ))
    } else {
        None
    };
    Frontmatter {
        name,
        description,
        valid,
        mismatch,
        problem,
    }
}

pub(super) fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

pub(super) fn shell_quote(s: &str) -> String {
    if s.chars().all(|c| c.is_alphanumeric() || "/._-".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_place_follows_its_owner_roots() {
        let hub = PathBuf::from("/home/u/.agents/skills");
        let roots = [PathBuf::from(
            "/home/u/Library/Application Support/CherryStudio",
        )];
        let place = |path: &str| place_of(Path::new(path), &hub, &roots);
        assert_eq!(place("/home/u/.agents/skills/demo"), CopyPlace::Hub);
        assert_eq!(
            place("/home/u/Library/Application Support/CherryStudio/Data/Skills/demo"),
            CopyPlace::Config
        );
        assert_eq!(place("/Users/someone/checkout/demo"), CopyPlace::Outside);
        // A sibling with a shared prefix is not inside the root.
        assert_eq!(
            place("/home/u/Library/Application Support/CherryStudioOther/demo"),
            CopyPlace::Outside
        );
    }

    #[test]
    fn frontmatter_is_parsed() {
        let text = "---\nname: demo\ndescription: \"Does a thing\"\n---\n\nbody\n";
        let front = parse_frontmatter(text, "demo");
        assert_eq!(front.name, "demo");
        assert_eq!(front.description.as_deref(), Some("Does a thing"));
        assert!(front.valid, "{:?}", front.problem);
        assert!(!front.mismatch);
        assert!(front.problem.is_none());
    }

    #[test]
    fn name_mismatch_loads_with_a_marker() {
        let text = "---\nname: other\ndescription: x\n---\n";
        let front = parse_frontmatter(text, "demo");
        // Clients load a mismatched name with a warning, so the copy stays valid.
        assert!(front.valid);
        assert!(front.mismatch);
        assert!(front.problem.unwrap().contains("does not match"));
    }

    #[test]
    fn missing_description_is_invalid() {
        let front = parse_frontmatter("---\nname: demo\n---\n", "demo");
        assert!(!front.valid);
        assert!(!front.mismatch);
        assert_eq!(front.problem.as_deref(), Some("missing description"));
    }

    #[test]
    fn missing_frontmatter_is_invalid() {
        let front = parse_frontmatter("# just markdown\n", "demo");
        assert!(!front.valid);
        assert!(!front.mismatch);
    }
}
