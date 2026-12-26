//! Plugins and hooks: the two extension points an agent's own config declares.
//! Read-only. Every row carries provenance and redacted text only.

use crate::jsonc;
use crate::model::{
    Finding, FindingCategory, FindingKind, FindingTarget, Hook, Plugin, Probe, ProbeResult,
    Provenance,
};
use crate::registry::{self, HookFormat, PluginFormat};
use crate::secrets;
use crate::source::Sinks;
use serde_json::Value;
use std::fs;
use std::path::Path;

mod hooks;
mod plugins;

pub use hooks::{read_hooks, read_hooks_with};
pub use plugins::{read_plugins, read_plugins_with};

#[derive(Default)]
pub struct PluginReadout {
    pub plugins: Vec<Plugin>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
    /// Agents with at least one source that could not be read. Their count is
    /// unknown, not zero.
    pub unknown: Vec<String>,
}

impl PluginReadout {
    /// The count of plugins an agent declares or installs itself, or `None`
    /// when a source that could declare them could not be read.
    pub fn own_count(&self, agent: &str) -> Option<usize> {
        if self.unknown.iter().any(|id| id == agent) {
            return None;
        }
        Some(
            self.plugins
                .iter()
                .filter(|plugin| plugin.agent == agent)
                .count(),
        )
    }
}

/// Both extension-point readouts, so a scan can pass them as one value.
#[derive(Default)]
pub struct ExtensionReadout {
    pub plugins: PluginReadout,
    pub hooks: HookReadout,
}

#[derive(Default)]
pub struct HookReadout {
    pub hooks: Vec<Hook>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
    pub unknown: Vec<String>,
}

impl HookReadout {
    /// The count of hooks an agent declares itself, or `None` when a source
    /// that could declare them could not be read.
    pub fn own_count(&self, agent: &str) -> Option<usize> {
        if self.unknown.iter().any(|id| id == agent) {
            return None;
        }
        Some(self.hooks.iter().filter(|hook| hook.agent == agent).count())
    }
}

#[derive(Clone, Copy)]
enum Syntax {
    Json,
    Toml,
    Yaml,
}

/// A document that does not parse. Deliberately carries no message: parser
/// errors quote the offending source line, which may hold a credential.
struct ParseError;

fn parse_document(raw: &str, syntax: Syntax) -> Result<Value, ParseError> {
    match syntax {
        Syntax::Json => jsonc::parse_jsonc(raw).map_err(|_| ParseError),
        Syntax::Toml => raw
            .parse::<toml_edit::DocumentMut>()
            .map(|doc| document_to_json(&doc))
            .map_err(|_| ParseError),
        Syntax::Yaml => serde_yaml_ng::from_str(raw).map_err(|_| ParseError),
    }
}

fn document_to_json(doc: &toml_edit::DocumentMut) -> Value {
    table_to_json(doc.as_table())
}

fn table_to_json(table: &toml_edit::Table) -> Value {
    let mut map = serde_json::Map::new();
    for (key, item) in table.iter() {
        map.insert(key.to_string(), item_to_json(item));
    }
    Value::Object(map)
}

fn item_to_json(item: &toml_edit::Item) -> Value {
    use serde_json::Value;
    use toml_edit::Item;
    match item {
        Item::None => Value::Null,
        Item::Value(value) => value_to_json(value),
        Item::Table(table) => table_to_json(table),
        Item::ArrayOfTables(array) => Value::Array(array.iter().map(table_to_json).collect()),
    }
}

fn value_to_json(value: &toml_edit::Value) -> Value {
    use serde_json::Value;
    use toml_edit::Value as Toml;
    match value {
        Toml::String(s) => Value::String(s.value().clone()),
        Toml::Integer(i) => Value::from(*i.value()),
        Toml::Float(f) => Value::from(*f.value()),
        Toml::Boolean(b) => Value::Bool(*b.value()),
        Toml::Datetime(d) => Value::String(d.value().to_string()),
        Toml::Array(array) => Value::Array(array.iter().map(value_to_json).collect()),
        Toml::InlineTable(table) => {
            let mut map = serde_json::Map::new();
            for (key, value) in table.iter() {
                map.insert(key.to_string(), value_to_json(value));
            }
            Value::Object(map)
        }
    }
}

/// The document itself when no key is declared, else the first present key.
/// `dotted_get` walks `a.b.c`.
fn at_keys<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    if keys.is_empty() {
        return Some(value);
    }
    keys.iter()
        .find_map(|key| jsonc::dotted_get(value, key).ok().flatten())
}

/// Redact a free-form command. Coarse on purpose, and whitespace-preserving:
/// when nothing is redacted the text is returned byte-for-byte so a row is
/// never marked redacted for formatting.
fn provenance(display: &str, path: &Path) -> Provenance {
    Provenance::new(display.to_string(), None).with_path(path.to_string_lossy().into_owned())
}

/// One source resolved and read, with the probe it left behind.
struct FileRead {
    raw: String,
    display: String,
    probe_at: usize,
}

fn note_unknown(unknown: &mut Vec<String>, owners: &[&str]) {
    for owner in owners {
        if !unknown.iter().any(|id| id == owner) {
            unknown.push((*owner).to_string());
        }
    }
}

