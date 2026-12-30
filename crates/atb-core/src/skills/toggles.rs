//! The per-app off-switches: name lists in JSON and YAML, Claude Code's
//! `skillOverrides`, Codex's ordered `[[skills.config]]` rules and Mistral Vibe's
//! filter lists, with the pattern matcher they share.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::jsonc;
use crate::model::SkillCopy;
use crate::paths;

/// What one settings file says: the names it switches off, Codex's ordered
/// rules (which name a skill or a path), and Vibe's pattern lists.
#[derive(Default)]
pub(super) struct ToggleRead {
    pub(super) names: BTreeSet<String>,
    pub(super) rules: Vec<ToggleRule>,
    pub(super) allow: Vec<Pattern>,
    pub(super) deny: Vec<Pattern>,
    /// Whole directories the app switches off, as the registry writes them
    /// (`~/.codex/skills`): every skill loaded only from one of them is off.
    pub(super) hubs: Vec<String>,
}

/// One Mistral Vibe skill filter: an exact name, a glob (`*`, `?`, `[...]`), or
/// a `re:` regex. Vibe matches the filter against the skill's name.
pub(super) enum Pattern {
    Exact(String),
    Glob(String),
    Regex(regex::Regex),
}

impl Pattern {
    fn parse(raw: &str) -> Result<Pattern, String> {
        if let Some(body) = raw.strip_prefix("re:") {
            return regex::Regex::new(body)
                .map(Pattern::Regex)
                .map_err(|e| format!("`{raw}` is not a valid regex: {e}"));
        }
        if raw.contains(['*', '?', '[']) {
            return Ok(Pattern::Glob(raw.to_string()));
        }
        Ok(Pattern::Exact(raw.to_string()))
    }

    fn matches(&self, name: &str) -> bool {
        match self {
            Pattern::Exact(want) => want == name,
            Pattern::Glob(glob) => glob_match(glob, name),
            Pattern::Regex(re) => re.is_match(name),
        }
    }
}

fn glob_match(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    glob_here(&pattern, &name)
}

fn glob_here(pattern: &[char], name: &[char]) -> bool {
    let Some(&first) = pattern.first() else {
        return name.is_empty();
    };
    match first {
        '*' => (0..=name.len()).any(|i| glob_here(&pattern[1..], &name[i..])),
        '?' => !name.is_empty() && glob_here(&pattern[1..], &name[1..]),
        '[' => {
            if name.is_empty() {
                return false;
            }
            let Some((matched, used)) = class_match(pattern, name[0]) else {
                // An unterminated class is a literal `[`.
                return name[0] == '[' && glob_here(&pattern[1..], &name[1..]);
            };
            matched && glob_here(&pattern[used..], &name[1..])
        }
        other => name.first() == Some(&other) && glob_here(&pattern[1..], &name[1..]),
    }
}

/// A `[...]` class at the start of `pattern`: does `c` match it, and how many
/// characters does the class use? `None` means the class never closes.
fn class_match(pattern: &[char], c: char) -> Option<(bool, usize)> {
    let close = pattern.iter().position(|&ch| ch == ']')?;
    if close == 1 {
        return Some((false, close + 1));
    }
    let mut negated = false;
    let mut i = 1;
    if pattern[1] == '!' || pattern[1] == '^' {
        negated = true;
        i = 2;
    }
    let mut hit = false;
    while i < close {
        if i + 2 < close && pattern[i + 1] == '-' {
            if pattern[i] <= c && c <= pattern[i + 2] {
                hit = true;
            }
            i += 3;
        } else {
            if c == pattern[i] {
                hit = true;
            }
            i += 1;
        }
    }
    Some((hit != negated, close + 1))
}

impl ToggleRead {
    pub(super) fn from_names(names: BTreeSet<String>) -> Self {
        Self {
            names,
            ..Self::default()
        }
    }
}

/// One Codex `[[skills.config]]` table. The app applies the tables in order, so
/// the last one that matches a skill decides whether it is on or off.
pub(super) struct ToggleRule {
    name: Option<String>,
    /// The copy directory the table names, canonicalised like a copy's
    /// provenance.
    path: Option<String>,
    enabled: bool,
}

impl ToggleRule {
    fn matches(&self, name: &str, dirs: &[&str]) -> bool {
        self.name.as_deref() == Some(name)
            || self
                .path
                .as_deref()
                .is_some_and(|path| dirs.contains(&path))
    }
}

/// One agent's off-switches: names, matched as written or in any letter case
/// where the app does that, ordered rules (Codex), and pattern lists (Vibe).
#[derive(Default)]
pub(super) struct ToggleSet {
    pub(super) names: BTreeSet<String>,
    pub(super) rules: Vec<ToggleRule>,
    pub(super) allow: Vec<Pattern>,
    pub(super) deny: Vec<Pattern>,
    pub(super) hubs: Vec<String>,
    pub(super) ignore_case: bool,
}

impl ToggleSet {
    fn names(&self, name: &str) -> bool {
        self.names.contains(name) || (self.ignore_case && self.names.contains(&name.to_lowercase()))
    }
}

/// The names an app's settings list as switched off. A missing key means the app
/// has no opinion; a key in another shape is an error, so an unreadable setting
/// is reported as unknown rather than as "everything is on".
pub(super) fn read_disabled(raw: &str, key: &str) -> Result<BTreeSet<String>, String> {
    let value: serde_json::Value = serde_yaml_ng::from_str(raw).map_err(|e| e.to_string())?;
    names_from_value(jsonc::dotted_get(&value, key)?, key)
}

/// The names a JSON settings file lists as switched off. A missing key is no
/// opinion; a key in another shape is unknown, so an unreadable setting is
/// reported as unknown rather than as "everything is on".
pub(super) fn read_json_names(raw: &str, key: &str) -> Result<BTreeSet<String>, String> {
    let value = jsonc::parse_jsonc(raw)?;
    names_from_value(jsonc::dotted_get(&value, key)?, key)
}