/// Who a source belongs to, and which finding category its failures carry:
/// the two facts every reader passes together.
#[derive(Clone, Copy)]
struct Claim<'a> {
    owners: &'a [&'a str],
    category: FindingCategory,
}

/// The three sinks one source read writes to.
fn read_source(
    sinks: &mut Sinks<'_>,
    label: &str,
    noun: &str,
    path: &Path,
    claim: Claim,
    files: &crate::cache::FileCache,
) -> Option<FileRead> {
    let read = crate::source::read_source_file(
        sinks,
        path,
        label,
        files,
        claim.owners,
        |display, err| {
            Finding::new(
                claim.category,
                FindingKind::ConfigUnreadable,
                format!("{label} {noun} config cannot be read"),
                format!("{display}: {err}. Its {noun} are unknown, not zero."),
                Provenance::new(display.to_string(), None),
                None,
            )
            .about(claim.owners.iter().copied())
            .targeting(FindingTarget::File {
                path: display.to_string(),
            })
        },
    )?;
    Some(FileRead {
        raw: read.raw,
        display: read.display,
        probe_at: read.probe_at,
    })
}

fn unparseable(
    findings: &mut Vec<Finding>,
    unknown: &mut Vec<String>,
    label: &str,
    noun: &str,
    display: &str,
    claim: Claim,
) {
    findings.push(
        Finding::new(
            claim.category,
            FindingKind::ConfigUnparseable,
            format!("{label} {noun} config does not parse"),
            format!("{display}: the file has a syntax error. Its {noun} are unknown, not zero."),
            Provenance::new(display.to_string(), None),
            None,
        )
        .about(claim.owners.iter().copied())
        .targeting(FindingTarget::File {
            path: display.to_string(),
        }),
    );
    note_unknown(unknown, claim.owners);
}

/// The source a finding is about: enough to name it without a long argument
/// list at every call site.
struct SourceContext<'a> {
    label: &'a str,
    noun: &'a str,
    display: &'a str,
    claim: Claim<'a>,
}

fn unrecognised(
    probes: &mut [Probe],
    findings: &mut Vec<Finding>,
    unknown: &mut Vec<String>,
    probe_at: usize,
    source: &SourceContext,
    key: Option<&str>,
) {
    let key = key.unwrap_or("the document");
    let detail = format!(
        "{}: {key} is not a shape this build understands. Its {} are unknown, not zero.",
        source.display, source.noun
    );
    probes[probe_at].result = ProbeResult::Found;
    probes[probe_at].detail = Some(detail.clone());
    findings.push(
        Finding::new(
            source.claim.category,
            FindingKind::ConfigUnrecognised,
            format!(
                "{} {} config has an unrecognised shape",
                source.label, source.noun
            ),
            detail,
            Provenance::new(source.display.to_string(), None),
            None,
        )
        .about(source.claim.owners.iter().copied())
        .targeting(FindingTarget::File {
            path: source.display.to_string(),
        }),
    );
    note_unknown(unknown, source.claim.owners);
}