/// The other apps' skill directories Bionic has opted into. Every known
/// directory absent from the list is switched off, and a missing list means the
/// default empty list: all of them are off.
pub(super) fn read_enabled_hubs(
    raw: &str,
    key: &str,
    known: &[&'static str],
) -> Result<ToggleRead, String> {
    let value = jsonc::parse_jsonc(raw)?;
    let enabled = match jsonc::dotted_get(&value, key)? {
        None | Some(serde_json::Value::Null) => BTreeSet::new(),
        Some(serde_json::Value::Array(items)) => {
            let mut set = BTreeSet::new();
            for item in items {
                let Some(path) = item.as_str() else {
                    return Err(format!(
                        "`{key}` is present but not a list of skill directories"
                    ));
                };
                let trimmed = path.trim().trim_end_matches('/');
                if !trimmed.is_empty() {
                    set.insert(paths::display(&paths::expand(trimmed)));
                }
            }
            set
        }
        _ => {
            return Err(format!(
                "`{key}` is present but not a list of skill directories"
            ));
        }
    };
    let mut read = ToggleRead::default();
    for hub in known {
        if !enabled.contains(*hub) {
            read.hubs.push((*hub).to_string());
        }
    }
    Ok(read)
}

/// The names in the value a dotted key reached: null is "no opinion", a list is
/// the names, anything else is unknown.
fn names_from_value(
    value: Option<&serde_json::Value>,
    key: &str,
) -> Result<BTreeSet<String>, String> {
    let Some(value) = value else {
        return Ok(BTreeSet::new());
    };
    match value {
        serde_json::Value::Null => Ok(BTreeSet::new()),
        serde_json::Value::Array(items) => {
            let mut names = BTreeSet::new();
            for item in items {
                let Some(name) = item.as_str() else {
                    return Err(format!("`{key}` is present but not a list of skill names"));
                };
                names.insert(name.to_string());
            }
            Ok(names)
        }
        _ => Err(format!("`{key}` is present but not a list of skill names")),
    }
}

/// Claude Code's `skillOverrides` maps a skill name to a visibility word. Only
/// `off` removes the skill; `on`, `name-only` and `user-invocable-only` keep it
/// reachable. A word outside the documented set is unknown, not "on".
pub(super) fn read_skill_overrides(raw: &str, key: &str) -> Result<BTreeSet<String>, String> {
    let value = jsonc::parse_jsonc(raw)?;
    let Some(root) = value.as_object() else {
        return Err(format!("`{key}` is not under a mapping"));
    };
    let Some(overrides) = root.get(key) else {
        return Ok(BTreeSet::new());
    };
    let Some(overrides) = overrides.as_object() else {
        return Err(format!(
            "`{key}` is present but not a mapping of skill names"
        ));
    };
    let mut off = BTreeSet::new();
    for (name, word) in overrides {
        let Some(word) = word.as_str() else {
            return Err(format!("`{key}.{name}` is not a visibility word"));
        };
        match word {
            "off" => {
                off.insert(name.clone());
            }
            "on" | "name-only" | "user-invocable-only" => {}
            other => {
                return Err(format!(
                    "`{key}.{name}` is `{other}`, which is not a known visibility word"
                ));
            }
        }
    }
    Ok(off)
}

/// Codex names a skill by its `SKILL.md` or by its directory. Both resolve to
/// the copy directory the scan reports, canonicalised and displayed the same
/// way.
fn toggle_dir(raw: &str) -> String {
    let expanded = paths::expand(raw);
    let resolved = fs::canonicalize(&expanded).unwrap_or(expanded);
    let dir = if resolved.file_name().is_some_and(|name| name == "SKILL.md") {
        resolved.parent().map(Path::to_path_buf).unwrap_or(resolved)
    } else {
        resolved
    };
    paths::display(&dir)
}

/// Vibe's two skill lists. A missing key stays apart from an empty list,
/// because an agent file that sets `enabled_skills = []` overrides a global
/// allow-list while a file that omits the key inherits it.
#[derive(Default)]
struct VibeLists {
    allow: Option<Vec<Pattern>>,
    deny: Option<Vec<Pattern>>,
}

impl VibeLists {
    fn into_toggle_read(self) -> ToggleRead {
        ToggleRead {
            allow: self.allow.unwrap_or_default(),
            deny: self.deny.unwrap_or_default(),
            ..ToggleRead::default()
        }
    }

    /// Each list the default agent's file sets replaces the global one; a list
    /// it omits is inherited.
    fn overridden_by(self, agent: VibeLists) -> ToggleRead {
        ToggleRead {
            allow: agent.allow.or(self.allow).unwrap_or_default(),
            deny: agent.deny.or(self.deny).unwrap_or_default(),
            ..ToggleRead::default()
        }
    }
}

/// Mistral Vibe keeps `disabled_skills` and `enabled_skills` as top-level TOML
/// arrays of filters. A non-empty `enabled_skills` is an allow-list; otherwise
/// `disabled_skills` is the deny-list. A key in another shape, or a filter that
/// is not a valid regex, is unknown rather than "nothing is switched off".
fn parse_vibe_lists(raw: &str) -> Result<VibeLists, String> {
    let doc: toml_edit::DocumentMut = raw
        .parse()
        .map_err(|_e: toml_edit::TomlError| "the file does not parse as TOML".to_string())?;
    let mut lists = VibeLists::default();
    for (key, allow) in [("enabled_skills", true), ("disabled_skills", false)] {
        let Some(item) = doc.get(key) else {
            continue;
        };
        let Some(list) = item.as_array() else {
            return Err(format!(
                "`{key}` is present but not a list of skill patterns"
            ));
        };
        let mut patterns = Vec::new();
        for value in list.iter() {
            let Some(raw) = value.as_str() else {
                return Err(format!("`{key}` holds a pattern that is not a string"));
            };
            patterns.push(Pattern::parse(raw)?);
        }
        if allow {
            lists.allow = Some(patterns);
        } else {
            lists.deny = Some(patterns);
        }
    }
    Ok(lists)
}

/// `config.toml` names the agent Vibe runs when `--agent` is not passed. An
/// agent file ignores this key, as Vibe does.
fn parse_default_agent(raw: &str) -> Result<Option<String>, String> {
    let doc: toml_edit::DocumentMut = raw
        .parse()
        .map_err(|_e: toml_edit::TomlError| "the file does not parse as TOML".to_string())?;
    match doc.get("default_agent") {
        Some(item) => match item.as_str() {
            Some(name) => Ok(Some(name.to_string())),
            None => Err("`default_agent` is present but not an agent name".into()),
        },
        None => Ok(None),
    }
}

/// Vibe also lets the agent it runs by default override both lists in
/// `~/.vibe/agents/<default_agent>.toml`. That file is read, key by key, so a
/// deny list there does not leave the skill looking on when it is off. Another
/// named agent's file is not read: it would switch the skill off for the app
/// when only that agent skips it.
pub(super) fn read_vibe_filters(config_path: &Path, raw: &str) -> Result<ToggleRead, String> {
    let global = parse_vibe_lists(raw)?;
    let configured = parse_default_agent(raw)?;
    let name = configured.as_deref().unwrap_or("default");
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!(
            "`default_agent` names `{name}`, which is not an agent file name"
        ));
    }
    let agent_path = config_path
        .parent()
        .unwrap_or(Path::new("."))
        .join("agents")
        .join(format!("{name}.toml"));
    if !paths::exists(&agent_path) {
        return Ok(global.into_toggle_read());
    }
    let display = paths::display(&agent_path);
    let text = fs::read_to_string(&agent_path).map_err(|e| format!("{display}: {e}"))?;
    let agent = parse_vibe_lists(&text).map_err(|e| format!("{display}: {e}"))?;
    Ok(global.overridden_by(agent))
}

/// Codex's `[[skills.config]]`: each table names a skill by `name` or by the
/// path of its `SKILL.md` (a directory works too) and switches it off unless
/// `enabled` is true or absent. Tables are kept in order, because Codex applies
/// them in order and the last match wins. A table that names neither, or the
/// key in another shape, is unknown rather than "nothing is switched off".
pub(super) fn read_codex_skill_config(raw: &str, key: &str) -> Result<ToggleRead, String> {
    let doc: toml_edit::DocumentMut = raw
        .parse()
        .map_err(|_e: toml_edit::TomlError| "the file does not parse as TOML".to_string())?;
    let (head, tail) = key.split_once('.').unwrap_or((key, ""));
    let Some(top) = doc.get(head) else {
        return Ok(ToggleRead::default());
    };
    let wrong = || format!("`{key}` is present but not a list of skill settings");
    let Some(table) = top.as_table_like() else {
        return Err(wrong());
    };
    let Some(item) = table.get(tail) else {
        return Ok(ToggleRead::default());
    };
    let Some(entries) = item.as_array_of_tables() else {
        return Err(wrong());
    };

    let mut read = ToggleRead::default();
    for entry in entries.iter() {
        let path = entry.get("path").and_then(|item| item.as_str());
        let name = entry.get("name").and_then(|item| item.as_str());
        if path.is_none() && name.is_none() {
            return Err(format!("an entry in `{key}` has neither `name` nor `path`"));
        }
        let enabled = entry
            .get("enabled")
            .and_then(|item| item.as_bool())
            .unwrap_or(true);
        read.rules.push(ToggleRule {
            name: name.map(str::to_string),
            path: path.map(toggle_dir),
            enabled,
        });
    }
    Ok(read)
}

/// FreeMilk's `off` list: each id is `<source>/<path>` or a bare name. A
/// `claude` or `codex` id names one copy by its home-relative path, so a
/// switch on one hub's copy leaves another hub's copy alone; any other id
/// names a skill by its last path component.
pub(super) fn read_off_paths(raw: &str, key: &str) -> Result<ToggleRead, String> {
    let value = jsonc::parse_jsonc(raw)?;
    let Some(list) = jsonc::dotted_get(&value, key)? else {
        return Ok(ToggleRead::default());
    };
    if list.is_null() {
        return Ok(ToggleRead::default());
    }
    let Some(items) = list.as_array() else {
        return Err(format!("`{key}` is present but not a list of skill ids"));
    };
    let mut read = ToggleRead::default();
    for item in items {
        let Some(id) = item.as_str() else {
            return Err(format!("`{key}` holds an id that is not a string"));
        };
        let id = id.trim();
        if id.is_empty() {
            return Err(format!("`{key}` holds an empty id"));
        }
        match id.split_once('/') {
            Some((source, rest)) if matches!(source, "claude" | "codex") && !rest.is_empty() => {
                let raw = if rest.starts_with('/') || rest.starts_with("~/") {
                    rest.to_string()
                } else {
                    format!("~/{rest}")
                };
                read.rules.push(ToggleRule {
                    name: None,
                    path: Some(toggle_dir(&raw)),
                    enabled: false,
                });
            }
            _ => {
                let name = id.rsplit('/').next().unwrap_or(id);
                read.names.insert(name.to_string());
            }
        }
    }
    Ok(read)
}

/// True when this agent's set switches the skill off. A non-empty allow-list is
/// the only setting that applies; then Codex's last matching rule; then the name
/// lists and deny patterns.
fn switches_off(set: &ToggleSet, name: &str, dirs: &[&str]) -> bool {
    if !set.allow.is_empty() {
        return !set.allow.iter().any(|pattern| pattern.matches(name));
    }
    if let Some(rule) = set.rules.iter().rev().find(|rule| rule.matches(name, dirs)) {
        return !rule.enabled;
    }
    set.names(name) || set.deny.iter().any(|pattern| pattern.matches(name))
}