fn secret_finding(
    findings: &mut Vec<Finding>,
    label: &str,
    noun: &str,
    display: &str,
    claim: Claim,
    entries: usize,
    fields: &[String],
) {
    let entries_word = if entries == 1 { "entry" } else { "entries" };
    let fields = fields.join(", ");
    findings.push(
        Finding::new(
            claim.category,
            FindingKind::SecretInPlaintext,
            format!("{label} {noun} hold plaintext credentials"),
            format!("{display}: {entries} {entries_word} contain a credential in {fields}."),
            Provenance::new(display.to_string(), None),
            Some(secrets::secret_remediation(
                match claim.owners {
                    [one] => Some(*one),
                    _ => None,
                },
                display,
            )),
        )
        .about(claim.owners.iter().copied())
        .targeting(FindingTarget::File {
            path: display.to_string(),
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::plugins::*;
    use super::*;
    use crate::registry::tables_in;
    use std::path::{Path, PathBuf};

    fn scratch(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("atb-extensions-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("scratch directory");
        root
    }

    fn write(home: &Path, relative: &str, body: &str) {
        let path = home.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("fixture directory");
        }
        std::fs::write(path, body).expect("fixture file");
    }

    fn plugins_in(home: &Path) -> PluginReadout {
        crate::paths::with_home(home, || read_plugins(&tables_in(&crate::config::dir())))
    }

    fn hooks_in(home: &Path) -> HookReadout {
        crate::paths::with_home(home, || read_hooks(&tables_in(&crate::config::dir())))
    }

    #[test]
    fn plugin_array_reads_both_keys_and_normalises_names() {
        let home = scratch("array");
        write(
            &home,
            ".config/opencode/opencode.json",
            r#"{"plugin":["opencode-vibeguard@1.2.0","@acme/plugin"],"plugins":["file://./plugins/local.js"]}"#,
        );
        let read = plugins_in(&home);
        let names: Vec<&str> = read.plugins.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["@acme/plugin", "local", "opencode-vibeguard"]);
        assert!(
            read.plugins
                .iter()
                .all(|row| row.agent == "opencode" && row.enabled.is_none())
        );
        assert_eq!(read.own_count("opencode"), Some(3));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn plugin_map_reads_enabled_flags_and_marketplace() {
        let home = scratch("map");
        write(
            &home,
            ".claude/settings.json",
            r#"{"enabledPlugins":{"alpha@market":true,"beta@market":false,"gamma@market":{"enabled":true},"delta@market":"yes"}}"#,
        );
        let read = plugins_in(&home);
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert_eq!(by("alpha").enabled, Some(true));
        assert_eq!(by("alpha").marketplace.as_deref(), Some("market"));
        assert_eq!(by("beta").enabled, Some(false));
        assert_eq!(by("gamma").enabled, Some(true));
        assert_eq!(by("delta").enabled, None);
        assert_eq!(read.own_count("claude"), Some(4));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn paseo_plugins_honour_the_master_switch_and_entry_flags() {
        let home = scratch("paseo-master-on");
        write(
            &home,
            ".paseo/config.json",
            r#"{"pluginsEnabled":true,"plugins":{"review":{"source":"directory","path":"/tmp/review"},"quiet":{"source":"directory","path":"/tmp/quiet","enabled":false}}}"#,
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert!(read.plugins.iter().all(|row| row.agent == "paseo"));
        assert_eq!(by("review").enabled, Some(true));
        assert_eq!(by("quiet").enabled, Some(false));
        assert_eq!(by("review").source.file, "~/.paseo/config.json");
        assert_eq!(read.own_count("paseo"), Some(2));
        std::fs::remove_dir_all(&home).ok();

        // The master switch defaults to false: an entry with enabled: true is
        // still disabled until pluginsEnabled is on.
        let home = scratch("paseo-master-off");
        write(
            &home,
            ".paseo/config.json",
            r#"{"plugins":{"review":{"source":"directory","path":"/tmp/review","enabled":true}}}"#,
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 1, "{:?}", read.plugins);
        assert_eq!(read.plugins[0].enabled, Some(false));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn paseo_config_malformed_is_unknown_and_a_finding() {
        let home = scratch("paseo-malformed");
        write(&home, ".paseo/config.json", r#"{ "plugins": "#);
        let read = plugins_in(&home);
        assert_eq!(read.own_count("paseo"), None);
        assert!(
            read.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::ConfigUnparseable
                    && finding.evidence.file == "~/.paseo/config.json"),
            "{:?}",
            read.findings
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[cfg(unix)]
    #[test]
    fn paseo_config_unreadable_is_unknown_and_a_finding() {
        use std::os::unix::fs::PermissionsExt;

        let home = scratch("paseo-unreadable");
        let path = home.join(".paseo/config.json");
        write(&home, ".paseo/config.json", r#"{"plugins":{}}"#);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))
            .expect("remove read permission");
        // Root can read the file anyway; the environment, not the reader, is
        // the reason, so do not fail on it.
        if std::fs::read_to_string(&path).is_ok() {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).ok();
            std::fs::remove_dir_all(&home).ok();
            return;
        }
        let read = plugins_in(&home);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).ok();
        assert_eq!(read.own_count("paseo"), None);
        assert!(
            read.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::ConfigUnreadable)
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn paseo_plugin_registry_tokens_never_reach_the_readout() {
        let home = scratch("paseo-token");
        write(
            &home,
            ".paseo/config.json",
            r#"{"pluginsEnabled":true,"pluginRegistries":{"https://plugins.example":{"authorization":"sk-fixture-token-99887766"}},"plugins":{"review":{"source":"directory","path":"/tmp/review"}}}"#,
        );
        let read = plugins_in(&home);
        let serialized = serde_json::to_string(&(&read.plugins, &read.findings, &read.probes))
            .expect("the readout serialises");
        assert!(
            !serialized.contains("sk-fixture-token-99887766"),
            "a registry token reached the readout: {serialized}"
        );
        std::fs::remove_dir_all(&home).ok();
    }

    /// Two marketplaces of one plugin are two installs, and a version suffix is
    /// neither a marketplace nor identity.
    #[test]
    fn a_plugin_keeps_its_marketplace_in_its_identity() {
        let home = scratch("identity");
        write(
            &home,
            ".claude/settings.json",
            r#"{"enabledPlugins":{"pdf@openai-bundled":true,"pdf@other-market":false}}"#,
        );
        let read = plugins_in(&home);
        let marketplaces: Vec<Option<&str>> = read
            .plugins
            .iter()
            .filter(|row| row.name == "pdf")
            .map(|row| row.marketplace.as_deref())
            .collect();
        assert_eq!(marketplaces.len(), 2, "two marketplaces are two rows");
        assert!(marketplaces.contains(&Some("openai-bundled")));
        assert!(marketplaces.contains(&Some("other-market")));
        std::fs::remove_dir_all(&home).ok();

        // A version is not a marketplace: one plugin, one row.
        let home = scratch("version");
        write(
            &home,
            ".vibe/config.toml",
            "enabled_plugins = [\"opencode-vibeguard@1.2.0\", \"opencode-vibeguard\"]\n",
        );
        let read = plugins_in(&home);
        let rows: Vec<&Plugin> = read
            .plugins
            .iter()
            .filter(|row| row.name == "opencode-vibeguard")
            .collect();
        assert_eq!(rows.len(), 1, "a version is not identity");
        assert_eq!(rows[0].marketplace, None, "a version is not a marketplace");
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn plugin_toml_table_reads_codex_entries() {
        let home = scratch("toml");
        write(
            &home,
            ".codex/config.toml",
            "[plugins.\"pdf@openai-bundled\"]\nenabled = true\n\n[plugins.\"spreadsheet@openai-bundled\"]\n",
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2);
        let pdf = read
            .plugins
            .iter()
            .find(|row| row.name == "pdf")
            .expect("the pdf plugin");
        assert_eq!(pdf.marketplace.as_deref(), Some("openai-bundled"));
        assert_eq!(pdf.enabled, Some(true));
        assert_eq!(read.own_count("codex"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn codex_default_decides_the_state_of_an_entry_without_one() {
        let home = scratch("toml-default");
        write(
            &home,
            ".codex/config.toml",
            "[plugins._default]\nenabled = false\n\n[plugins.\"quiet@openai-bundled\"]\n\n[plugins.\"loud@openai-bundled\"]\nenabled = true\n",
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        assert!(
            !read.plugins.iter().any(|row| row.name == "_default"),
            "the default is not a plugin: {:?}",
            read.plugins
        );
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert_eq!(by("quiet").enabled, Some(false));
        assert_eq!(by("loud").enabled, Some(true));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn plugin_directory_lists_children_and_dedupes_config_entry() {
        let home = scratch("directory");
        write(
            &home,
            ".config/opencode/opencode.json",
            r#"{"plugin":["./plugins/cmux-session.js"]}"#,
        );
        write(
            &home,
            ".config/opencode/plugins/cmux-session.ts",
            "export {}\n",
        );
        write(&home, ".config/opencode/plugins/other.mjs", "export {}\n");
        write(&home, ".config/opencode/plugins/notes.md", "ignored\n");
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        assert!(read.plugins.iter().any(|row| row.name == "cmux-session"));
        assert!(read.plugins.iter().any(|row| row.name == "other"));
        assert!(!read.plugins.iter().any(|row| row.name == "notes"));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn copilot_plugin_store_reads_nested_marketplace_and_direct() {
        let home = scratch("copilot-plugins");
        write(
            &home,
            ".copilot/installed-plugins/acme/demo/plugin.json",
            "{}",
        );
        write(
            &home,
            ".copilot/installed-plugins/_direct/local/.claude-plugin/plugin.json",
            "{}",
        );
        write(
            &home,
            ".copilot/installed-plugins/acme/notes/README.md",
            "no manifest here\n",
        );
        write(
            &home,
            ".copilot/installed-plugins/.cache/hidden/plugin.json",
            "{}",
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        let demo = read
            .plugins
            .iter()
            .find(|row| row.name == "demo")
            .expect("the marketplace plugin");
        assert_eq!(demo.agent, "copilot");
        assert_eq!(demo.marketplace.as_deref(), Some("acme"));
        assert_eq!(demo.enabled, None);
        let local = read
            .plugins
            .iter()
            .find(|row| row.name == "local")
            .expect("the direct plugin");
        assert_eq!(local.agent, "copilot");
        assert_eq!(local.marketplace, None);
        assert_eq!(local.enabled, None);
        assert!(!read.plugins.iter().any(|row| row.name == "notes"));
        assert!(!read.plugins.iter().any(|row| row.name == "hidden"));
        assert_eq!(read.own_count("copilot"), Some(2));
        assert!(read.plugins.iter().all(|row| {
            row.source.file.starts_with("~/")
                && row.source.file.contains(".copilot/installed-plugins")
        }));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn vscode_installed_plugins_read_names_and_relative_paths() {
        let home = scratch("vscode-installed");
        write(
            &home,
            ".vscode/agent-plugins/installed.json",
            r#"{"version":1,"installed":[{"name":"alpha","relativePath":"plugins/alpha-1.0","pluginUri":"file:///tmp/alpha-1.0","marketplace":"acme"},{"pluginUri":"file:///home/u/.vscode/agent-plugins/beta-2.0/","marketplace":"vscode-market"}]}"#,
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        let alpha = read
            .plugins
            .iter()
            .find(|row| row.name == "alpha")
            .expect("the explicit-name plugin");
        assert_eq!(alpha.agent, "vscode");
        assert_eq!(alpha.marketplace.as_deref(), Some("acme"));
        assert_eq!(alpha.enabled, None);
        let beta = read
            .plugins
            .iter()
            .find(|row| row.name == "beta-2.0")
            .expect("the pluginUri fallback plugin");
        assert_eq!(beta.agent, "vscode");
        assert_eq!(beta.marketplace.as_deref(), Some("vscode-market"));
        assert_eq!(beta.enabled, None);
        assert_eq!(read.own_count("vscode"), Some(2));
        assert!(
            read.plugins
                .iter()
                .all(|row| row.source.file == "~/.vscode/agent-plugins/installed.json")
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn vscode_installed_plugins_wrong_shape_is_unknown() {
        let home = scratch("vscode-shape");
        write(
            &home,
            ".vscode/agent-plugins/installed.json",
            r#"{"installed":{}}"#,
        );
        let read = plugins_in(&home);
        assert_eq!(read.own_count("vscode"), None);
        let finding = read
            .findings
            .iter()
            .find(|finding| finding.kind == FindingKind::ConfigUnrecognised)
            .expect("the shape finding");
        assert!(
            finding.detail.contains("installed.json"),
            "{}",
            finding.detail
        );
        assert!(finding.detail.contains("installed"), "{}", finding.detail);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn nested_hooks_keep_presence_and_declared_state() {
        let home = scratch("nested");
        write(
            &home,
            ".claude/settings.json",
            r#"{"hooks":{"SessionStart":[{"matcher":"Bash","hooks":[{"type":"command","command":"echo start","timeout":30,"enabled":false}]}],"Stop":[{"type":"command","command":"echo stop"}]}}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 2, "{:?}", read.hooks);
        let start = read
            .hooks
            .iter()
            .find(|hook| hook.event == "SessionStart")
            .expect("the start hook");
        assert_eq!(start.enabled, Some(false));
        let stop = read
            .hooks
            .iter()
            .find(|hook| hook.event == "Stop")
            .expect("the stop hook");
        assert_eq!(stop.enabled, None);
        assert_eq!(read.own_count("claude"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn flat_hooks_are_one_row_per_event_state() {
        let home = scratch("flat");
        write(
            &home,
            ".cursor/hooks.json",
            r#"{"hooks":{"beforeShellExecution":[{"command":"echo one","type":"command"},{"url":"https://example.invalid/hook"},"echo two"]}}"#,
        );
        let read = hooks_in(&home);
        // Three declarations of the same event with the same unknown state are
        // one presence row: the command is never extracted.
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        assert_eq!(read.hooks[0].event, "beforeShellExecution");
        assert_eq!(read.hooks[0].enabled, None);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn toml_hooks_read_the_same_schema() {
        let home = scratch("toml-hooks");
        write(
            &home,
            ".codex/config.toml",
            "model = \"gpt-5\"\nwhen = 2026-12-11T09:00:00Z\n\n[[hooks.SessionStart]]\nmatcher = \"Bash\"\n\n[[hooks.SessionStart.hooks]]\ntype = \"command\"\ncommand = \"echo start\"\ntimeout = 10\n",
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        let hook = &read.hooks[0];
        assert_eq!(hook.event, "SessionStart");
        assert_eq!(hook.enabled, None);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn an_empty_hooks_file_is_zero_not_unknown() {
        let home = scratch("empty");
        write(&home, ".codex/config.toml", "");
        let read = hooks_in(&home);
        assert!(read.hooks.is_empty());
        assert_eq!(read.own_count("codex"), Some(0));
        assert!(
            !read
                .findings
                .iter()
                .any(|finding| finding.agents.contains(&"codex".to_string())),
            "{:?}",
            read.findings
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_malformed_source_is_unknown_and_a_blocker() {
        let home = scratch("malformed");
        write(
            &home,
            ".claude/settings.json",
            "{\"hooks\": {\"SessionStart\": [{\"command\": \"echo sk-test-only\"",
        );
        let read = hooks_in(&home);
        assert_eq!(read.own_count("claude"), None);
        assert!(
            read.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::ConfigUnparseable)
        );
        let serialized =
            serde_json::to_string(&(&read.findings, &read.probes)).expect("the readout serialises");
        assert!(!serialized.contains("sk-test-only"), "{serialized}");
        std::fs::remove_dir_all(&home).ok();
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_source_is_unknown() {
        use std::os::unix::fs::PermissionsExt;

        let home = scratch("unreadable");
        let path = home.join(".claude/settings.json");
        write(&home, ".claude/settings.json", "{\"hooks\":{}}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))
            .expect("remove read permission");
        // Root can read the file anyway; the environment, not the reader, is
        // the reason, so do not fail on it.
        if std::fs::read_to_string(&path).is_ok() {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).ok();
            std::fs::remove_dir_all(&home).ok();
            return;
        }

        let read = hooks_in(&home);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).ok();
        assert_eq!(read.own_count("claude"), None);
        assert!(
            read.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::ConfigUnreadable)
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_wrong_shape_names_the_key_and_stays_unknown() {
        let home = scratch("shape");
        write(&home, ".claude/settings.json", r#"{"hooks":"x"}"#);
        let read = hooks_in(&home);
        assert_eq!(read.own_count("claude"), None);
        let finding = read
            .findings
            .iter()
            .find(|finding| finding.kind == FindingKind::ConfigUnrecognised)
            .expect("the shape finding");
        assert!(finding.detail.contains("hooks"), "{}", finding.detail);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn hook_rows_carry_no_command_text() {
        let home = scratch("hook-secrets");
        write(
            &home,
            ".claude/settings.json",
            r#"{"hooks":{"SessionStart":[{"command":"run --token not-a-real-value --header \"Authorization: Bearer sk-test-only\" https://user:not-a-real-password@example.invalid/x"}]}}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1);
        let serialized = serde_json::to_string(&read.hooks[0]).expect("the hook serialises");
        for leaked in [
            "not-a-real-value",
            "sk-test-only",
            "not-a-real-password",
            "run --token",
        ] {
            assert!(
                !serialized.contains(leaked),
                "{leaked} leaked: {serialized}"
            );
        }
        assert!(
            !read
                .findings
                .iter()
                .any(|finding| finding.kind == FindingKind::SecretInPlaintext),
            "nothing was read, so nothing is reported"
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_disabled_plugin_is_counted_and_not_a_finding() {
        let home = scratch("disabled");
        write(
            &home,
            ".claude/settings.json",
            r#"{"enabledPlugins":{"quiet@market":false}}"#,
        );
        let read = plugins_in(&home);
        assert_eq!(read.own_count("claude"), Some(1));
        assert_eq!(read.plugins[0].enabled, Some(false));
        assert!(read.findings.is_empty(), "{:?}", read.findings);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn an_absent_source_is_zero_with_no_finding() {
        let home = scratch("absent");
        let read = plugins_in(&home);
        assert_eq!(read.own_count("claude"), Some(0));
        assert!(read.findings.is_empty(), "{:?}", read.findings);
        assert!(
            read.probes
                .iter()
                .any(|probe| probe.result == ProbeResult::Absent)
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn plugin_key_keeps_scopes_and_strips_versions() {
        assert_eq!(plugin_key("opencode-vibeguard@1.2.0"), "opencode-vibeguard");
        assert_eq!(plugin_key("@acme/plugin@1.2.0"), "@acme/plugin");
        assert_eq!(plugin_key("@acme/plugin"), "@acme/plugin");
        assert_eq!(plugin_key("./plugins/cmux-session.js"), "cmux-session");
        assert_eq!(plugin_key("/abs/path/foo.ts"), "foo");
        assert_eq!(plugin_key("cmux-session"), "cmux-session");
    }

    #[test]
    fn redaction_keeps_the_value_state_across_spaces() {
        let redacted = redact_command("run --token  not-a-real-value");
        assert!(!redacted.contains("not-a-real-value"), "{redacted}");
        assert!(redacted.contains(secrets::REDACTED), "{redacted}");
    }

    #[test]
    fn a_multi_owner_source_reports_one_row_per_owner() {
        let home = scratch("owners");
        let config = crate::paths::with_home(&home, crate::config::dir);
        std::fs::create_dir_all(&config).expect("config directory");
        std::fs::write(
            config.join("registry.toml"),
            r#"
[[plugins]]
path = "~/.demo/plugins.json"
format = "json_array"
keys = ["plugins"]
owners = ["claude", "codex"]
"#,
        )
        .expect("overlay");
        write(
            &home,
            ".demo/plugins.json",
            r#"{"plugins":["shared-plugin"]}"#,
        );

        let read =
            crate::paths::with_home(&home, || read_plugins(&tables_in(&crate::config::dir())));
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        assert_eq!(read.own_count("claude"), Some(1));
        assert_eq!(read.own_count("codex"), Some(1));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn yaml_allow_list_reads_enabled_and_disabled_names() {
        let home = scratch("hermes-allow");
        write(
            &home,
            ".hermes/config.yaml",
            "plugins:\n  enabled:\n    - alpha\n    - beta\n  disabled:\n    - beta\n",
        );
        let read = plugins_in(&home);
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert_eq!(by("alpha").enabled, Some(true));
        assert_eq!(by("beta").enabled, Some(false));
        assert_eq!(read.own_count("hermes"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn hermes_directory_requires_a_manifest_and_defaults_to_disabled() {
        let home = scratch("hermes-plugins");
        write(
            &home,
            ".hermes/config.yaml",
            "plugins:\n  enabled:\n    - alpha\n  disabled:\n    - beta\n",
        );
        write(&home, ".hermes/plugins/alpha/plugin.yaml", "name: alpha\n");
        write(&home, ".hermes/plugins/beta/plugin.yaml", "name: beta\n");
        write(&home, ".hermes/plugins/gamma/plugin.yaml", "name: gamma\n");
        // Reserved sub-categories are not general plugins, even with a
        // manifest in the sub-category directory.
        write(
            &home,
            ".hermes/plugins/platforms/plugin.yaml",
            "name: platforms\n",
        );
        // A directory without a manifest is not a plugin.
        write(&home, ".hermes/plugins/latent/notes.md", "not a plugin\n");

        let read = plugins_in(&home);
        let mut names: Vec<&str> = read.plugins.iter().map(|row| row.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["alpha", "beta", "gamma"]);
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert_eq!(by("alpha").enabled, Some(true));
        assert_eq!(by("beta").enabled, Some(false));
        assert_eq!(
            by("gamma").enabled,
            Some(false),
            "a discovered but unlisted plugin is disabled"
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn antigravity_reads_its_hook_set_and_gemini_reads_the_legacy_settings_hooks() {
        let home = scratch("agy-hooks");
        write(
            &home,
            ".gemini/config/hooks.json",
            r#"{"cmux":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"echo agy"}]}]}}"#,
        );
        write(
            &home,
            ".gemini/settings.json",
            r#"{"hooks":{"SessionStart":[{"command":"echo gemini"}]}}"#,
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 2, "{:?}", read.hooks);
        let agy = read
            .hooks
            .iter()
            .find(|hook| hook.event == "PreToolUse")
            .expect("agy's hook set is read");
        assert_eq!(agy.agent, "antigravity-cli");
        assert!(agy.source.file.ends_with(".gemini/config/hooks.json"));
        let gemini = read
            .hooks
            .iter()
            .find(|hook| hook.event == "SessionStart")
            .expect("Gemini CLI's settings hooks are read");
        assert_eq!(gemini.agent, "gemini");
        assert!(gemini.source.file.ends_with(".gemini/settings.json"));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn antigravity_ide_and_gemini_plugin_directories_are_read() {
        let home = scratch("agy-ide-plugins");
        write(
            &home,
            ".gemini/antigravity-ide/plugins/Google.securecoder.securecoder/plugin.json",
            r#"{"name":"securecoder"}"#,
        );
        write(
            &home,
            ".gemini/extensions/demo/gemini-extension.json",
            r#"{"name":"demo","version":"1.0.0"}"#,
        );
        let read = plugins_in(&home);
        let ide = read
            .plugins
            .iter()
            .find(|plugin| plugin.name == "Google.securecoder.securecoder")
            .unwrap_or_else(|| panic!("the IDE plugin is read: {:?}", read.plugins));
        assert_eq!(ide.agent, "antigravity");
        let gemini = read
            .plugins
            .iter()
            .find(|plugin| plugin.name == "demo")
            .unwrap_or_else(|| panic!("the Gemini extension is read: {:?}", read.plugins));
        assert_eq!(gemini.agent, "gemini");
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn yaml_nested_hooks_read_hermes_shell_shape() {
        let home = scratch("hermes-hooks");
        write(
            &home,
            ".hermes/config.yaml",
            "hooks:\n  on_session_start:\n    - command: echo start\n      timeout: 5\n",
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        let hook = &read.hooks[0];
        assert_eq!(hook.agent, "hermes");
        assert_eq!(hook.event, "on_session_start");
        assert_eq!(hook.enabled, None);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn hermes_gateway_hooks_are_inventoried_from_their_manifests() {
        let home = scratch("hermes-gateway");
        write(
            &home,
            ".hermes/hooks/audit/HOOK.yaml",
            "name: audit\nevents:\n  - agent:start\n  - agent:end\n",
        );
        write(
            &home,
            ".hermes/hooks/audit/handler.py",
            "def handle(**kw): pass\n",
        );
        // The vendor skips a directory without both files.
        write(
            &home,
            ".hermes/hooks/incomplete/HOOK.yaml",
            "name: incomplete\nevents:\n  - session:start\n",
        );

        let read = hooks_in(&home);
        let mut events: Vec<&str> = read.hooks.iter().map(|hook| hook.event.as_str()).collect();
        events.sort_unstable();
        assert_eq!(events, ["agent:end", "agent:start"]);
        assert!(read.hooks.iter().all(|hook| hook.enabled == Some(true)));
        assert_eq!(read.own_count("hermes"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn toml_array_hooks_read_event_and_type_fields() {
        let home = scratch("toml-array-hooks");
        write(
            &home,
            ".kimi/config.toml",
            "[[hooks]]\nevent = \"PostToolUse\"\nmatcher = \"Write\"\ncommand = \"echo kimi\"\ntimeout = 10\n",
        );
        write(
            &home,
            ".vibe/hooks.toml",
            "[[hooks]]\nname = \"guard\"\ntype = \"pre_tool\"\nmatch = \"bash\"\ncommand = \"echo vibe\"\n",
        );
        let read = hooks_in(&home);
        let by_agent = |agent: &str| {
            read.hooks
                .iter()
                .find(|hook| hook.agent == agent)
                .unwrap_or_else(|| panic!("{agent} has a hook"))
        };
        let kimi = by_agent("kimi");
        assert_eq!(kimi.event, "PostToolUse");
        let vibe = by_agent("vibe");
        assert_eq!(vibe.event, "pre_tool");
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn toml_flat_hooks_read_an_event_keyed_array() {
        let home = scratch("toml-flat-hooks");
        write(
            &home,
            ".jcode/config.toml",
            "[hooks]\nSessionStart = [\"echo start\"]\n",
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        assert_eq!(read.hooks[0].event, "SessionStart");
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn toml_flat_hooks_read_a_string_value() {
        let home = scratch("toml-flat-string-hooks");
        write(
            &home,
            ".jcode/config.toml",
            "[hooks]\nsession_start = \"'/path/hook.sh'\"\npre_tool = \"'/path/hook.sh'\"\n",
        );
        let read = hooks_in(&home);
        let mut events: Vec<&str> = read.hooks.iter().map(|hook| hook.event.as_str()).collect();
        events.sort_unstable();
        assert_eq!(events, ["pre_tool", "session_start"]);
        assert_eq!(read.own_count("jcode"), Some(2));
        assert!(read.findings.is_empty(), "{:?}", read.findings);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn codex_hooks_state_metadata_is_not_an_event() {
        let home = scratch("codex-hooks-state");
        write(
            &home,
            ".codex/config.toml",
            "[hooks.state.\"~/.codex/hooks.json:session_start:0:0\"]\nenabled = true\ntrusted_hash = \"sha256:test\"\n\n[[hooks.SessionStart]]\nmatcher = \"startup\"\n\n[[hooks.SessionStart.hooks]]\ntype = \"command\"\ncommand = \"echo start\"\n",
        );
        let read = hooks_in(&home);
        assert_eq!(read.hooks.len(), 1, "{:?}", read.hooks);
        assert_eq!(read.hooks[0].event, "SessionStart");
        assert_eq!(read.own_count("codex"), Some(1));
        assert!(read.findings.is_empty(), "{:?}", read.findings);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_json_hook_directory_reads_each_file() {
        let home = scratch("json-hook-dir");
        write(
            &home,
            ".grok/hooks/session.json",
            r#"{"hooks":{"SessionStart":[{"type":"command","command":"echo start"}]}}"#,
        );
        write(
            &home,
            ".grok/hooks/stop.json",
            r#"{"hooks":{"Stop":[{"type":"command","command":"echo stop"}]}}"#,
        );
        write(&home, ".grok/hooks/notes.txt", "ignored\n");
        let read = hooks_in(&home);
        let mut events: Vec<&str> = read.hooks.iter().map(|hook| hook.event.as_str()).collect();
        events.sort_unstable();
        assert_eq!(events, ["SessionStart", "Stop"]);
        assert_eq!(
            read.hooks
                .iter()
                .filter(|hook| hook.source.file.ends_with(".grok/hooks/session.json"))
                .count(),
            1
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn toml_array_plugins_read_vibe_enabled_plugins() {
        let home = scratch("vibe-plugins");
        write(
            &home,
            ".vibe/config.toml",
            "enabled_plugins = [\"alpha\", \"beta@market\"]\n",
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        let beta = read
            .plugins
            .iter()
            .find(|row| row.name == "beta")
            .expect("beta is a row");
        assert_eq!(beta.marketplace.as_deref(), Some("market"));
        assert_eq!(read.own_count("vibe"), Some(2));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_toml_allow_list_reads_both_agent_shapes() {
        let home = scratch("toml-allow");
        write(
            &home,
            ".vibe/config.toml",
            "enabled_plugins = [\"alpha\"]\ndisabled_plugins = [\"beta\"]\n",
        );
        // gptme's `plugins` table also holds `paths`; only the allow-list is a
        // plugin, and `paths` must never appear as one.
        write(
            &home,
            ".config/gptme/config.toml",
            "[plugins]\nenabled = [\"gamma\"]\npaths = [\"~/plugins\"]\n",
        );
        let read = plugins_in(&home);
        let by = |name: &str| {
            read.plugins
                .iter()
                .find(|row| row.name == name)
                .unwrap_or_else(|| panic!("{name} is a row"))
        };
        assert_eq!(by("alpha").enabled, Some(true));
        assert_eq!(by("beta").enabled, Some(false));
        assert_eq!(by("gamma").enabled, Some(true));
        assert!(
            read.plugins.iter().all(|row| row.name != "paths"),
            "a discovery path is not a plugin"
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn yaml_map_plugins_read_goose_extensions() {
        let home = scratch("goose-plugins");
        write(
            &home,
            ".config/goose/config.yaml",
            "extensions:\n  alpha:\n    enabled: true\n  beta:\n    enabled: false\n",
        );
        let read = plugins_in(&home);
        assert_eq!(read.plugins.len(), 2, "{:?}", read.plugins);
        assert_eq!(
            read.plugins
                .iter()
                .find(|row| row.name == "alpha")
                .map(|row| row.enabled),
            Some(Some(true))
        );
        assert_eq!(
            read.plugins
                .iter()
                .find(|row| row.name == "beta")
                .map(|row| row.enabled),
            Some(Some(false))
        );
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn ignored_directory_children_are_not_plugins() {
        let home = scratch("grok-ignore");
        write(
            &home,
            ".grok/plugins/marketplaces/cache/plugin.json",
            "{}\n",
        );
        write(&home, ".grok/plugins/known_marketplaces.json", "{}\n");
        write(&home, ".grok/plugins/real-plugin/readme.md", "one plugin\n");
        let read = plugins_in(&home);
        let names: Vec<&str> = read.plugins.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["real-plugin"]);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_manifest_directory_skips_children_without_the_manifest() {
        let home = scratch("qwen-manifest");
        write(&home, ".qwen/extensions/good/qwen-extension.json", "{}\n");
        write(&home, ".qwen/extensions/bad/other.txt", "not a plugin\n");
        let read = plugins_in(&home);
        let names: Vec<&str> = read.plugins.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["good"]);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_malformed_yaml_plugin_source_is_unknown() {
        let home = scratch("bad-yaml");
        write(&home, ".hermes/config.yaml", "plugins: [\n");
        let read = plugins_in(&home);
        assert_eq!(read.own_count("hermes"), None);
        assert!(
            read.findings
                .iter()
                .any(|finding| finding.kind == FindingKind::ConfigUnparseable)
        );
        std::fs::remove_dir_all(&home).ok();
    }
}