/// The per-skill fact. The app need not own a copy, so a skill read from the
/// shared hub counts when the app's settings name it.
pub(super) fn skill_disabled(
    toggles: &BTreeMap<&'static str, ToggleSet>,
    agent: &str,
    name: &str,
    copies: &[SkillCopy],
) -> bool {
    let Some(set) = toggles.get(agent) else {
        return false;
    };
    let dirs: Vec<&str> = copies
        .iter()
        .filter(|copy| !copy.broken)
        .map(|copy| copy.real_path.as_str())
        .collect();
    if switches_off(set, name, &dirs) {
        return true;
    }
    // A whole-hub switch removes directories, not names: the skill is off only
    // when every copy this agent reaches sits in a switched-off hub, so a copy
    // in another hub (or the agent's own) keeps it on.
    if set.hubs.is_empty() {
        return false;
    }
    let reached: Vec<&str> = copies
        .iter()
        .filter(|copy| !copy.broken && copy.agents.iter().any(|id| id == agent))
        .map(|copy| copy.dir.as_str())
        .collect();
    !reached.is_empty() && reached.iter().all(|dir| under_hub(&set.hubs, dir))
}

/// Whether a copy's directory is one of the switched-off hubs or inside one.
fn under_hub(hubs: &[String], dir: &str) -> bool {
    hubs.iter()
        .any(|hub| dir == hub || dir.starts_with(&format!("{hub}/")))
}

/// The whole-hub switches a `PlistSwitches` file carries: the suffix after the
/// source's key prefix, and the directories it switches off when false.
const HUB_SWITCHES: &[(&str, &[&str])] = &[
    ("usesClaudeSkills", &["~/.claude/skills"]),
    ("usesCodexSkills", &["~/.codex/skills", "~/.agents/skills"]),
];

/// A property list's whole-hub switches. A key that is absent is the app's
/// default, which is on; a key present with a value that is neither a boolean
/// nor an integer is a shape this build cannot read.
pub(super) fn read_hub_switches(bytes: &[u8], prefix: &str) -> Result<ToggleRead, String> {
    let values = crate::plist::top_level(bytes)?;
    let mut read = ToggleRead::default();
    for (suffix, hubs) in HUB_SWITCHES {
        let key = format!("{prefix}{suffix}");
        let on = match values.get(&key) {
            None => true,
            Some(crate::plist::PlistValue::Bool(value)) => *value,
            Some(crate::plist::PlistValue::Int(value)) => *value != 0,
            Some(crate::plist::PlistValue::Other) => {
                return Err(format!("`{key}` is present but is not a switch"));
            }
        };
        if !on {
            read.hubs.extend(hubs.iter().map(|hub| (*hub).to_string()));
        }
    }
    Ok(read)
}

/// A built-in has no copy row, so it is matched by its name and the directory
/// the vendor ships it in. The same settings file switches it off: the app does
/// not care whether the skill came with it or was installed.
pub(super) fn builtin_disabled(
    toggles: &BTreeMap<&'static str, ToggleSet>,
    agent: &str,
    name: &str,
    dir: &str,
) -> bool {
    toggles
        .get(agent)
        .is_some_and(|set| switches_off(set, name, &[dir]))
}

/// The copy stamp stays with the owning app: another agent's copy of the same
/// skill is not switched off by this app. The per-agent fact is `disabled_in`
/// on the skill.
pub(super) fn copy_disabled(
    toggles: &BTreeMap<&'static str, ToggleSet>,
    owners: &[&str],
    name: &str,
    real_path: &str,
) -> bool {
    owners.iter().any(|owner| {
        toggles
            .get(owner)
            .is_some_and(|set| switches_off(set, name, &[real_path]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SkillCopy;

    /// Augure Desktop keeps the off-switch beside the skills, not in them:
    /// `skills.disabled` names the skills it skips, and a copy stays installed.
    #[test]
    fn a_toggle_list_names_the_disabled_skills() {
        let raw = "skills:\n  disabled:\n    - openhue\n    - codex\n";
        let names = read_disabled(raw, "skills.disabled").expect("a list of names");
        assert_eq!(
            names.iter().map(String::as_str).collect::<Vec<_>>(),
            ["codex", "openhue"]
        );

        // No key, or an empty one, means the app has no opinion.
        assert!(
            read_disabled("model: {}\n", "skills.disabled")
                .unwrap()
                .is_empty()
        );
        assert!(
            read_disabled("skills:\n  disabled:\n", "skills.disabled")
                .unwrap()
                .is_empty()
        );

        // A present key of another shape is unknown, not "all on".
        assert!(read_disabled("skills:\n  disabled: true\n", "skills.disabled").is_err());
        // A parent that is not a mapping is unknown too, exactly as in JSON.
        assert!(read_disabled("skills: true\n", "skills.disabled").is_err());
    }

    /// Bionic's opt-in directory list leaves every unlisted directory off, and
    /// an absent key is the default empty list.
    #[test]
    fn enabled_other_harness_directories_leave_unlisted_hubs_off() {
        let known = ["~/.claude/skills", "~/.agents/skills"];
        let key = "skills.enabledOtherHarnessDirectories";
        let none = read_enabled_hubs(
            r#"{"skills":{"enabledOtherHarnessDirectories":[]}}"#,
            key,
            &known,
        )
        .expect("an empty enabled list");
        assert_eq!(none.hubs, known);

        let one = read_enabled_hubs(
            r#"{"skills":{"enabledOtherHarnessDirectories":["~/.claude/skills"]}}"#,
            key,
            &known,
        )
        .expect("one enabled directory");
        assert_eq!(one.hubs, ["~/.agents/skills"]);

        let absent = read_enabled_hubs("{}", key, &known).expect("a missing key is all off");
        assert_eq!(absent.hubs, known);
        assert!(
            read_enabled_hubs(
                r#"{"skills":{"enabledOtherHarnessDirectories":"x"}}"#,
                key,
                &known
            )
            .is_err()
        );
    }

    /// The two readers share one walker, so identical content gives an
    /// identical answer whichever format holds it.
    #[test]
    fn yaml_and_json_agree_on_a_dotted_key() {
        let yaml = read_disabled(
            "skills:\n  disabled:\n    - a\n    - b\n",
            "skills.disabled",
        );
        let json = read_json_names(r#"{"skills": {"disabled": ["a", "b"]}}"#, "skills.disabled");
        assert_eq!(yaml.unwrap(), json.unwrap());
        assert!(read_disabled("skills: true\n", "skills.disabled").is_err());
        assert!(read_json_names(r#"{"skills": true}"#, "skills.disabled").is_err());
    }

    fn toggles_for(agent: &'static str, names: &[&str]) -> BTreeMap<&'static str, ToggleSet> {
        let mut toggles = BTreeMap::new();
        toggles.insert(
            agent,
            ToggleSet {
                names: names.iter().map(|name| name.to_string()).collect(),
                ..ToggleSet::default()
            },
        );
        toggles
    }

    fn test_copy(real_path: &str, agents: &[&str], owners: &[&str]) -> SkillCopy {
        SkillCopy {
            dir: real_path.to_string(),
            real_path: real_path.to_string(),
            hash: String::new(),
            bytes: Some(0),
            agents: agents.iter().map(|s| s.to_string()).collect(),
            owners: owners.iter().map(|s| s.to_string()).collect(),
            is_symlink: false,
            place: None,
            valid: true,
            problem: None,
            broken: false,
            mismatch: false,
            disabled: false,
            removable: true,
        }
    }

    /// A built-in is switched off by the same name list that switches off an
    /// installed copy, and only for the app whose settings name it.
    #[test]
    fn a_builtin_skill_is_switched_off_by_its_name() {
        let toggles = toggles_for("codex", &["skill-creator"]);
        assert!(builtin_disabled(
            &toggles,
            "codex",
            "skill-creator",
            "~/.codex/skills/.system/skill-creator"
        ));
        assert!(!builtin_disabled(
            &toggles,
            "codex",
            "other",
            "~/.codex/skills/.system/other"
        ));
        assert!(!builtin_disabled(
            &toggles,
            "claude",
            "skill-creator",
            "~/.claude/builtin/skills/skill-creator"
        ));
    }

    /// The copy stamp belongs to the app that owns the copy: another agent's
    /// copy of the same name is not switched off by it.
    #[test]
    fn a_copy_is_off_when_its_own_app_names_it() {
        let toggles = toggles_for("augure-desktop", &["openhue"]);
        assert!(copy_disabled(
            &toggles,
            &["augure-desktop"],
            "openhue",
            "~/.augure-desktop/skills/openhue"
        ));
        assert!(!copy_disabled(
            &toggles,
            &["claude"],
            "openhue",
            "~/.claude/skills/openhue"
        ));
        assert!(!copy_disabled(
            &toggles,
            &["augure-desktop"],
            "other",
            "~/.augure-desktop/skills/openhue"
        ));
    }

    /// A shared skill is off for the app that names it, even when the app only
    /// reads it from the hub and owns no copy.
    #[test]
    fn a_shared_skill_is_off_for_the_reader_that_names_it() {
        let toggles = toggles_for("gemini", &["demo"]);
        let copies = [
            test_copy("~/.agents/skills/demo", &["gemini", "claude"], &[]),
            test_copy("~/.claude/skills/demo", &["claude"], &["claude"]),
        ];
        let off: Vec<&str> = ["gemini", "claude"]
            .into_iter()
            .filter(|agent| skill_disabled(&toggles, agent, "demo", &copies))
            .collect();
        assert_eq!(off, ["gemini"]);
    }

    /// Copilot CLI and Qwen Code match a name in any letter case; the others do
    /// not.
    #[test]
    fn an_ignore_case_app_matches_any_spelling() {
        let toggles = BTreeMap::from([(
            "qwen",
            ToggleSet {
                names: BTreeSet::from(["demo".to_string()]),
                ignore_case: true,
                ..ToggleSet::default()
            },
        )]);
        assert!(skill_disabled(&toggles, "qwen", "Demo", &[]));
        let exact = toggles_for("gemini", &["demo"]);
        assert!(!skill_disabled(&exact, "gemini", "Demo", &[]));
    }

    /// Gemini CLI, Qwen, Copilot and Crush list names in JSON. A missing key is no
    /// opinion; another shape is unknown, not "all on".
    #[test]
    fn a_json_list_names_the_disabled_skills() {
        let names = read_json_names(
            r#"{"skills": {"enabled": true, "disabled": ["openhue", "demo"]}}"#,
            "skills.disabled",
        )
        .expect("a list of names");
        assert_eq!(
            names.iter().map(String::as_str).collect::<Vec<_>>(),
            ["demo", "openhue"]
        );

        // Copilot's list is top-level, and its settings may carry comments.
        let names = read_json_names(
            "{\n  // a comment\n  \"disabledSkills\": [\"Demo\"]\n}\n",
            "disabledSkills",
        )
        .expect("JSONC is accepted");
        assert_eq!(
            names.iter().map(String::as_str).collect::<Vec<_>>(),
            ["Demo"]
        );

        // Crush nests the list under `options`.
        let names = read_json_names(
            r#"{"options": {"disabled_skills": ["demo"]}}"#,
            "options.disabled_skills",
        )
        .unwrap();
        assert_eq!(names.len(), 1);

        assert!(
            read_json_names(r#"{"skills": {}}"#, "skills.disabled")
                .unwrap()
                .is_empty()
        );
        assert!(read_json_names(r#"{"skills": {"disabled": true}}"#, "skills.disabled").is_err());
        assert!(
            read_json_names(
                r#"{"skills": {"disabled": ["demo", 1]}}"#,
                "skills.disabled"
            )
            .is_err()
        );
        assert!(read_json_names("[]", "skills.disabled").is_err());
    }

    /// Claude Code's `skillOverrides`: only `off` switches a skill off. A word
    /// outside the documented set is unknown, not "on".
    #[test]
    fn a_claude_override_switches_off_only_off() {
        let raw = r#"{"skillOverrides": {"demo": "off", "other": "on", "third": "name-only", "fourth": "user-invocable-only"}}"#;
        let names = read_skill_overrides(raw, "skillOverrides").expect("an object of words");
        assert_eq!(
            names.iter().map(String::as_str).collect::<Vec<_>>(),
            ["demo"]
        );

        assert!(
            read_skill_overrides(r#"{"skillOverrides": {}}"#, "skillOverrides")
                .unwrap()
                .is_empty()
        );
        assert!(read_skill_overrides(r#"{"skillOverrides": ["demo"]}"#, "skillOverrides").is_err());
        assert!(
            read_skill_overrides(
                r#"{"skillOverrides": {"demo": "hidden"}}"#,
                "skillOverrides"
            )
            .is_err()
        );
        assert!(
            read_skill_overrides(r#"{"skillOverrides": {"demo": true}}"#, "skillOverrides")
                .is_err()
        );
    }

    /// Codex switches a skill off by its `name` or the path of its `SKILL.md`,
    /// so a name entry follows a hub copy Codex only reads, and a path stays
    /// with the copy it names.
    #[test]
    fn a_codex_switch_off_is_keyed_by_path_or_name() {
        let raw = r#"
[[skills.config]]
path = "/Users/u/.codex/skills/demo/SKILL.md"
enabled = false

[[skills.config]]
path = "/Users/u/.agents/skills/other/SKILL.md"
enabled = true

[[skills.config]]
name = "openhue"
enabled = false

[[skills.config]]
path = "/Users/u/.codex/skills/implied/SKILL.md"
"#;
        let read = read_codex_skill_config(raw, "skills.config").expect("array of tables");
        // Tables stay in order; only `enabled = false` switches a skill off.
        let states: Vec<bool> = read.rules.iter().map(|rule| rule.enabled).collect();
        assert_eq!(states, [false, true, false, true]);
        assert_eq!(
            read.rules[0].path.as_deref(),
            Some("/Users/u/.codex/skills/demo")
        );
        assert_eq!(read.rules[2].name.as_deref(), Some("openhue"));

        // No key is no opinion; a key in another shape, or an entry with
        // neither name nor path, is unknown rather than "nothing switched off".
        assert!(
            read_codex_skill_config("model = \"x\"\n", "skills.config")
                .unwrap()
                .names
                .is_empty()
        );
        assert!(read_codex_skill_config("skills = \"x\"\n", "skills.config").is_err());
        assert!(
            read_codex_skill_config("[[skills.config]]\nenabled = false\n", "skills.config")
                .is_err()
        );

        let by_path = BTreeMap::from([(
            "codex",
            ToggleSet {
                rules: vec![ToggleRule {
                    name: None,
                    path: Some(toggle_dir("~/.codex/skills/demo/SKILL.md")),
                    enabled: false,
                }],
                ..ToggleSet::default()
            },
        )]);
        assert!(copy_disabled(
            &by_path,
            &["codex"],
            "demo",
            "~/.codex/skills/demo"
        ));
        assert!(!copy_disabled(
            &by_path,
            &["codex"],
            "demo",
            "~/.agents/skills/demo"
        ));

        // A name entry switches off a hub skill Codex only reads.
        let toggles = BTreeMap::from([(
            "codex",
            ToggleSet {
                rules: vec![ToggleRule {
                    name: Some("demo".to_string()),
                    path: None,
                    enabled: false,
                }],
                ..ToggleSet::default()
            },
        )]);
        let copies = [test_copy("~/.agents/skills/demo", &["codex"], &[])];
        assert!(skill_disabled(&toggles, "codex", "demo", &copies));
    }

    /// FreeMilk writes `<source>/<path>` ids: a `codex` or `claude` id names
    /// one copy by its home-relative path, so switching a hub's copy off
    /// leaves another hub's copy alone; any other id (a bare name, or a group
    /// this build has not seen) switches a skill off by its last component.
    #[test]
    fn a_freemilk_off_id_names_one_copy_or_one_skill() {
        let raw = r#"{ "off" : [
            "codex\/.codex\/skills\/demo",
            "claude\/.claude\/skills\/other",
            "tabletop",
            "builtIn\/game\/scenes"
        ] }"#;
        let read = read_off_paths(raw, "off").expect("a list of ids");
        let paths: Vec<Option<&str>> = read.rules.iter().map(|rule| rule.path.as_deref()).collect();
        assert_eq!(
            paths,
            [
                Some(toggle_dir("~/.codex/skills/demo").as_str()),
                Some(toggle_dir("~/.claude/skills/other").as_str()),
            ]
        );
        assert!(read.rules.iter().all(|rule| !rule.enabled));
        let names: Vec<&str> = read.names.iter().map(String::as_str).collect();
        assert_eq!(names, ["scenes", "tabletop"]);

        // Through a toggle set: only the named copy is off, and the name rule
        // reaches a skill whatever directory it is in.
        let toggles = BTreeMap::from([(
            "freemilk",
            ToggleSet {
                names: read.names.clone(),
                rules: read
                    .rules
                    .iter()
                    .map(|rule| ToggleRule {
                        name: rule.name.clone(),
                        path: rule.path.clone(),
                        enabled: rule.enabled,
                    })
                    .collect(),
                ..ToggleSet::default()
            },
        )]);
        let codex_copy = test_copy("~/.codex/skills/demo", &["codex"], &["freemilk"]);
        let hub_copy = test_copy("~/.agents/skills/demo", &["codex"], &["freemilk"]);
        assert!(skill_disabled(
            &toggles,
            "freemilk",
            "demo",
            std::slice::from_ref(&codex_copy)
        ));
        assert!(!skill_disabled(
            &toggles,
            "freemilk",
            "demo",
            std::slice::from_ref(&hub_copy)
        ));
        // The switch is FreeMilk's, not the owner's: Codex keeps its copy.
        assert!(!copy_disabled(
            &toggles,
            &["codex"],
            "demo",
            &codex_copy.real_path
        ));
        assert!(skill_disabled(
            &toggles,
            "freemilk",
            "tabletop",
            std::slice::from_ref(&hub_copy)
        ));
        assert!(skill_disabled(
            &toggles,
            "freemilk",
            "scenes",
            std::slice::from_ref(&hub_copy)
        ));

        // No key or a null one is no opinion; a key in another shape, a
        // non-string id, an empty id, a document that is not a mapping and a
        // file that does not parse are unknown, not "everything is on".
        assert!(
            read_off_paths(r#"{ "on": [] }"#, "off")
                .unwrap()
                .rules
                .is_empty()
        );
        assert!(
            read_off_paths(r#"{ "off": null }"#, "off")
                .unwrap()
                .names
                .is_empty()
        );
        assert!(read_off_paths(r#"{ "off": "tabletop" }"#, "off").is_err());
        assert!(read_off_paths(r#"{ "off": [3] }"#, "off").is_err());
        assert!(read_off_paths(r#"{ "off": [""] }"#, "off").is_err());
        assert!(read_off_paths(r#"[ "tabletop" ]"#, "off").is_err());
        assert!(read_off_paths("{ \"off\": [", "off").is_err());
    }

    /// FreeMilk's whole-hub switches live in UserDefaults: false removes the
    /// hub, absent is on, and a value that is not a switch is unknown.
    #[test]
    fn a_hub_switch_removes_its_directories() {
        let codex_off = crate::plist::test_plist(&[
            (
                "freemilk.skills.usesCodexSkills",
                crate::plist::TestValue::Bool(false),
            ),
            (
                "freemilk.skills.usesClaudeSkills",
                crate::plist::TestValue::Bool(true),
            ),
        ]);
        let read = read_hub_switches(&codex_off, "freemilk.skills.").expect("a plist");
        assert_eq!(read.hubs, ["~/.codex/skills", "~/.agents/skills"]);

        let claude_off = crate::plist::test_plist(&[(
            "freemilk.skills.usesClaudeSkills",
            crate::plist::TestValue::Bool(false),
        )]);
        let read = read_hub_switches(&claude_off, "freemilk.skills.").expect("a plist");
        assert_eq!(read.hubs, ["~/.claude/skills"]);

        // No key at all is the app's default: both hubs on.
        let empty = crate::plist::test_plist(&[("milqAccount", crate::plist::TestValue::Int(1))]);
        assert!(
            read_hub_switches(&empty, "freemilk.skills.")
                .expect("a plist")
                .hubs
                .is_empty()
        );
        // An integer is a switch too: 0 is off, anything else is on.
        let zero = crate::plist::test_plist(&[(
            "freemilk.skills.usesCodexSkills",
            crate::plist::TestValue::Int(0),
        )]);
        assert_eq!(
            read_hub_switches(&zero, "freemilk.skills.")
                .expect("a plist")
                .hubs,
            ["~/.codex/skills", "~/.agents/skills"]
        );
        let one = crate::plist::test_plist(&[(
            "freemilk.skills.usesCodexSkills",
            crate::plist::TestValue::Int(1),
        )]);
        assert!(
            read_hub_switches(&one, "freemilk.skills.")
                .expect("a plist")
                .hubs
                .is_empty()
        );
        // A switch holding something else is a shape this build cannot read.
        let odd = crate::plist::test_plist(&[(
            "freemilk.skills.usesCodexSkills",
            crate::plist::TestValue::Array(0),
        )]);
        assert!(read_hub_switches(&odd, "freemilk.skills.").is_err());
        assert!(read_hub_switches(b"not a plist", "freemilk.skills.").is_err());
    }

    /// A hub switch removes directories: a skill reached only through a
    /// switched-off hub is off, and one FreeMilk also reaches through another
    /// hub (or its own copy) stays on. Another agent's copy in an unrelated
    /// directory does not keep it on.
    #[test]
    fn a_skill_off_only_when_every_reached_copy_is_in_an_off_hub() {
        let toggles = BTreeMap::from([(
            "freemilk",
            ToggleSet {
                hubs: vec![
                    "~/.codex/skills".to_string(),
                    "~/.agents/skills".to_string(),
                ],
                ..ToggleSet::default()
            },
        )]);
        let hub_only = [test_copy(
            "~/.agents/skills/demo",
            &["codex", "freemilk"],
            &[],
        )];
        assert!(skill_disabled(&toggles, "freemilk", "demo", &hub_only));
        assert!(!skill_disabled(&toggles, "codex", "demo", &hub_only));

        let also_claude = [
            test_copy("~/.agents/skills/demo", &["codex", "freemilk"], &[]),
            test_copy(
                "~/.claude/skills/demo",
                &["claude", "freemilk"],
                &["claude"],
            ),
        ];
        assert!(!skill_disabled(&toggles, "freemilk", "demo", &also_claude));

        let own_copy = [
            test_copy("~/.agents/skills/demo", &["codex", "freemilk"], &[]),
            test_copy(
                "~/Library/Application Support/FreeMilk/PCSkills/demo",
                &["freemilk"],
                &["freemilk"],
            ),
        ];
        assert!(!skill_disabled(&toggles, "freemilk", "demo", &own_copy));

        // Another agent's copy outside the hubs is not a way for FreeMilk in.
        let elsewhere = [
            test_copy("~/.agents/skills/demo", &["codex", "freemilk"], &[]),
            test_copy("~/.cursor/skills/demo", &["cursor"], &["cursor"]),
        ];
        assert!(skill_disabled(&toggles, "freemilk", "demo", &elsewhere));
    }

    /// Codex applies the tables in order: an `enabled = true` rule after a
    /// disabled one reports the skill as on, by name and by path.
    #[test]
    fn the_last_codex_rule_wins() {
        let copy = test_copy("~/.codex/skills/demo", &["codex"], &["codex"]);
        let run = |raw: &str| {
            let read = read_codex_skill_config(raw, "skills.config").expect("array of tables");
            let toggles = BTreeMap::from([(
                "codex",
                ToggleSet {
                    rules: read.rules,
                    ..ToggleSet::default()
                },
            )]);
            skill_disabled(&toggles, "codex", "demo", std::slice::from_ref(&copy))
        };

        // By name: off then on is on; on then off is off.
        assert!(!run(
            "[[skills.config]]\nname = \"demo\"\nenabled = false\n\n[[skills.config]]\nname = \"demo\"\nenabled = true\n"
        ));
        assert!(run(
            "[[skills.config]]\nname = \"demo\"\nenabled = true\n\n[[skills.config]]\nname = \"demo\"\nenabled = false\n"
        ));

        // By path, the same way.
        assert!(!run(
            "[[skills.config]]\npath = \"~/.codex/skills/demo/SKILL.md\"\nenabled = false\n\n[[skills.config]]\npath = \"~/.codex/skills/demo/SKILL.md\"\nenabled = true\n"
        ));
        assert!(run(
            "[[skills.config]]\npath = \"~/.codex/skills/demo/SKILL.md\"\nenabled = true\n\n[[skills.config]]\npath = \"~/.codex/skills/demo/SKILL.md\"\nenabled = false\n"
        ));
    }

    /// Vibe's filters take three forms: exact names, globs and `re:` regexes.
    #[test]
    fn vibe_filters_match_exact_glob_and_regex() {
        let lists = parse_vibe_lists(
            "enabled_skills = [\"code-review\"]\ndisabled_skills = [\"test-*\", \"re:^pdf-[0-9]+$\"]\n",
        )
        .expect("pattern lists");
        let allow = lists.allow.expect("an allow-list");
        let deny = lists.deny.expect("a deny-list");
        assert!(allow[0].matches("code-review"));
        assert!(!allow[0].matches("code-review-extra"));
        assert!(deny[0].matches("test-unit"));
        assert!(!deny[0].matches("tests"));
        assert!(deny[1].matches("pdf-12"));
        assert!(!deny[1].matches("pdf-x"));
    }

    /// `enabled_skills` is an allow-list: every skill it does not name is off,
    /// and `disabled_skills` does not apply.
    #[test]
    fn a_vibe_allow_list_switches_off_every_other_skill() {
        let read = parse_vibe_lists(
            "enabled_skills = [\"code-review\", \"test-*\"]\ndisabled_skills = [\"code-review\"]\n",
        )
        .unwrap()
        .into_toggle_read();
        let toggles = BTreeMap::from([(
            "vibe",
            ToggleSet {
                allow: read.allow,
                deny: read.deny,
                ..ToggleSet::default()
            },
        )]);
        assert!(!skill_disabled(&toggles, "vibe", "test-unit", &[]));
        assert!(!skill_disabled(&toggles, "vibe", "code-review", &[]));
        assert!(skill_disabled(&toggles, "vibe", "notion", &[]));
    }

    /// `disabled_skills` is the deny-list when there is no allow-list.
    #[test]
    fn a_vibe_deny_pattern_switches_off_its_match() {
        let read = parse_vibe_lists("disabled_skills = [\"re:^pdf-\"]\n")
            .unwrap()
            .into_toggle_read();
        let toggles = BTreeMap::from([(
            "vibe",
            ToggleSet {
                deny: read.deny,
                ..ToggleSet::default()
            },
        )]);
        assert!(skill_disabled(&toggles, "vibe", "pdf-fill", &[]));
        assert!(!skill_disabled(&toggles, "vibe", "notion", &[]));
    }

    /// A wrong shape, a non-string filter or a bad regex is unknown, not "all
    /// on".
    #[test]
    fn a_bad_vibe_filter_is_unknown() {
        assert!(parse_vibe_lists("disabled_skills = \"demo\"\n").is_err());
        assert!(parse_vibe_lists("disabled_skills = [1]\n").is_err());
        assert!(parse_vibe_lists("disabled_skills = [\"re:(\"]\n").is_err());
        assert!(parse_default_agent("default_agent = [\"x\"]\n").is_err());
        assert!(
            parse_vibe_lists("theme = \"dark\"\n")
                .unwrap()
                .deny
                .is_none()
        );
    }

    /// The agent Vibe runs by default can override the global lists; its deny
    /// list is read so the skill does not look on when that agent has it off.
    #[test]
    fn a_vibe_default_agent_overrides_the_global_filters() {
        let root = std::env::temp_dir().join(format!("atb-vibe-agent-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("agents")).unwrap();
        let config = root.join("config.toml");
        let agent_file = root.join("agents").join("reviewer.toml");

        // A deny list in the default agent's file is read even when the global
        // config switches nothing off.
        let config_text = "default_agent = \"reviewer\"\n";
        fs::write(&config, config_text).unwrap();
        fs::write(&agent_file, "disabled_skills = [\"notion\"]\n").unwrap();
        let read = read_vibe_filters(&config, config_text).unwrap();
        let toggles = BTreeMap::from([(
            "vibe",
            ToggleSet {
                allow: read.allow,
                deny: read.deny,
                ..ToggleSet::default()
            },
        )]);
        assert!(skill_disabled(&toggles, "vibe", "notion", &[]));
        assert!(!skill_disabled(&toggles, "vibe", "other", &[]));

        // The agent's `enabled_skills` replaces the global allow-list.
        let config_text = "default_agent = \"reviewer\"\nenabled_skills = [\"allowed\"]\n";
        fs::write(&config, config_text).unwrap();
        fs::write(&agent_file, "enabled_skills = [\"allowed\", \"notion\"]\n").unwrap();
        let read = read_vibe_filters(&config, config_text).unwrap();
        assert!(read.allow.iter().any(|pattern| pattern.matches("notion")));

        // An empty list in the agent's file overrides a global allow-list.
        fs::write(&agent_file, "enabled_skills = []\n").unwrap();
        let read = read_vibe_filters(&config, config_text).unwrap();
        assert!(read.allow.is_empty());

        // A file Vibe does not run by default is not read.
        fs::write(
            root.join("agents").join("other.toml"),
            "enabled_skills = [\"other\"]\n",
        )
        .unwrap();
        fs::write(&config, "enabled_skills = [\"allowed\"]\n").unwrap();
        let read = read_vibe_filters(&config, "enabled_skills = [\"allowed\"]\n").unwrap();
        assert!(read.allow.iter().any(|pattern| pattern.matches("allowed")));

        // An agent name that is a path is refused, not followed.
        let escaped = "default_agent = \"../other\"\n";
        assert!(read_vibe_filters(&config, escaped).is_err());

        let _ = fs::remove_dir_all(&root);
    }
}
