//! MCP servers as each vendor declares them.
//!
//! Each vendor keeps servers in its own shape. Everything is normalised into
//! `McpServer`, provenance is preserved, and secret-looking values are replaced
//! before the row leaves the readers.
//!
//! The readers live in `readers`, the findings in `findings`; this module reads
//! every registered source and publishes the rows.

mod findings;
mod identity;
mod readers;

use findings::{divergence, secret_finding, unrecognised_shape};
use readers::{
    Entry, normalise, read_bionic_json, read_db, read_freemilk_json, read_hocon, read_json,
    read_nod, read_t3_json, read_toml, read_yaml, read_yaml_list, read_zero_json, toml_bool,
};

/// Nod's local-profile Postgres connection and its outcome type, shared
/// with the model-provider reader: one database, two tables, one way of
/// asking.
pub(crate) use readers::{NodRead, json_server_key, nod_connect};

use crate::model::{
    Finding, FindingCategory, FindingKind, FindingTarget, McpServer, Probe, ProbeResult, Provenance,
};
use crate::registry::{self, McpDbKind, McpFormat};

#[derive(Default)]
pub struct McpReadout {
    pub servers: Vec<McpServer>,
    pub findings: Vec<Finding>,
    pub probes: Vec<Probe>,
    /// Agents with at least one source that could not be read. Their own count
    /// is unknown, not zero, so the caller must not print a number for them.
    pub unknown: Vec<String>,
}

impl McpReadout {
    /// The count of server declarations an agent makes itself, or `None` when
    /// a source that could declare them could not be read. This counts
    /// declarations, not unique identities: the global `Counters.mcp_servers`
    /// is the unique count, and the agent panel shows this per-agent count.
    pub fn own_count(&self, agent: &str) -> Option<usize> {
        if self.unknown.iter().any(|id| id == agent) {
            return None;
        }
        Some(
            self.servers
                .iter()
                .filter(|server| server.agent == agent && !server.shared)
                .count(),
        )
    }
}

/// Which sources one read covers: all of them, or the one file a plan names.
enum Scope<'a> {
    All,
    File(&'a std::path::Path),
}

impl Scope<'_> {
    fn keep(&self, path: &std::path::Path) -> bool {
        match self {
            Scope::All => true,
            Scope::File(wanted) => path == *wanted,
        }
    }

    fn every_source(&self) -> bool {
        matches!(self, Scope::All)
    }
}

/// Read every source from one registry table. A scan passes the table it holds,
/// so a reload on another thread cannot swap a row's truth mid-scan.
pub fn read_all(tables: &registry::Merged) -> McpReadout {
    read_all_with(tables, &crate::cache::FileCache::default())
}

/// The same read, sharing one file cache with the other readers of a scan.
pub fn read_all_with(tables: &registry::Merged, files: &crate::cache::FileCache) -> McpReadout {
    read_with(tables, Scope::All, files)
}

/// Read only the sources that resolve to `file`: one row's file, not every
/// agent's MCP configuration.
pub fn read_one_file(tables: &registry::Merged, file: &std::path::Path) -> McpReadout {
    read_with(
        tables,
        Scope::File(file),
        &crate::cache::FileCache::default(),
    )
}

fn read_with(
    tables: &registry::Merged,
    scope: Scope<'_>,
    files: &crate::cache::FileCache,
) -> McpReadout {
    let mut out = McpReadout {
        servers: Vec::new(),
        findings: Vec::new(),
        probes: Vec::new(),
        unknown: Vec::new(),
    };

    // Two declared paths can resolve to one real file (Antigravity's App MCP
    // file is a symlink to the shared profile). Reading it twice would list
    // the same servers twice for one agent, so skip a repeat of the same file
    // read by the same source rule.
    let mut seen_files: Vec<(std::path::PathBuf, McpFormat, &str, &[&str])> = Vec::new();

    for source in tables
        .mcp()
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        if !scope.keep(&path) {
            continue;
        }
        let canonical = std::fs::canonicalize(&path).ok();
        if let Some(canonical) = &canonical
            && seen_files.iter().any(|(seen, format, key, owners)| {
                seen == canonical
                    && *format == source.format
                    && *key == source.key
                    && *owners == source.owners
            })
        {
            continue;
        }
        let (raw, display, probe_at) = if source.format == McpFormat::ZeroJson
            && !crate::paths::exists(&path)
        {
            // Zero's defaults belong to an installed Zero; its config
            // directory existing is the detection signal a missing file
            // leaves. A home with neither shows nothing for Zero.
            if !path.parent().is_some_and(crate::paths::exists) {
                continue;
            }
            let display = crate::paths::display(&path);
            out.probes.push(Probe {
                path: display.clone(),
                label: source.label.to_string(),
                result: ProbeResult::Absent,
                detail: Some("built-in defaults; no override file".to_string()),
            });
            (String::new(), display, out.probes.len() - 1)
        } else {
            let Some(read) = read_file(&mut out, source.label, &path, source.owners, files) else {
                continue;
            };
            read
        };
        if let Some(canonical) = canonical {
            seen_files.push((canonical, source.format, source.key, source.owners));
        }

        let parsed = match source.format {
            McpFormat::Json | McpFormat::Jsonc => read_json(&raw, source.key),
            McpFormat::Toml => read_toml(&raw, source.key),
            McpFormat::Yaml => read_yaml(&raw, source.key),
            McpFormat::YamlList => read_yaml_list(&raw, source.key),
            McpFormat::Hocon => read_hocon(&raw, source.key),
            McpFormat::T3Json => read_t3_json(&raw, source.key),
            McpFormat::FreeMilkJson => read_freemilk_json(&raw, source.key),
            McpFormat::ZeroJson => read_zero_json(&raw, source.key),
            McpFormat::BionicJson => read_bionic_json(&raw, source.key),
        };

        match parsed {
            Ok(read) => {
                // A key that is there but shaped differently is unknown, not
                // empty: saying nothing would report a broken file as a clean
                // one with no servers.
                if !read.unrecognised.is_empty() {
                    let (result, detail, finding) = unrecognised_shape(
                        &display,
                        source.label,
                        &read.unrecognised,
                        !read.rows.is_empty(),
                    );
                    out.probes[probe_at].result = result;
                    out.probes[probe_at].detail = Some(detail);
                    out.findings
                        .push(finding.about(source.owners.iter().copied()));
                    note_unknown(&mut out, source.owners);
                }
                publish(
                    &mut out,
                    read.rows,
                    source.owners,
                    registry::shared_readers(source.path.raw),
                    &display,
                    &raw,
                    Origin::File {
                        format: source.format,
                        key: source.key,
                    },
                );
                stamp_path(&mut out, &display, &path);
            }
            Err(_detail) => {
                out.findings.push(
                    Finding::new(
                        FindingCategory::Mcp,
                        FindingKind::ConfigUnparseable,
                        format!("{} config does not parse", source.label),
                        format!("{display}: the file has a syntax error. Its servers are unknown, not zero."),
                        Provenance::new(display.clone(), None),
                        None,
                    )
                    .about(source.owners.iter().copied())
                    .targeting(FindingTarget::File { path: display }),
                );
                note_unknown(&mut out, source.owners);
            }
        }
    }

    // Applications that store their servers in a database rather than a file.
    for source in registry::MCP_DB_SOURCES
        .iter()
        .filter(|source| source.path.applies_here())
    {
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        if !scope.keep(&path) {
            continue;
        }
        let display = crate::paths::display(&path);

        if !crate::paths::exists(&path) {
            out.probes.push(Probe {
                path: display,
                label: source.label.to_string(),
                result: ProbeResult::Absent,
                detail: Some(format!("`{}` table in the app database", source.table)),
            });
            continue;
        }

        match source.kind {
            McpDbKind::Sqlite => match read_db(&path, source.table) {
                Ok(servers) => found(&mut out, source, &display, &path, servers),
                // A table or column this build does not know is the vendor's
                // schema moving on, which is not the user's problem. A file
                // that cannot be opened still is.
                Err(detail) => {
                    let raise_finding = !schema_mismatch(&detail);
                    unreadable(&mut out, source, &display, detail, raise_finding)
                }
            },
            McpDbKind::Postgres => publish_nod(&mut out, source, &display, &path, read_nod(&path)),
        }
    }

    // Stores the vendor keeps where this product does not read: the count is
    // unknown, never zero, and the probe names the store without opening it.
    for source in registry::OPAQUE_MCP_SOURCES {
        if !scope.every_source() {
            continue;
        }
        note_unknown(&mut out, &[source.agent]);
        if !source.path.applies_here() {
            continue;
        }
        let Some(path) = crate::platform::resolve(&source.path) else {
            continue;
        };
        out.probes.push(Probe {
            path: crate::paths::display(&path),
            label: registry::agent(source.agent)
                .map(|def| def.name)
                .unwrap_or(source.agent)
                .to_string(),
            result: if crate::paths::exists(&path) {
                ProbeResult::Unreadable
            } else {
                ProbeResult::Absent
            },
            detail: Some(source.reason.to_string()),
        });
    }

    // A global switch (gptme's `[mcp] enabled`) turns every port of its agent
    // off at once, whatever the individual server entries declare.
    apply_gates(&mut out, files);

    // The comparison is a fact about the rows, so it is made once here, and
    // both the finding and the row marker come from that one pass. The panel
    // prints the names; it never compares two declarations itself.
    assign_display_names(&mut out.servers);
    let (diverged, labels) = divergence(&out.servers);
    out.findings.extend(diverged);
    for server in &mut out.servers {
        if let Some(fields) = labels.get(&server.id) {
            server.divergent = fields.clone();
        }
    }
    out.servers.sort_by(|a, b| {
        a.display_name
            .cmp(&b.display_name)
            .then(a.agent.cmp(&b.agent))
            .then(a.name.cmp(&b.name))
            .then(a.source.file.cmp(&b.source.file))
    });
    out
}

/// Choose one canonical display name per identity group from the declared
/// spellings. Each distinct declaration (by file and name) votes once, so a
/// shared-reader clone cannot swing the count; the most frequent spelling wins
/// after case folding, ties break lexically, and the result is lowercase.
fn assign_display_names(servers: &mut [McpServer]) {
    use std::collections::{BTreeMap, BTreeSet};
    let mut declarations: BTreeMap<String, BTreeSet<(String, String)>> = BTreeMap::new();
    for server in servers.iter() {
        declarations
            .entry(server.id.clone())
            .or_default()
            .insert((server.source.file.clone(), server.name.clone()));
    }
    let mut chosen: BTreeMap<String, String> = BTreeMap::new();
    for (id, rows) in &declarations {
        let mut votes: BTreeMap<String, usize> = BTreeMap::new();
        for (_, name) in rows {
            *votes.entry(name.to_lowercase()).or_default() += 1;
        }
        let best = votes
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(name, _)| name.clone());
        if let Some(best) = best {
            chosen.insert(id.clone(), best);
        }
    }
    for server in servers.iter_mut() {
        if let Some(name) = chosen.get(&server.id) {
            server.display_name = name.clone();
        }
    }
}

/// Apply each declared global MCP switch after every source is read. The
/// vendor's user-config merge decides: the strongest layer that declares the
/// key wins, and a row whose agent's switch is off is disabled.
fn apply_gates(out: &mut McpReadout, files: &crate::cache::FileCache) {
    for gate in registry::MCP_GATES {
        if gate_enabled(gate, files) {
            continue;
        }
        for row in out.servers.iter_mut().filter(|row| row.agent == gate.agent) {
            row.enabled = false;
        }
    }
}

fn gate_enabled(gate: &registry::McpGate, files: &crate::cache::FileCache) -> bool {
    for layer in gate.layers {
        if !layer.applies_here() {
            continue;
        }
        let Some(path) = crate::platform::resolve(layer) else {
            continue;
        };
        let Ok(raw) = files.read_to_string(&path) else {
            continue;
        };
        if let Some(enabled) = toml_bool(&raw, gate.key) {
            return enabled;
        }
    }
    gate.default_enabled
}

/// A source that answered: a found probe, then its rows.
fn found(
    out: &mut McpReadout,
    source: &registry::McpDbSource,
    display: &str,
    path: &std::path::Path,
    servers: Vec<(String, Entry)>,
) {
    out.probes.push(Probe {
        path: display.to_string(),
        label: source.label.to_string(),
        result: ProbeResult::Found,
        detail: Some(format!("`{}` table in the app database", source.table)),
    });
    let before = out.servers.len();
    publish(
        out,
        servers,
        source.owners,
        &[],
        display,
        "",
        Origin::Database,
    );
    // The rows name the app that owns them, so the panel can say where the
    // change belongs without looking the source up again.
    for row in out.servers.iter_mut().skip(before) {
        row.app = Some(source.label.to_string());
    }
    // Every database row carries its absolute path, for the desktop opener:
    // `display` is the `~` form a panel shows, which a shell would refuse.
    stamp_path(out, display, path);
}

/// A source that could not be read: its owners' counts become unknown. A file
/// the user owns raises a blocker; a schema the vendor owns does not.
fn unreadable(
    out: &mut McpReadout,
    source: &registry::McpDbSource,
    display: &str,
    detail: String,
    finding: bool,
) {
    out.probes.push(Probe {
        path: display.to_string(),
        label: source.label.to_string(),
        result: ProbeResult::Unreadable,
        detail: Some(detail.clone()),
    });
    note_unknown(out, source.owners);
    if finding {
        out.findings.push(
            Finding::new(
                FindingCategory::Mcp,
                FindingKind::ConfigUnreadable,
                format!("{} database cannot be read", source.label),
                format!("{display}: {detail}. Its servers are unknown, not zero."),
                Provenance::new(display.to_string(), None),
                None,
            )
            .about(source.owners.iter().copied())
            .targeting(FindingTarget::AppDatabase {
                app: source.label.to_string(),
                path: display.to_string(),
            }),
        );
    }
}

/// Nod's answer: rows, a closed app, or a table this build does not understand.
/// Only the last two leave the count unknown, and neither is the user's fault.
fn publish_nod(
    out: &mut McpReadout,
    source: &registry::McpDbSource,
    display: &str,
    path: &std::path::Path,
    read: NodRead,
) {
    match read {
        NodRead::Servers(servers) => found(out, source, display, path, servers),
        NodRead::NotRunning => {
            note_unknown(out, source.owners);
            out.probes.push(Probe {
                path: display.to_string(),
                label: source.label.to_string(),
                result: ProbeResult::Absent,
                detail: Some(format!("`{}` table, database not running", source.table)),
            });
        }
        NodRead::Unreadable(detail) => unreadable(out, source, display, detail, false),
    }
}

/// An application database whose shape this build does not know. Both app
/// databases follow one rule: the count is unknown and no finding is raised,
/// because the vendor owns the schema and promises no compatibility.
fn schema_mismatch(detail: &str) -> bool {
    detail.contains("no such table") || detail.contains("no such column")
}

/// Record that an agent's server list could not be known. The count is then
/// `None`, so every surface shows `—` instead of a false zero.
fn note_unknown(out: &mut McpReadout, owners: &[&str]) {
    for owner in owners {
        if !out.unknown.iter().any(|id| id == owner) {
            out.unknown.push((*owner).to_string());
        }
    }
}

/// Resolve one file source and read it, with the probes and findings every
/// reader shares. `None` means nothing to parse: absent, or unreadable (which
/// makes the owners' counts unknown).
fn read_file(
    out: &mut McpReadout,
    label: &str,
    path: &std::path::Path,
    owners: &[&str],
    files: &crate::cache::FileCache,
) -> Option<(String, String, usize)> {
    // Read first: a metadata error (a parent the process cannot reach) is not
    // the same fact as a file that is not there, and must not become "absent".
    let read = crate::source::read_source_file(
        &mut crate::source::Sinks {
            probes: &mut out.probes,
            findings: &mut out.findings,
            unknown: &mut out.unknown,
        },
        path,
        label,
        files,
        owners,
        |display, err| {
            Finding::new(
                FindingCategory::Mcp,
                FindingKind::ConfigUnreadable,
                format!("{label} config cannot be read"),
                format!("{display}: {err}"),
                Provenance::new(display.to_string(), None),
                None,
            )
            .about(owners.iter().copied())
            .targeting(FindingTarget::File {
                path: display.to_string(),
            })
        },
    )?;
    Some((read.raw, read.display, read.probe_at))
}

/// Give every row from this file its absolute path, for the desktop opener.
fn stamp_path(out: &mut McpReadout, display: &str, path: &std::path::Path) {
    let absolute = path.display().to_string();
    for row in out.servers.iter_mut() {
        if row.source.file == display && row.source.path.is_none() {
            row.source.path = Some(absolute.clone());
        }
    }
}

/// Where a row came from, which decides what the user can do with it.
#[derive(Clone, Copy)]
enum Origin {
    /// A config file, named by its format and key; it may be editable.
    File {
        format: McpFormat,
        key: &'static str,
    },
    /// An application database: the app owns the write.
    Database,
}

/// Turn one parsed server list into rows: a plaintext-secret finding, plus one
/// entry per agent that loads the source. A disabled server is a port state,
/// never a finding.
fn publish(
    out: &mut McpReadout,
    parsed: Vec<(String, Entry)>,
    owners: &[&str],
    readers: &[&str],
    display: &str,
    raw: &str,
    origin: Origin,
) {
    let read_only = matches!(origin, Origin::Database);
    let writable = match origin {
        Origin::File { format, key } => format.writable_under(key),
        Origin::Database => false,
    };
    for (name, entry) in parsed {
        let mut base = normalise(&name, entry, owners, readers, display, raw);
        base.read_only = read_only;
        base.writable = writable && !read_only;
        // A shared row is another agent's declaration; only its owner can
        // plan the edit, so the reader's copy is not writable either.
        if let Some(finding) = secret_finding(&base, display, raw) {
            out.findings.push(finding);
        }
        // A disabled server is a deliberate setting, not a fault: it is shown
        // as a port state in the matrix and never raised as a finding.
        // One row per agent that actually loads the source: its owners first,
        // then the tools that only read it.
        let mut attributed: Vec<McpServer> = owners
            .iter()
            .map(|agent| {
                let mut row = base.clone();
                row.agent = agent.to_string();
                row.shared = false;
                row
            })
            .collect();
        attributed.extend(readers.iter().map(|agent| {
            let mut row = base.clone();
            row.agent = agent.to_string();
            row.shared = true;
            row.writable = false;
            row
        }));
        if attributed.is_empty() {
            // A shared source nobody reads still exists on disk.
            attributed.push(base);
        }
        out.servers.extend(attributed);
    }
}

#[cfg(test)]
mod tests {
    use super::readers::entry_from_db;
    use super::*;
    use crate::model::{McpEditState, ProbeResult, Transport};
    use crate::secrets;

    /// An encrypted store is not an empty one: the agent's count must read
    /// unknown, never zero, even when the store's path is absent on this box.
    #[test]
    fn an_opaque_store_makes_the_count_unknown_not_zero() {
        let home = std::env::temp_dir().join(format!("atb-mcp-opaque-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let readout = read_all(&tables);
            assert_eq!(readout.own_count("raycast"), None);
            assert!(readout.unknown.iter().any(|id| id == "raycast"));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn bionic_ng_mcp_reads_streamable_http_server() {
        let home = std::env::temp_dir().join(format!(
            "atb-mcp-bionic-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".lmstudio/apps/bionic/.internal")).unwrap();
        std::fs::write(
            home.join(".lmstudio/apps/bionic/.internal/ng-mcp.json"),
            r#"{
  "servers": [
    {
      "id": "11111111-1111-1111-1111-111111111111",
      "name": "Exa",
      "enabled": true,
      "iconOrigin": "builtin",
      "connection": {
        "type": "streamableHttp",
        "url": "https://mcp.exa.ai/mcp",
        "headers": {},
        "auth": { "type": "oauth" }
      }
    },
    {
      "id": "22222222-2222-2222-2222-222222222222",
      "name": "Off",
      "enabled": false,
      "connection": {
        "type": "http",
        "url": "https://off.example.invalid/mcp"
      }
    }
  ]
}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let exa = out
                .servers
                .iter()
                .find(|server| server.agent == "bionic" && server.name == "Exa")
                .expect("the Exa server");
            assert!(exa.enabled);
            assert_eq!(exa.transport, Transport::Http);
            assert_eq!(exa.url.as_deref(), Some("https://mcp.exa.ai/mcp"));
            assert_eq!(
                exa.source.file,
                "~/.lmstudio/apps/bionic/.internal/ng-mcp.json"
            );
            assert!(!exa.writable);
            let off = out
                .servers
                .iter()
                .find(|server| server.agent == "bionic" && server.name == "Off")
                .expect("the disabled server");
            assert!(!off.enabled);
            assert_eq!(out.own_count("bionic"), Some(2));
            assert!(
                out.findings
                    .iter()
                    .all(|finding| finding.kind != FindingKind::ConfigUnrecognised),
                "{:?}",
                out.findings
            );
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn bionic_ng_mcp_wrong_servers_shape_is_unrecognised() {
        let read = super::readers::read_bionic_json(
            r#"{ "servers": { "Exa": { "url": "https://mcp.exa.ai/mcp" } } }"#,
            "servers",
        )
        .expect("the file parses");
        assert!(read.rows.is_empty());
        assert!(!read.unrecognised.is_empty(), "{:?}", read.unrecognised);
        let read = super::readers::read_bionic_json(
            r#"{ "servers": [ { "enabled": true } ] }"#,
            "servers",
        )
        .expect("the file parses");
        assert!(read.rows.is_empty());
        assert!(!read.unrecognised.is_empty(), "{:?}", read.unrecognised);
    }

    #[test]
    fn bionic_ng_mcp_redacts_header_secret() {
        let home = std::env::temp_dir().join(format!(
            "atb-mcp-bionic-secret-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".lmstudio/apps/bionic/.internal")).unwrap();
        std::fs::write(
            home.join(".lmstudio/apps/bionic/.internal/ng-mcp.json"),
            r#"{
  "servers": [
    {
      "id": "33333333-3333-3333-3333-333333333333",
      "name": "Leaky",
      "enabled": true,
      "connection": {
        "type": "streamableHttp",
        "url": "https://leaky.example.invalid/mcp",
        "headers": { "Authorization": "Bearer sk-fixture-bionic-ng-99887766" }
      }
    }
  ]
}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let row = out
                .servers
                .iter()
                .find(|server| server.agent == "bionic" && server.name == "Leaky")
                .expect("the leaky server");
            assert_eq!(
                row.headers.get("Authorization").map(String::as_str),
                Some(secrets::REDACTED)
            );
            assert!(
                out.findings
                    .iter()
                    .any(|finding| finding.kind == FindingKind::SecretInPlaintext),
                "{:?}",
                out.findings
            );
            let serialized = serde_json::to_string(&out.servers).unwrap()
                + &serde_json::to_string(&out.findings).unwrap();
            assert!(!serialized.contains("sk-fixture-bionic-ng-99887766"));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn bionic_ng_mcp_redacts_auth_token_and_oauth_client_secret() {
        let home = std::env::temp_dir().join(format!(
            "atb-mcp-bionic-auth-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".lmstudio/apps/bionic/.internal")).unwrap();
        std::fs::write(
            home.join(".lmstudio/apps/bionic/.internal/ng-mcp.json"),
            r#"{
  "servers": [
    {
      "id": "44444444-4444-4444-4444-444444444444",
      "name": "Bearer",
      "enabled": true,
      "connection": {
        "type": "streamableHttp",
        "url": "https://bearer.example.invalid/mcp",
        "headers": {},
        "auth": { "type": "bearerToken", "token": "sk-fixture-bionic-auth-token-123456789" }
      }
    },
    {
      "id": "55555555-5555-5555-5555-555555555555",
      "name": "OAuth",
      "enabled": true,
      "connection": {
        "type": "streamableHttp",
        "url": "https://oauth.example.invalid/mcp",
        "headers": {},
        "auth": {
          "type": "oauth",
          "client": { "clientId": "client-id", "clientSecret": "sk-fixture-bionic-client-secret-987654321" }
        }
      }
    }
  ]
}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let bearer = out
                .servers
                .iter()
                .find(|server| server.agent == "bionic" && server.name == "Bearer")
                .expect("the bearer server");
            assert!(
                bearer
                    .redacted
                    .iter()
                    .any(|label| label.starts_with("auth.token")),
                "{:?}",
                bearer.redacted
            );
            let oauth = out
                .servers
                .iter()
                .find(|server| server.agent == "bionic" && server.name == "OAuth")
                .expect("the oauth server");
            assert!(
                oauth
                    .redacted
                    .iter()
                    .any(|label| label.starts_with("auth.client.clientSecret")),
                "{:?}",
                oauth.redacted
            );
            assert_eq!(
                out.findings
                    .iter()
                    .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
                    .count(),
                2,
                "{:?}",
                out.findings
            );
            let serialized = serde_json::to_string(&out.servers).unwrap()
                + &serde_json::to_string(&out.findings).unwrap();
            assert!(!serialized.contains("sk-fixture-bionic-auth-token-123456789"));
            assert!(!serialized.contains("sk-fixture-bionic-client-secret-987654321"));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A missing leaf under a mapping is absent; only a hop through a scalar
    /// is an unrecognised shape.
    #[test]
    fn a_missing_leaf_under_a_mapping_is_absent_not_wrong() {
        let read = read_json(r#"{"amp": {}}"#, "amp.mcpServers").unwrap();
        assert!(read.rows.is_empty());
        assert!(read.unrecognised.is_empty(), "{:?}", read.unrecognised);

        let read = read_json(r#"{"amp": 3}"#, "amp.mcpServers").unwrap();
        assert!(
            !read.unrecognised.is_empty(),
            "a hop through a scalar is unknown"
        );
    }

    /// One file's rows, not every agent's configuration.
    #[test]
    fn read_one_file_reads_only_the_named_source() {
        let home = std::env::temp_dir().join(format!("atb-mcp-one-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".cursor")).unwrap();
        std::fs::write(
            home.join(".claude.json"),
            r#"{"mcpServers":{"s":{"command":"run"}}}"#,
        )
        .unwrap();
        std::fs::write(
            home.join(".cursor/mcp.json"),
            r#"{"mcpServers":{"other":{"command":"run"}}}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let one = read_one_file(&tables, &home.join(".claude.json"));
            // One declaration can become a row per agent that reads the file,
            // but only this file's server appears.
            assert!(!one.servers.is_empty());
            let names: Vec<&str> = one.servers.iter().map(|s| s.name.as_str()).collect();
            assert!(names.iter().all(|name| *name == "s"), "{names:?}");
            let all = read_all(&tables);
            assert!(
                all.servers.iter().any(|s| s.name == "other"),
                "the second source exists in the full read"
            );
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    fn cody_home(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "atb-mcp-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".sourcegraph")).unwrap();
        root
    }

    #[test]
    fn hocon_settings_file_reads_cody_servers_and_redacts_a_literal_secret() {
        let home = cody_home("cody-hocon");
        std::fs::write(
            home.join(".sourcegraph/cody_settings.json"),
            r#"
// Cody settings
cody.mcpServers {
  demo {
    command = "run"
    env {
      API_KEY = "sk-fixture-token-99887766"
      TZ = "UTC"
    }
  }
  other {
    command = "other-run"
    env { TZ = "UTC" }
  }
}
"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let rows: Vec<&McpServer> = out
                .servers
                .iter()
                .filter(|server| server.agent == "cody")
                .collect();
            assert_eq!(rows.len(), 2, "{:?}", out.servers);
            assert_eq!(out.own_count("cody"), Some(2));
            let secrets: Vec<&Finding> = out
                .findings
                .iter()
                .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
                .collect();
            assert_eq!(secrets.len(), 1, "{:?}", out.findings);
            assert_eq!(secrets[0].severity, crate::model::Severity::Blocker);
            let serialized = serde_json::to_string(&out.servers).unwrap()
                + &serde_json::to_string(&out.findings).unwrap();
            assert!(!serialized.contains("sk-fixture-token-99887766"));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn malformed_hocon_is_a_config_unparseable_finding_and_unknown_count() {
        let home = cody_home("cody-bad-hocon");
        std::fs::write(
            home.join(".sourcegraph/cody_settings.json"),
            "{ cody.mcpServers = { broken = ",
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let finding = out
                .findings
                .iter()
                .find(|finding| finding.kind == FindingKind::ConfigUnparseable)
                .unwrap_or_else(|| panic!("a parse finding: {:?}", out.findings));
            assert_eq!(finding.severity, crate::model::Severity::Blocker);
            assert_eq!(finding.evidence.file, "~/.sourcegraph/cody_settings.json");
            assert!(
                finding.detail.contains("unknown, not zero"),
                "{}",
                finding.detail
            );
            assert!(out.unknown.iter().any(|id| id == "cody"));
            assert_eq!(out.own_count("cody"), None);
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn gemini_and_antigravity_sources_attribute_and_dedupe_a_symlinked_mcp_file() {
        let home = std::env::temp_dir().join(format!(
            "atb-mcp-gemini-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".gemini/config")).unwrap();
        std::fs::create_dir_all(home.join(".gemini/antigravity")).unwrap();
        std::fs::create_dir_all(home.join(".gemini/antigravity-ide")).unwrap();
        std::fs::write(
            home.join(".gemini/settings.json"),
            r#"{"mcpServers":{"legacy-server":{"command":"echo","args":["legacy"]}}}"#,
        )
        .unwrap();
        std::fs::write(
            home.join(".gemini/config/mcp_config.json"),
            r#"{"mcpServers":{"shared-server":{"command":"echo","args":["shared"]}}}"#,
        )
        .unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            home.join(".gemini/config/mcp_config.json"),
            home.join(".gemini/antigravity/mcp_config.json"),
        )
        .unwrap();
        std::fs::write(
            home.join(".gemini/antigravity-ide/mcp_config.json"),
            r#"{"mcpServers":{"ide-server":{"command":"echo","args":["ide"]}}}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let legacy: Vec<&McpServer> = out
                .servers
                .iter()
                .filter(|server| server.name == "legacy-server")
                .collect();
            assert_eq!(legacy.len(), 1, "{:?}", out.servers);
            assert_eq!(legacy[0].agent, "gemini");
            let shared: Vec<&McpServer> = out
                .servers
                .iter()
                .filter(|server| server.name == "shared-server")
                .collect();
            let shared_owner: Vec<&&McpServer> = shared
                .iter()
                .filter(|server| server.agent == "antigravity-cli")
                .collect();
            assert_eq!(
                shared_owner.len(),
                1,
                "the symlinked App file reads once: {:?}",
                out.servers
            );
            assert!(!shared_owner[0].shared);
            assert!(
                shared
                    .iter()
                    .any(|server| server.agent == "antigravity" && server.shared),
                "the IDE row reads the shared profile: {:?}",
                shared
            );
            let ide: Vec<&McpServer> = out
                .servers
                .iter()
                .filter(|server| server.name == "ide-server")
                .collect();
            assert_eq!(ide.len(), 1, "{:?}", out.servers);
            assert_eq!(ide[0].agent, "antigravity");
            assert_eq!(out.own_count("gemini"), Some(1));
            assert_eq!(out.own_count("antigravity"), Some(1));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn an_empty_antigravity_ide_mcp_file_is_a_finding_and_unknown_count() {
        let home = std::env::temp_dir().join(format!("atb-mcp-agy-ide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".gemini/antigravity-ide")).unwrap();
        std::fs::write(home.join(".gemini/antigravity-ide/mcp_config.json"), "").unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            assert!(
                out.findings.iter().any(|finding| {
                    finding.kind == FindingKind::ConfigUnparseable
                        && finding
                            .evidence
                            .file
                            .ends_with(".gemini/antigravity-ide/mcp_config.json")
                }),
                "{:?}",
                out.findings
            );
            assert!(out.unknown.iter().any(|id| id == "antigravity"));
            assert_eq!(out.own_count("antigravity"), None);
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn poolside_settings_reads_stdio_and_transport_servers_and_redacts_a_secret() {
        let home = std::env::temp_dir().join(format!(
            "atb-mcp-poolside-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".config/poolside")).unwrap();
        std::fs::write(
            home.join(".config/poolside/settings.yaml"),
            r#"mcp_servers:
  filesystem:
    command: node
    args:
      - server.js
    env:
      NODE_ENV: production
  remote:
    transport:
      type: http
      url: https://mcp.example.com/mcp
      headers:
        - "Authorization: Bearer ctx7sk-fixture-poolside-token-99887766"
        - "X-Workspace: docs"
  off:
    command: npx
    disabled: true
"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            assert_eq!(out.own_count("poolside"), Some(3));
            let rows: Vec<&McpServer> = out
                .servers
                .iter()
                .filter(|server| server.agent == "poolside")
                .collect();
            assert_eq!(rows.len(), 3, "{:?}", out.servers);
            assert!(
                rows.iter()
                    .all(|row| row.source.file == "~/.config/poolside/settings.yaml")
            );
            let filesystem = rows
                .iter()
                .find(|row| row.name == "filesystem")
                .expect("the filesystem row");
            assert_eq!(filesystem.command.as_deref(), Some("node"));
            assert_eq!(filesystem.args, ["server.js"]);
            assert_eq!(
                filesystem.env.get("NODE_ENV").map(String::as_str),
                Some("production")
            );
            assert_eq!(filesystem.transport, Transport::Stdio);
            let remote = rows
                .iter()
                .find(|row| row.name == "remote")
                .expect("the remote row");
            assert_eq!(remote.transport, Transport::Http);
            assert_eq!(remote.url.as_deref(), Some("https://mcp.example.com/mcp"));
            assert_eq!(
                remote.headers.get("X-Workspace").map(String::as_str),
                Some("docs")
            );
            assert_eq!(
                remote.headers.get("Authorization").map(String::as_str),
                Some(secrets::REDACTED)
            );
            let off = rows
                .iter()
                .find(|row| row.name == "off")
                .expect("the disabled row");
            assert!(!off.enabled);
            let secret_findings: Vec<&Finding> = out
                .findings
                .iter()
                .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
                .collect();
            assert_eq!(secret_findings.len(), 1, "{:?}", out.findings);
            assert_eq!(secret_findings[0].severity, crate::model::Severity::Blocker);
            let serialized = serde_json::to_string(&out.servers).unwrap()
                + &serde_json::to_string(&out.findings).unwrap();
            assert!(!serialized.contains("ctx7sk-fixture-poolside-token-99887766"));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn poolside_malformed_transport_is_unrecognised_and_unknown() {
        let home = std::env::temp_dir().join(format!(
            "atb-mcp-poolside-bad-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".config/poolside")).unwrap();
        std::fs::write(
            home.join(".config/poolside/settings.yaml"),
            r#"mcp_servers:
  broken:
    transport:
      type: http
  leaky:
    transport:
      type: http
      url: https://mcp.example.com/mcp
      headers: "Authorization: Bearer ctx7sk-fixture-poolside-bad-99887766"
"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let finding = out
                .findings
                .iter()
                .find(|finding| finding.kind == FindingKind::ConfigUnrecognised)
                .unwrap_or_else(|| panic!("an unrecognised-shape finding: {:?}", out.findings));
            assert!(finding.detail.contains("broken"), "{}", finding.detail);
            assert!(
                finding.detail.contains("`transport.headers`"),
                "{}",
                finding.detail
            );
            assert!(out.unknown.iter().any(|id| id == "poolside"));
            assert_eq!(out.own_count("poolside"), None);
            let serialized = serde_json::to_string(&out.servers).unwrap()
                + &serde_json::to_string(&out.findings).unwrap();
            assert!(!serialized.contains("ctx7sk-fixture-poolside-bad-99887766"));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn t3_settings_reads_transport_and_flat_servers_and_redacts_a_secret() {
        let home = std::env::temp_dir().join(format!("atb-mcp-t3-stdio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".t3/userdata")).unwrap();
        std::fs::write(
            home.join(".t3/userdata/settings.json"),
            r#"{
  "mcpServers": {
    "supabase": {
      "enabled": true,
      "transport": {
        "type": "stdio",
        "command": "npx",
        "args": ["-y", "supabase-mcp"],
        "env": [{ "name": "SUPABASE_TOKEN", "value": "sk-fixture-token-99887766", "sensitive": true }]
      }
    },
    "linear": {
      "enabled": false,
      "url": "https://mcp.linear.app/mcp",
      "headers": { "X-Workspace": "${LINEAR_WORKSPACE}" }
    }
  },
  "projectSettingsOverrides": {
    "project-1": { "mcpServers": { "ignored": { "command": "nope" } } }
  }
}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            assert_eq!(out.own_count("t3code"), Some(2));
            let rows: Vec<&McpServer> = out
                .servers
                .iter()
                .filter(|server| server.agent == "t3code")
                .collect();
            assert_eq!(rows.len(), 2, "{:?}", out.servers);
            assert!(
                rows.iter()
                    .all(|row| row.source.file == "~/.t3/userdata/settings.json")
            );
            let supabase = rows
                .iter()
                .find(|row| row.name == "supabase")
                .expect("the supabase row");
            assert_eq!(supabase.command.as_deref(), Some("npx"));
            assert_eq!(supabase.args, ["-y", "supabase-mcp"]);
            let linear = rows
                .iter()
                .find(|row| row.name == "linear")
                .expect("the linear row");
            assert!(!linear.enabled);
            assert_eq!(
                linear.headers.get("X-Workspace").map(String::as_str),
                Some("${LINEAR_WORKSPACE}")
            );
            assert!(out.servers.iter().all(|server| server.name != "ignored"));
            let secrets: Vec<&Finding> = out
                .findings
                .iter()
                .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
                .collect();
            assert_eq!(secrets.len(), 1, "{:?}", out.findings);
            assert_eq!(secrets[0].severity, crate::model::Severity::Blocker);
            let serialized = serde_json::to_string(&out.servers).unwrap()
                + &serde_json::to_string(&out.findings).unwrap();
            assert!(!serialized.contains("sk-fixture-token-99887766"));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn malformed_t3_settings_is_a_blocker_and_unknown_count() {
        let home = std::env::temp_dir().join(format!("atb-mcp-t3-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".t3/userdata")).unwrap();
        std::fs::write(
            home.join(".t3/userdata/settings.json"),
            "{ \"mcpServers\": ",
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let finding = out
                .findings
                .iter()
                .find(|finding| finding.kind == FindingKind::ConfigUnparseable)
                .unwrap_or_else(|| panic!("a parse finding: {:?}", out.findings));
            assert_eq!(finding.severity, crate::model::Severity::Blocker);
            assert_eq!(finding.evidence.file, "~/.t3/userdata/settings.json");
            assert!(
                finding.detail.contains("unknown, not zero"),
                "{}",
                finding.detail
            );
            assert!(out.unknown.iter().any(|id| id == "t3code"));
            assert_eq!(out.own_count("t3code"), None);
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn t3_saved_redacted_values_are_not_plaintext_credentials() {
        let home = std::env::temp_dir().join(format!("atb-mcp-t3-stored-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".t3/userdata")).unwrap();
        std::fs::write(
            home.join(".t3/userdata/settings.json"),
            r#"{
  "mcpServers": {
    "local": {
      "enabled": true,
      "transport": {
        "type": "stdio",
        "command": "npx",
        "args": ["-y", "local-mcp"],
        "env": [{ "name": "SUPABASE_TOKEN", "value": "", "sensitive": true, "valueRedacted": true }]
      }
    },
    "remote": {
      "enabled": true,
      "transport": {
        "type": "http",
        "url": "https://mcp.example.com/mcp",
        "headers": [{ "name": "Authorization", "value": "", "sensitive": true, "valueRedacted": true }]
      }
    }
  }
}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            assert_eq!(out.own_count("t3code"), Some(2));
            assert!(
                out.findings
                    .iter()
                    .all(|finding| finding.kind != FindingKind::SecretInPlaintext),
                "{:?}",
                out.findings
            );
            let local = out
                .servers
                .iter()
                .find(|server| server.agent == "t3code" && server.name == "local")
                .expect("the local row");
            assert_eq!(
                local.env.get("SUPABASE_TOKEN").map(String::as_str),
                Some("")
            );
            assert!(local.redacted.is_empty(), "{:?}", local.redacted);
            let remote = out
                .servers
                .iter()
                .find(|server| server.agent == "t3code" && server.name == "remote")
                .expect("the remote row");
            assert_eq!(
                remote.headers.get("Authorization").map(String::as_str),
                Some("")
            );
            assert!(remote.redacted.is_empty(), "{:?}", remote.redacted);
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn t3_saved_sensitive_values_are_redacted_without_a_known_prefix() {
        let home = std::env::temp_dir().join(format!("atb-mcp-t3-plain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".t3/userdata")).unwrap();
        std::fs::write(
            home.join(".t3/userdata/settings.json"),
            r#"{
  "mcpServers": {
    "local": {
      "transport": {
        "type": "stdio",
        "command": "npx",
        "env": [{ "name": "DEMO_SETTING", "value": "plain-password-hunter2", "sensitive": true }]
      }
    },
    "remote": {
      "transport": {
        "type": "http",
        "url": "https://mcp.example.com/mcp",
        "headers": [{ "name": "X-Custom", "value": "plain-header-hunter3", "sensitive": true }]
      }
    }
  }
}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            assert_eq!(
                out.findings
                    .iter()
                    .filter(|finding| finding.kind == FindingKind::SecretInPlaintext)
                    .count(),
                2,
                "{:?}",
                out.findings
            );
            let local = out
                .servers
                .iter()
                .find(|server| server.agent == "t3code" && server.name == "local")
                .expect("the local row");
            assert_eq!(
                local.env.get("DEMO_SETTING").map(String::as_str),
                Some(secrets::REDACTED)
            );
            assert!(
                !local.snippet.contains("plain-password-hunter2"),
                "{}",
                local.snippet
            );
            let remote = out
                .servers
                .iter()
                .find(|server| server.agent == "t3code" && server.name == "remote")
                .expect("the remote row");
            assert_eq!(
                remote.headers.get("X-Custom").map(String::as_str),
                Some(secrets::REDACTED)
            );
            assert!(
                !remote.snippet.contains("plain-header-hunter3"),
                "{}",
                remote.snippet
            );
            let serialized = serde_json::to_string(&out.servers).unwrap()
                + &serde_json::to_string(&out.findings).unwrap();
            assert!(!serialized.contains("plain-password-hunter2"));
            assert!(!serialized.contains("plain-header-hunter3"));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn t3_saved_wrong_env_and_header_shapes_are_unrecognised_and_unknown() {
        let home = std::env::temp_dir().join(format!("atb-mcp-t3-shape-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".t3/userdata")).unwrap();
        std::fs::write(
            home.join(".t3/userdata/settings.json"),
            r#"{
  "mcpServers": {
    "local": {
      "transport": { "type": "stdio", "command": "npx", "env": "API_KEY=x" }
    },
    "remote": {
      "transport": {
        "type": "http",
        "url": "https://mcp.example.com/mcp",
        "headers": [{ "value": "Bearer ${TOKEN}" }]
      }
    }
  }
}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let finding = out
                .findings
                .iter()
                .find(|finding| finding.kind == FindingKind::ConfigUnrecognised)
                .unwrap_or_else(|| panic!("an unrecognised-shape finding: {:?}", out.findings));
            assert!(finding.detail.contains("`env`"), "{}", finding.detail);
            assert!(
                finding.detail.contains("`headers[0]`"),
                "{}",
                finding.detail
            );
            assert!(out.unknown.iter().any(|id| id == "t3code"));
            assert_eq!(out.own_count("t3code"), None);
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[cfg(unix)]
    #[test]
    fn t3_settings_unreadable_is_a_finding_and_unknown_count() {
        use std::os::unix::fs::PermissionsExt;
        let home =
            std::env::temp_dir().join(format!("atb-mcp-t3-unreadable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".t3/userdata")).unwrap();
        let path = home.join(".t3/userdata/settings.json");
        std::fs::write(&path, r#"{"mcpServers":{}}"#).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_to_string(&path).is_ok() {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).ok();
            let _ = std::fs::remove_dir_all(&home);
            return;
        }
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            assert_eq!(out.own_count("t3code"), None);
            assert!(
                out.findings
                    .iter()
                    .any(|finding| finding.kind == FindingKind::ConfigUnreadable)
            );
        });
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).ok();
        let _ = std::fs::remove_dir_all(&home);
    }

    /// FreeMilk's registry path is macOS-only, so the overlay declares a source
    /// in the FreeMilk format under a plain home path: the read, the row and its
    /// provenance are the same code on every platform.
    #[test]
    fn freemilk_integrations_are_read_from_the_declared_source() {
        let home = std::env::temp_dir().join(format!("atb-mcp-freemilk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let config = crate::paths::with_home(&home, crate::config::dir);
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("registry.toml"),
            "[[mcp]]\npath = \"~/.freemilk/integrations.json\"\nformat = \"freemilk_json\"\nkey = \"\"\nowners = [\"freemilk\"]\n",
        )
        .unwrap();
        let path = home.join(".freemilk/integrations.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            r#"[
  { "id": "1", "name": "Linear", "isOn": true,
    "kind": { "mcp": { "server": { "url": "https://mcp.linear.app/mcp",
      "auth": { "headers": { "_0": ["Authorization"] } } } } } },
  { "id": "2", "name": "Status API", "kind": { "http": { "baseURL": "https://api.example.invalid" } } }
]"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            assert!(tables.problems().is_empty(), "{:?}", tables.problems());
            let out = read_all(&tables);
            assert_eq!(out.own_count("freemilk"), Some(1));
            let row = out
                .servers
                .iter()
                .find(|server| server.agent == "freemilk")
                .expect("the FreeMilk server");
            assert_eq!(row.name, "Linear");
            assert_eq!(row.url.as_deref(), Some("https://mcp.linear.app/mcp"));
            assert_eq!(row.source.file, "~/.freemilk/integrations.json");
            assert!(row.source.line.is_some());
            assert!(!row.writable, "the integrations list is read-only");
            assert!(row.redacted.is_empty());
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A file that is not the list FreeMilk writes is unknown, not empty, and
    /// names the path the user can open.
    #[test]
    fn freemilk_wrong_shape_is_unrecognised_and_unknown() {
        let home =
            std::env::temp_dir().join(format!("atb-mcp-freemilk-shape-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let config = crate::paths::with_home(&home, crate::config::dir);
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("registry.toml"),
            "[[mcp]]\npath = \"~/.freemilk/integrations.json\"\nformat = \"freemilk_json\"\nkey = \"\"\nowners = [\"freemilk\"]\n",
        )
        .unwrap();
        let path = home.join(".freemilk/integrations.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{ "not": "a list" }"#).unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let finding = out
                .findings
                .iter()
                .find(|finding| finding.kind == FindingKind::ConfigUnrecognised)
                .unwrap_or_else(|| panic!("an unrecognised-shape finding: {:?}", out.findings));
            assert!(
                finding.detail.contains("integrations.json"),
                "{}",
                finding.detail
            );
            assert!(out.unknown.iter().any(|id| id == "freemilk"));
            assert_eq!(out.own_count("freemilk"), None);
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn vscode_settings_json_reads_only_codys_key() {
        let home = cody_home("cody-vscode-settings");
        let relative = match crate::platform::Os::current() {
            crate::platform::Os::Macos => "Library/Application Support/Code/User/settings.json",
            crate::platform::Os::Linux => ".config/Code/User/settings.json",
            crate::platform::Os::Windows => "AppData/Roaming/Code/User/settings.json",
        };
        let path = home.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            r#"{
  // VS Code's own server list
  "servers": { "vscode-own": { "command": "vs" } },
  "cody.mcpServers": { "demo": { "command": "run" } }
}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            assert_eq!(out.own_count("cody"), Some(1));
            assert_eq!(out.own_count("vscode"), Some(0));
            let row = out
                .servers
                .iter()
                .find(|server| server.agent == "cody")
                .expect("cody's server");
            assert_eq!(row.name, "demo");
            assert!(out.servers.iter().all(|server| server.name != "vscode-own"));
        });
        let _ = std::fs::remove_dir_all(&home);
    }

    fn read_one_json(raw: &str) -> McpReadout {
        let mut out = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
            unknown: Vec::new(),
        };
        publish(
            &mut out,
            read_json(raw, "mcpServers").unwrap().rows,
            &["x"],
            &[],
            "~/.x.json",
            raw,
            Origin::File {
                format: McpFormat::Json,
                key: "mcpServers",
            },
        );
        out
    }

    fn nod_source() -> crate::registry::McpDbSource {
        crate::registry::McpDbSource {
            path: crate::platform::macos(
                "~/Library/Application Support/nod/profiles/local/database/data",
            ),
            table: "discovered_connections",
            kind: McpDbKind::Postgres,
            owners: &["nod"],
            label: "Nod",
        }
    }

    fn empty_readout() -> McpReadout {
        McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
            unknown: Vec::new(),
        }
    }

    #[test]
    fn an_unknown_app_schema_is_unknown_without_a_finding() {
        assert!(schema_mismatch("no such table: discovered_connections"));
        assert!(schema_mismatch("no such column: display_name"));
        assert!(!schema_mismatch("unable to open database file"));

        let source = crate::registry::MCP_DB_SOURCES
            .iter()
            .find(|source| source.kind == McpDbKind::Sqlite)
            .expect("a SQLite source");
        let mut out = empty_readout();
        unreadable(
            &mut out,
            source,
            "~/cherry.db",
            "no such column: display_name".into(),
            !schema_mismatch("no such column: display_name"),
        );
        assert!(out.findings.is_empty(), "the vendor owns its schema");
        assert_eq!(out.own_count("cherry"), None);
        assert!(matches!(out.probes[0].result, ProbeResult::Unreadable));
    }

    #[test]
    fn a_nod_schema_failure_is_unknown_and_raises_no_finding() {
        let mut out = empty_readout();
        publish_nod(
            &mut out,
            &nod_source(),
            "~/nod/database/data",
            std::path::Path::new("/Users/me/nod/database/data"),
            NodRead::Unreadable("column \"display_name\" does not exist".into()),
        );

        assert!(out.findings.is_empty(), "Nod owns its schema: no finding");
        assert_eq!(out.own_count("nod"), None);
        assert!(matches!(out.probes[0].result, ProbeResult::Unreadable));
        assert_eq!(
            out.probes[0].detail.as_deref(),
            Some("column \"display_name\" does not exist")
        );
    }

    #[test]
    fn a_nod_answer_with_no_rows_is_a_known_zero() {
        let mut out = empty_readout();
        publish_nod(
            &mut out,
            &nod_source(),
            "~/nod/database/data",
            std::path::Path::new("/Users/me/nod/database/data"),
            NodRead::Servers(Vec::new()),
        );

        assert!(out.findings.is_empty());
        assert_eq!(out.own_count("nod"), Some(0));
        assert!(matches!(out.probes[0].result, ProbeResult::Found));
    }

    /// A Nod row must carry its absolute path like any other database row: the
    /// reveal button needs it, and `display` alone is the `~` form a shell
    /// refuses. This is the regression the desktop opener hit for Nod.
    #[test]
    fn a_nod_row_carries_an_absolute_path() {
        let entry = entry_from_db(
            Some("run".into()),
            Some("[\"mcp\"]".into()),
            None,
            None,
            None,
            Some("stdio".into()),
            Some(1),
        );
        let mut out = empty_readout();
        publish_nod(
            &mut out,
            &nod_source(),
            "~/nod/database/data",
            std::path::Path::new("/Users/me/nod/database/data"),
            NodRead::Servers(vec![("s".into(), entry)]),
        );
        assert_eq!(
            out.servers[0].source.path.as_deref(),
            Some("/Users/me/nod/database/data")
        );
        assert_eq!(out.servers[0].source.file, "~/nod/database/data");
    }

    #[test]
    fn an_unread_source_makes_the_agents_count_unknown() {
        let mut out = read_one_json(r#"{"mcpServers":{"s":{"command":"run"}}}"#);
        assert_eq!(out.own_count("x"), Some(1));
        assert_eq!(out.own_count("other"), Some(0));

        // One source could not be read, so this agent's own list is unknown,
        // even though other rows are present.
        note_unknown(&mut out, &["x"]);
        assert_eq!(out.own_count("x"), None);
        assert_eq!(out.own_count("other"), Some(0));
    }

    #[test]
    fn a_url_with_userinfo_is_redacted_in_the_row() {
        let raw = r#"{"mcpServers":{"db":{"url":"mongodb://user:s3cret-token@host/db"}}}"#;
        let out = read_one_json(raw);
        let url = out.servers[0].url.as_deref().unwrap();
        assert!(!url.contains("s3cret-token"), "{url}");
        assert!(!url.contains("user:"), "{url}");
        assert!(url.contains(secrets::REDACTED), "{url}");
        assert!(url.ends_with("@host/db"), "{url}");
    }

    #[test]
    fn a_credential_flag_argument_is_redacted_and_the_rest_is_kept() {
        let raw = r#"{"mcpServers":{"s":{"command":"run","args":["--token","abc123secret","--mode","fast"]}}}"#;
        let out = read_one_json(raw);
        assert_eq!(
            out.servers[0].args.join(" "),
            format!("--token {} --mode fast", secrets::REDACTED)
        );

        let inline = r#"{"mcpServers":{"s":{"command":"run","args":["--api-key=abc123secret"]}}}"#;
        let out = read_one_json(inline);
        assert_eq!(
            out.servers[0].args.join(" "),
            format!("--api-key={}", secrets::REDACTED)
        );
    }

    /// A header credential is a credential even though `-H` names no secret:
    /// the scheme wraps the value, the rest of the command line survives, and
    /// the row names the argument it hid.
    #[test]
    fn a_header_credential_argument_is_redacted_and_named() {
        let raw = r#"{"mcpServers":{"s":{"command":"run","args":["-H","Authorization: Bearer abc123DEF456","--mode","fast"]}}}"#;
        let out = read_one_json(raw);
        let joined = out.servers[0].args.join(" ");
        assert!(!joined.contains("abc123DEF456"), "{joined}");
        assert!(joined.contains(secrets::REDACTED), "{joined}");
        assert!(joined.contains("--mode fast"), "{joined}");
        assert_eq!(out.servers[0].redacted, vec!["args[1]".to_string()]);

        let inline = r#"{"mcpServers":{"s":{"command":"run","args":["--header=Authorization: Bearer abc123DEF456"]}}}"#;
        let out = read_one_json(inline);
        let joined = out.servers[0].args.join(" ");
        assert!(!joined.contains("abc123DEF456"), "{joined}");
        assert!(joined.contains(secrets::REDACTED), "{joined}");
        assert_eq!(out.servers[0].redacted, vec!["args[0]".to_string()]);
    }

    #[test]
    fn benign_urls_and_arguments_pass_through_unchanged() {
        let raw = r#"{"mcpServers":{"s":{"url":"https://example.com/mcp","command":"npx","args":["-y","@upstash/context7-mcp"]}}}"#;
        let out = read_one_json(raw);
        assert_eq!(
            out.servers[0].url.as_deref(),
            Some("https://example.com/mcp")
        );
        assert_eq!(out.servers[0].args.join(" "), "-y @upstash/context7-mcp");
    }

    #[test]
    fn a_divergent_finding_does_not_carry_a_credential() {
        let first = read_one_json(
            r#"{"mcpServers":{"s":{"command":"run","args":["--token","abc123secret","--mode","fast"]}}}"#,
        );
        let second = read_one_json(
            r#"{"mcpServers":{"s":{"command":"run","args":["--token","othersecret99","--mode","slow"]}}}"#,
        );
        let mut servers = first.servers.clone();
        let mut other = second.servers[0].clone();
        other.agent = "y".into();
        servers.push(other);

        let (findings, _) = divergence(&servers);
        assert_eq!(findings.len(), 1, "the rows still differ in --mode");
        let detail = &findings[0].detail;
        assert!(!detail.contains("abc123secret"), "{detail}");
        assert!(!detail.contains("othersecret99"), "{detail}");
        assert!(
            detail.contains("fast") && detail.contains("slow"),
            "{detail}"
        );
    }

    /// Agents commonly hold one server's key under different names, or send it
    /// in a header one of them does not have. That is auth, not configuration,
    /// so neither the row nor the finding may call it a divergence.
    #[test]
    fn auth_is_not_part_of_the_compared_config() {
        let first = read_one_json(
            r#"{"mcpServers":{
                "s":{"command":"run","env":{"GITHUB_TOKEN":"ghp_first-value-123"}},
                "h":{"url":"https://mcp.example.com/v1",
                     "headers":{"Authorization":"Bearer first-value"}}
            }}"#,
        );
        let second = read_one_json(
            r#"{"mcpServers":{
                "s":{"command":"run","env":{"GH_TOKEN":"github_pat_second-value"}},
                "h":{"url":"https://mcp.example.com/v1",
                     "headers":{"X-Api-Key":"sk-second-value"}}
            }}"#,
        );
        let mut servers = first.servers.clone();
        // The two rows of each name must come from different agents.
        servers[0].agent = "x".into();
        servers[1].agent = "x".into();
        for mut other in second.servers.clone() {
            other.agent = "y".into();
            servers.push(other);
        }

        let (findings, labels) = divergence(&servers);
        assert!(findings.is_empty(), "{findings:?}");
        assert!(labels.is_empty(), "{labels:?}");
    }

    #[test]
    fn a_plain_env_difference_is_still_a_divergence() {
        let first =
            read_one_json(r#"{"mcpServers":{"s":{"command":"run","env":{"MODE":"fast"}}}}"#);
        let second =
            read_one_json(r#"{"mcpServers":{"s":{"command":"run","env":{"MODE":"slow"}}}}"#);
        let mut servers = first.servers.clone();
        let mut other = second.servers[0].clone();
        other.agent = "y".into();
        servers.push(other);

        let id = servers[0].id.clone();
        let (findings, labels) = divergence(&servers);
        assert_eq!(findings.len(), 1);
        assert_eq!(labels[&id], vec!["env (MODE)".to_string()]);
    }

    /// A name mentioned earlier in the file must not move the reported line: the
    /// TOML reader hands over the entry's own span.
    #[test]
    fn a_servers_line_is_its_own_not_an_earlier_mention() {
        let raw = "[mcp_servers.other]\ndescription = \"context7\"\n\n[mcp_servers.context7]\nurl = \"https://mcp.context7.com/mcp\"\n";
        let mut out = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
            unknown: Vec::new(),
        };
        publish(
            &mut out,
            read_toml(raw, "mcp_servers").unwrap().rows,
            &["codex"],
            &[],
            "~/.codex/config.toml",
            raw,
            Origin::File {
                format: McpFormat::Toml,
                key: "mcp_servers",
            },
        );
        let row = out
            .servers
            .iter()
            .find(|server| server.name == "context7")
            .expect("the context7 row");
        assert_eq!(row.source.line, Some(4), "{:?}", row.source);
    }

    /// A YAML row is the entry in the server block, not an earlier mention of
    /// its name: Hermes sets `web.extract_backend: firecrawl` hundreds of lines
    /// above its `mcp_servers.firecrawl` declaration.
    #[test]
    fn a_yaml_servers_line_is_its_own_not_an_earlier_mention() {
        let raw = "web:\n  extract_backend: firecrawl\n\ntoolsets:\n  web: firecrawl\n\nmcp_servers:\n  firecrawl:\n    command: /bin/firecrawl-local\n    args:\n      - mcp\n    enabled: true\n";
        let mut out = empty_readout();
        publish(
            &mut out,
            read_yaml(raw, "mcp_servers").unwrap().rows,
            &["hermes"],
            &[],
            "~/.hermes/config.yaml",
            raw,
            Origin::File {
                format: McpFormat::Yaml,
                key: "mcp_servers",
            },
        );
        let row = out
            .servers
            .iter()
            .find(|server| server.name == "firecrawl")
            .expect("the firecrawl row");
        assert_eq!(row.source.line, Some(8), "{:?}", row.source);
        // The snippet is the entry's own block, not a window that reaches the
        // parent key above it.
        assert!(row.snippet.starts_with("firecrawl:"), "{}", row.snippet);
        assert!(
            row.snippet.contains("command: /bin/firecrawl-local"),
            "{}",
            row.snippet
        );
        assert!(!row.snippet.contains("mcp_servers:"), "{}", row.snippet);
    }

    /// Continue's sequence names each entry on its own `- name:` line.
    #[test]
    fn a_yaml_list_entry_reports_its_own_line() {
        let raw = "name: my-config\nversion: 0.0.1\nmcpServers:\n  - name: context7\n    command: npx\n  - name: fetch\n    command: uvx\n";
        let mut out = empty_readout();
        publish(
            &mut out,
            read_yaml_list(raw, "mcpServers").unwrap().rows,
            &["continue"],
            &[],
            "~/.continue/config.yaml",
            raw,
            Origin::File {
                format: McpFormat::YamlList,
                key: "mcpServers",
            },
        );
        let row = out
            .servers
            .iter()
            .find(|server| server.name == "fetch")
            .expect("the fetch row");
        assert_eq!(row.source.line, Some(6), "{:?}", row.source);
        // The entry's own block only: not the context7 item above it.
        assert!(
            row.snippet.trim_start().starts_with("- name: fetch"),
            "{}",
            row.snippet
        );
        assert!(row.snippet.contains("command: uvx"), "{}", row.snippet);
        assert!(!row.snippet.contains("context7"), "{}", row.snippet);
    }

    /// The panel quotes the one declaration, not a window around it: a token
    /// inside the entry is replaced, and a comment above it is not carried in.
    /// The file is written to a scratch folder so the read follows the same
    /// path as a scan.
    #[test]
    fn a_snippet_keeps_the_files_text_and_hides_a_token() {
        let raw = "{\n  // shared by both agents\n  \"mcpServers\": {\n    \"context7\": {\n      \"command\": \"npx\",\n      \"args\": [\"--token\", \"sk-live-abcdef123456\"]\n    }\n  }\n}\n";
        let dir = std::env::temp_dir().join(format!("atb-snippet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("scratch directory");
        let file = dir.join("mcp.jsonc");
        std::fs::write(&file, raw).expect("write the scratch file");
        let text = std::fs::read_to_string(&file).expect("read the scratch file");

        let mut out = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
            unknown: Vec::new(),
        };
        publish(
            &mut out,
            read_json(&text, "mcpServers").unwrap().rows,
            &["x"],
            &[],
            "~/.x.jsonc",
            &text,
            Origin::File {
                format: McpFormat::Jsonc,
                key: "mcpServers",
            },
        );
        let row = &out.servers[0];
        assert!(
            row.snippet.starts_with("\"context7\": {"),
            "{}",
            row.snippet
        );
        assert!(
            !row.snippet.contains("// shared by both agents"),
            "{}",
            row.snippet
        );
        assert!(!row.snippet.contains("\"mcpServers\""), "{}", row.snippet);
        assert!(
            !row.snippet.contains("sk-live-abcdef123456"),
            "{}",
            row.snippet
        );
        assert!(row.snippet.contains(secrets::REDACTED), "{}", row.snippet);
        assert_eq!(row.source.line, Some(4));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Everything a client receives — rows and findings — is clean, not only
    /// the typed fields.
    #[test]
    fn a_serialized_row_and_finding_hide_a_credential() {
        let raw = r#"{"mcpServers":{"s":{"command":"npx","env":{"API_TOKEN":"sk-live-marker93847"},"url":"https://host/mcp?api_key=opaque93847"}}}"#;
        let out = read_one_json(raw);
        let wire = serde_json::to_string(&(&out.servers, &out.findings)).expect("serializes");
        assert!(!wire.contains("marker93847"), "{wire}");
        assert!(!wire.contains("opaque93847"), "{wire}");
        assert!(wire.contains(secrets::REDACTED));
    }

    /// The desktop opener needs a path, not the `~` label the panel shows.
    #[test]
    fn a_row_carries_an_absolute_path() {
        let mut out = read_one_json(r#"{"mcpServers":{"s":{"command":"run"}}}"#);
        stamp_path(
            &mut out,
            "~/.x.json",
            std::path::Path::new("/Users/me/.x.json"),
        );
        assert_eq!(
            out.servers[0].source.path.as_deref(),
            Some("/Users/me/.x.json")
        );
        assert_eq!(out.servers[0].source.file, "~/.x.json");
    }

    /// A database row has no file text, so the core writes the normalised shape
    /// itself; the UI does not build a second serialiser.
    #[test]
    fn a_database_row_gets_a_normalised_form() {
        let entry = entry_from_db(
            Some("run".into()),
            Some("[\"mcp\"]".into()),
            None,
            None,
            None,
            Some("stdio".into()),
            Some(1),
        );
        let mut out = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
            unknown: Vec::new(),
        };
        publish(
            &mut out,
            vec![("db".into(), entry)],
            &["cherry"],
            &[],
            "~/.cherry/x.db",
            "",
            Origin::Database,
        );
        let row = &out.servers[0];
        assert!(row.snippet.contains("\"db\""), "{}", row.snippet);
        assert!(
            row.snippet.contains("\"command\": \"run\""),
            "{}",
            row.snippet
        );
        // One form only: the snippet already is the normalised shape, and two
        // identical blocks would say nothing more.
        assert!(row.normalised.is_none());
    }

    /// A file row keeps the file's own text and carries the normalised shape
    /// beside it, so the panel can show both.
    #[test]
    fn a_file_row_carries_the_native_and_the_normalised_form() {
        let out = read_one_json(r#"{"mcpServers":{"s":{"command":"npx","args":["-y","pkg"]}}}"#);
        let row = &out.servers[0];
        assert!(row.snippet.starts_with("\"s\":"), "{}", row.snippet);
        assert!(row.snippet.contains("npx"), "{}", row.snippet);
        let normalised = &row.normalised.as_ref().expect("the second form").json;
        let parsed: serde_json::Value = serde_json::from_str(normalised).expect("valid JSON");
        assert_eq!(parsed["s"]["command"], "npx");
        assert_eq!(parsed["s"]["args"][0], "-y");
    }

    /// One normalised value, four faithful spellings: the JSON default, TOML
    /// as a table and as an array of tables, and YAML, all saying the same
    /// thing about the server.
    #[test]
    fn every_normalised_family_holds_the_same_declaration() {
        let raw = "[mcp_servers.s]\ncommand = \"run\"\nargs = [\"-y\", \"pkg\"]\n\n[mcp_servers.s.env]\nDEBUG = \"1\"\n";
        let mut out = empty_readout();
        publish(
            &mut out,
            read_toml(raw, "mcp_servers").unwrap().rows,
            &["codex"],
            &[],
            "~/.codex/config.toml",
            raw,
            Origin::File {
                format: McpFormat::Toml,
                key: "mcp_servers",
            },
        );
        let forms = out.servers[0].normalised.as_ref().expect("the forms");

        let json: serde_json::Value = serde_json::from_str(&forms.json).expect("valid JSON");
        assert_eq!(json["s"]["command"], "run");
        assert_eq!(json["s"]["env"]["DEBUG"], "1");

        let yaml: serde_json::Value =
            serde_yaml_ng::from_str(forms.yaml.as_deref().expect("YAML")).expect("valid YAML");
        assert_eq!(yaml, json, "YAML says the same thing as JSON");

        let toml: toml_edit::DocumentMut = forms
            .toml
            .as_deref()
            .expect("TOML")
            .parse()
            .expect("valid TOML");
        assert_eq!(toml["s"]["command"].as_str(), Some("run"));
        assert_eq!(toml["s"]["env"]["DEBUG"].as_str(), Some("1"));

        let array: toml_edit::DocumentMut = forms
            .toml_array
            .as_deref()
            .expect("TOML array")
            .parse()
            .expect("valid TOML");
        let table = array["mcp_servers"]
            .as_array_of_tables()
            .expect("an array of tables")
            .get(0)
            .expect("one table");
        assert_eq!(table["name"].as_str(), Some("s"));
        assert_eq!(table["command"].as_str(), Some("run"));
        assert_eq!(table["env"]["DEBUG"].as_str(), Some("1"));
    }

    /// The normalised form marks the same fields the row redacted, and never
    /// carries the value.
    #[test]
    fn the_normalised_form_marks_the_same_redacted_fields() {
        let raw = r#"{"mcpServers":{"s":{"command":"run","env":{"GITHUB_TOKEN":"ghp_abcdefghijklmnop"}}}}"#;
        let out = read_one_json(raw);
        let row = &out.servers[0];
        let normalised = &row.normalised.as_ref().expect("the second form").json;
        assert!(!normalised.contains("ghp_abcdefghijklmnop"), "{normalised}");
        let parsed: serde_json::Value = serde_json::from_str(normalised).expect("valid JSON");
        assert_eq!(parsed["s"]["env"]["GITHUB_TOKEN"], secrets::REDACTED);
        assert_eq!(row.redacted, vec!["env.GITHUB_TOKEN (github_token)"]);
    }

    #[test]
    fn toml_servers_are_read() {
        let raw = "[mcp_servers.context7]\nurl = \"https://mcp.context7.com/mcp\"\n\n[mcp_servers.context7.http_headers]\nAuthorization = \"Bearer ctx7sk-secret-value-123\"\n";
        let servers = read_toml(raw, "mcp_servers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(
            servers[0].1.url.as_deref(),
            Some("https://mcp.context7.com/mcp")
        );
    }

    /// Mistral Vibe writes one `[[mcp_servers]]` table per server, names it
    /// with `name`, switches it with `disabled`, and nests static auth in an
    /// `[mcp_servers.auth]` table.
    #[test]
    fn vibe_array_of_tables_is_read() {
        let raw = r#"
[[mcp_servers]]
name = "fetch_server"
transport = "stdio"
command = "uvx"
args = ["mcp-server-fetch"]
env = { "DEBUG" = "1" }

[[mcp_servers]]
name = "my_http_server"
transport = "http"
url = "localhost:8000"

[mcp_servers.auth]
type = "static"
headers = { "Authorization" = "Bearer plain-secret-value" }
api_key_env = "MY_API_KEY_ENV_VAR"

[[mcp_servers]]
name = "off_server"
transport = "stdio"
command = ["docker", "mcp"]
args = ["gateway", "run"]
disabled = true
"#;
        let servers = read_toml(raw, "mcp_servers").unwrap().rows;
        assert_eq!(servers.len(), 3);

        assert_eq!(servers[0].0, "fetch_server");
        assert_eq!(servers[0].1.command.as_deref(), Some("uvx"));
        assert_eq!(servers[0].1.args, vec!["mcp-server-fetch"]);
        assert_eq!(servers[0].1.env.get("DEBUG").map(String::as_str), Some("1"));
        assert_eq!(servers[0].1.transport, Some(Transport::Stdio));

        assert_eq!(servers[1].0, "my_http_server");
        assert_eq!(servers[1].1.transport, Some(Transport::Http));
        assert_eq!(
            servers[1]
                .1
                .headers
                .get("Authorization")
                .map(String::as_str),
            Some("Bearer plain-secret-value")
        );

        assert_eq!(servers[2].0, "off_server");
        // A command array's tail is kept and `args` follows it: Vibe runs
        // `docker mcp gateway run`, so that is what the row must report.
        assert_eq!(servers[2].1.command.as_deref(), Some("docker"));
        assert_eq!(servers[2].1.args, vec!["mcp", "gateway", "run"]);
        assert!(!servers[2].1.enabled);
    }

    /// Grok Build keeps hooks and compatibility flags in the same TOML file as
    /// its `[mcp_servers.<name>]` tables; only the tables are servers, and its
    /// command and args are read like Codex's.
    #[test]
    fn grok_toml_servers_are_read_beside_its_other_settings() {
        let raw = "[compat.claude]\nhooks = false\n\n[mcp_servers.playwright]\ncommand = \"npx\"\nargs = [\"@playwright/mcp@latest\"]\n";
        let servers = read_toml(raw, "mcp_servers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "playwright");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
        assert_eq!(servers[0].1.args, vec!["@playwright/mcp@latest"]);
        assert!(servers[0].1.enabled);
    }

    /// A TOML snippet is the server's own declaration: its header, its keys and
    /// its child tables, without the lines above it or the next server below.
    #[test]
    fn a_toml_snippet_is_the_servers_own_tables() {
        let raw = "# my servers\n[mcp_servers.computer-use]\ncommand = \"npx\"\nargs = [\"@computer-use/mcp\"]\n\n[mcp_servers.computer-use.env]\nDISPLAY = \":0\"\n\n[mcp_servers.other]\ncommand = \"other\"\n";
        let mut out = empty_readout();
        publish(
            &mut out,
            read_toml(raw, "mcp_servers").unwrap().rows,
            &["codex"],
            &[],
            "~/.codex/config.toml",
            raw,
            Origin::File {
                format: McpFormat::Toml,
                key: "mcp_servers",
            },
        );
        let row = out
            .servers
            .iter()
            .find(|server| server.name == "computer-use")
            .expect("the computer-use row");
        assert_eq!(row.source.line, Some(2), "{:?}", row.source);
        assert!(
            row.snippet.starts_with("[mcp_servers.computer-use]"),
            "{}",
            row.snippet
        );
        assert!(
            row.snippet.contains("[mcp_servers.computer-use.env]"),
            "{}",
            row.snippet
        );
        assert!(row.snippet.contains("DISPLAY = \":0\""), "{}", row.snippet);
        assert!(!row.snippet.contains("my servers"), "{}", row.snippet);
        assert!(
            !row.snippet.contains("mcp_servers.other"),
            "{}",
            row.snippet
        );
    }

    /// AiderDesk writes the server map as the whole file, with no wrapper key.
    #[test]
    fn a_bare_server_map_is_read_from_the_root() {
        let raw = r#"{"context7":{"command":"npx","args":["-y","@upstash/context7-mcp"]}}"#;
        let servers = read_json(raw, "").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "context7");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
        assert_eq!(servers[0].1.args, vec!["-y", "@upstash/context7-mcp"]);
    }

    /// AiderDesk also accepts the wrapped form, which is what its docs show:
    /// a file declared with no key must unwrap `mcpServers` instead of reading
    /// it as one server named `mcpServers`.
    #[test]
    fn a_wrapped_server_map_is_unwrapped_at_the_root() {
        let raw = r#"{"mcpServers":{"context7":{"command":"npx","args":["-y","pkg"]}}}"#;
        let servers = read_json(raw, "").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "context7");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
    }

    /// OpenCode V2 nests servers under `mcp.servers`; V1 and Kilo/MiMoCode keep
    /// them directly under `mcp`. Both read the same.
    #[test]
    fn a_nested_v2_server_map_reads_like_the_flat_one() {
        let v2 = r#"{"mcp":{"servers":{"context7":{"type":"local","command":["npx","-y","pkg"]}},"timeout":5000}}"#;
        let read = read_json(v2, "mcp").unwrap();
        let names: Vec<&str> = read.rows.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["context7"], "the `servers` map is the server list");
        assert_eq!(read.rows[0].1.command.as_deref(), Some("npx"));

        let v1 = r#"{"mcp":{"context7":{"type":"local","command":["npx","-y","pkg"]}}}"#;
        let read = read_json(v1, "mcp").unwrap();
        assert_eq!(read.rows.len(), 1);
        assert_eq!(read.rows[0].0, "context7");

        // A mixed file keeps V1 entries beside an empty V2 `servers` map and
        // the V2 `timeout` setting. All V1 servers are read, and neither the
        // wrapper nor the setting becomes a server row.
        let mixed = r#"{"mcp":{"brave-search":{"type":"local","command":["npx","-y","brave"],"enabled":false},"servers":{},"timeout":{"catalog":30000}}}"#;
        let read = read_json(mixed, "mcp").unwrap();
        assert_eq!(
            read.rows
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["brave-search"]
        );
        assert!(!read.rows[0].1.enabled);
        assert!(read.unrecognised.is_empty(), "{:?}", read.unrecognised);

        // A malformed sibling beside the V2 `servers` map is an unrecognised
        // finding, not a missing server.
        let broken = r#"{"mcp":{"servers":{},"broken":"oops"}}"#;
        let read = read_json(broken, "mcp").unwrap();
        assert!(read.rows.is_empty(), "a malformed sibling is not a server");
        assert_eq!(read.unrecognised.len(), 1, "{:?}", read.unrecognised);
        assert!(
            read.unrecognised[0].contains("broken"),
            "{:?}",
            read.unrecognised
        );

        // Both spawns can have entries during a gradual migration.
        let both = r#"{"mcp":{"legacy":{"type":"local","command":["legacy"]},"servers":{"v2":{"type":"remote","url":"https://example.com/mcp"}}}}"#;
        let read = read_json(both, "mcp").unwrap();
        let mut names: Vec<&str> = read.rows.iter().map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["legacy", "v2"]);
    }

    /// A server legitimately named `servers` is not a wrapper: its own entry
    /// carries the transport fields.
    #[test]
    fn a_server_named_servers_is_not_unwrapped() {
        let raw = r#"{"mcp":{"servers":{"command":"run","args":["--mode","fast"]}}}"#;
        let read = read_json(raw, "mcp").unwrap();
        assert_eq!(read.rows.len(), 1);
        assert_eq!(read.rows[0].0, "servers");
        assert_eq!(read.rows[0].1.command.as_deref(), Some("run"));
    }

    /// Jcode names the map `mcpServers` canonically and `servers` historically.
    #[test]
    fn either_jcode_key_spelling_is_read() {
        for raw in [
            r#"{"mcpServers":{"computer-use":{"command":"run"}}}"#,
            r#"{"servers":{"computer-use":{"command":"run"}}}"#,
        ] {
            let read = read_json(raw, "mcpServers").unwrap();
            assert_eq!(read.rows.len(), 1, "{raw}");
            assert_eq!(read.rows[0].0, "computer-use");
        }
    }

    /// gptme nests its table array under `[mcp]`, so the declared key is a path.
    #[test]
    fn gptme_nested_toml_servers_are_read() {
        let raw = "[mcp]\nenabled = true\n\n[[mcp.servers]]\nname = \"time\"\ncommand = \"uvx\"\nargs = [\"mcp-server-time\"]\n";
        let servers = read_toml(raw, "mcp.servers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "time");
        assert_eq!(servers[0].1.command.as_deref(), Some("uvx"));
        assert_eq!(servers[0].1.args, vec!["mcp-server-time"]);
    }

    /// OpenClaw nests its servers one level down under `mcp`.
    #[test]
    fn openclaw_nested_key_is_read() {
        let raw = r#"{"mcp":{"servers":{"files":{"command":"npx","args":["server-files"]}}}}"#;
        let servers = read_json(raw, "mcp.servers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "files");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
    }

    /// MiniMax Code keeps a `mcpServers` map in its data directory.
    #[test]
    fn minimax_json_servers_are_read() {
        let raw = r#"{"mcpServers":{"agentmail":{"command":"npx","args":["-y","agentmail-mcp"],"env":{"API_KEY":"plain-secret-value"}}}}"#;
        let servers = read_json(raw, "mcpServers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].0, "agentmail");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
        assert_eq!(
            servers[0].1.env.get("API_KEY").map(String::as_str),
            Some("plain-secret-value")
        );
    }

    #[test]
    fn gemini_http_url_reads_as_http() {
        let raw = r#"{"mcpServers":{"context7":{"httpUrl":"https://mcp.context7.com/mcp"}}}"#;
        let servers = read_json(raw, "mcpServers").unwrap().rows;
        assert_eq!(
            servers[0].1.url.as_deref(),
            Some("https://mcp.context7.com/mcp")
        );
        assert_eq!(servers[0].1.transport, Some(Transport::Http));
    }

    #[test]
    fn database_rows_keep_their_shape() {
        let entry = entry_from_db(
            Some("uvx".into()),
            Some(r#"["mcp-server-time"]"#.into()),
            Some(r#"{"TZ":"UTC"}"#.into()),
            None,
            None,
            Some("stdio".into()),
            Some(0),
        );
        assert_eq!(entry.args, vec!["mcp-server-time"]);
        assert_eq!(entry.env.get("TZ").map(String::as_str), Some("UTC"));
        assert!(!entry.enabled);
        assert_eq!(entry.transport, Some(Transport::Stdio));

        let in_memory = entry_from_db(
            None,
            None,
            None,
            None,
            None,
            Some("inMemory".into()),
            Some(1),
        );
        assert!(in_memory.enabled);
        assert_eq!(in_memory.transport, Some(Transport::InProcess));
    }

    /// MiMoCode documents its local servers with `environment`, and OpenCode and
    /// Kilo — whose config it shares — spell it the same way.
    #[test]
    fn opencode_style_environment_is_read() {
        let raw = r#"{"mcp":{"demo":{"type":"local","command":["npx","-y","pkg"],"environment":{"API_KEY":"plain-secret-value"}}}}"#;
        let servers = read_json(raw, "mcp").unwrap().rows;
        let entry = &servers[0].1;
        assert_eq!(entry.command.as_deref(), Some("npx"));
        assert_eq!(entry.transport, Some(Transport::Stdio));
        assert_eq!(
            entry.env.get("API_KEY").map(String::as_str),
            Some("plain-secret-value")
        );
    }

    /// Goose's YAML keeps built-in and platform extensions beside MCP servers;
    /// only the MCP types are servers, and its fields are `cmd`/`envs`/`uri`.
    #[test]
    fn goose_yaml_servers_are_read_and_non_mcp_extensions_skipped() {
        let raw = "extensions:\n  developer:\n    type: builtin\n    name: developer\n    enabled: true\n  filesystem:\n    type: stdio\n    name: filesystem\n    enabled: false\n    cmd: npx\n    args: [\"-y\", \"@modelcontextprotocol/server-filesystem\", \"/tmp\"]\n    envs:\n      GITHUB_TOKEN: plain-secret-value\n  remote-tools:\n    type: streamable_http\n    name: remote-tools\n    uri: https://example.com/mcp\n    headers:\n      Authorization: Bearer abc\n";
        let servers = read_yaml(raw, "extensions").unwrap().rows;
        assert_eq!(servers.len(), 2, "built-in extensions are not MCP servers");

        let filesystem = &servers
            .iter()
            .find(|(name, _)| name == "filesystem")
            .expect("the stdio extension")
            .1;
        assert_eq!(filesystem.command.as_deref(), Some("npx"));
        assert_eq!(filesystem.args.len(), 3);
        assert_eq!(
            filesystem.env.get("GITHUB_TOKEN").map(String::as_str),
            Some("plain-secret-value")
        );
        assert!(!filesystem.enabled);

        let remote = &servers
            .iter()
            .find(|(name, _)| name == "remote-tools")
            .expect("the remote extension")
            .1;
        assert_eq!(remote.url.as_deref(), Some("https://example.com/mcp"));
        assert_eq!(remote.transport, Some(Transport::Http));
        assert_eq!(
            remote.headers.get("Authorization").map(String::as_str),
            Some("Bearer abc")
        );
    }

    /// Continue's `config.yaml` is a sequence, and each entry names itself.
    #[test]
    fn continue_yaml_sequence_is_read_by_name() {
        let raw = "name: my-config\nversion: 0.0.1\nmcpServers:\n  - name: context7\n    type: stdio\n    command: npx\n    args: [\"-y\", \"@upstash/context7-mcp\"]\n    env:\n      API_KEY: plain-secret-value\n  - name: remote\n    type: streamable-http\n    url: https://example.com/mcp\n";
        let servers = read_yaml_list(raw, "mcpServers").unwrap().rows;
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[0].0, "context7");
        assert_eq!(servers[0].1.command.as_deref(), Some("npx"));
        assert_eq!(
            servers[0].1.env.get("API_KEY").map(String::as_str),
            Some("plain-secret-value")
        );
        assert_eq!(servers[1].0, "remote");
        assert_eq!(servers[1].1.transport, Some(Transport::Http));
    }

    /// Hermes uses the common field names inside a YAML mapping.
    #[test]
    fn hermes_yaml_servers_are_read() {
        let raw = "mcp_servers:\n  time:\n    command: uvx\n    args: [mcp-server-time]\n    env:\n      TZ: UTC\n";
        let servers = read_yaml(raw, "mcp_servers").unwrap().rows;
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].1.command.as_deref(), Some("uvx"));
        assert_eq!(servers[0].1.env.get("TZ").map(String::as_str), Some("UTC"));
    }

    /// The row's writability is the declared format's, and a database row is
    /// never writable even if a future format is.
    #[test]
    fn publish_stamps_writability_from_the_source() {
        let parsed = read_yaml(
            "extensions:\n  fs:\n    type: stdio\n    cmd: npx\n",
            "extensions",
        )
        .expect("valid YAML")
        .rows;
        let mut out = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
            unknown: Vec::new(),
        };
        publish(
            &mut out,
            parsed,
            &["goose"],
            &[],
            "~/.config/goose/config.yaml",
            "",
            Origin::File {
                format: McpFormat::Yaml,
                key: "extensions",
            },
        );
        assert!(!out.servers[0].writable, "a YAML row is not editable here");

        // A JSON dotted key is followed by the writer.
        let mut nested = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
            unknown: Vec::new(),
        };
        publish(
            &mut nested,
            vec![("x".into(), Entry::new())],
            &["openclaw"],
            &[],
            "~/.openclaw/openclaw.json",
            "",
            Origin::File {
                format: McpFormat::Jsonc,
                key: "mcp.servers",
            },
        );
        assert!(nested.servers[0].writable, "a JSON dotted key is editable");

        let mut database = McpReadout {
            servers: Vec::new(),
            findings: Vec::new(),
            probes: Vec::new(),
            unknown: Vec::new(),
        };
        publish(
            &mut database,
            vec![("x".into(), Entry::new())],
            &["zed"],
            &[],
            "~/Zed/db",
            "",
            Origin::Database,
        );
        assert!(database.servers[0].read_only);
        assert!(!database.servers[0].writable);
        assert_eq!(database.servers[0].edit_state(), McpEditState::App);
    }

    /// The edit word is one answer from the row's flags, in the same order the
    /// editor refuses a toggle: shared before a plain read limit.
    #[test]
    fn edit_state_names_the_row_it_reads() {
        let mut row = read_one_json(r#"{"mcpServers":{"s":{"command":"run"}}}"#).servers[0].clone();
        assert_eq!(row.edit_state(), McpEditState::File);
        row.shared = true;
        row.writable = false;
        assert_eq!(row.edit_state(), McpEditState::Shared);
        row.shared = false;
        assert_eq!(row.edit_state(), McpEditState::Read);
    }

    /// A key that exists in a shape the reader does not accept is unknown, not
    /// empty: Continue's `mcpServers` written as a mapping instead of a list.
    #[test]
    fn continue_map_is_unknown_rather_than_empty() {
        let read =
            read_yaml_list("mcpServers:\n  fetch:\n    command: npx\n", "mcpServers").unwrap();
        assert!(read.rows.is_empty());
        assert_eq!(read.unrecognised.len(), 1);
        assert!(
            read.unrecognised[0].contains("`mcpServers`"),
            "{:?}",
            read.unrecognised
        );
    }

    /// Goose accepts `envs`; a file that writes it as a list has unknown
    /// variables, so the row stays and the silence does not.
    #[test]
    fn goose_env_list_is_reported_unknown() {
        let raw = "extensions:\n  fs:\n    type: stdio\n    cmd: npx\n    envs:\n      - A=1\n";
        let read = read_yaml(raw, "extensions").unwrap();
        assert_eq!(read.rows.len(), 1);
        assert_eq!(read.rows[0].1.command.as_deref(), Some("npx"));
        assert!(read.rows[0].1.env.is_empty());
        assert!(
            read.unrecognised[0].contains("`envs`"),
            "{:?}",
            read.unrecognised
        );
    }

    /// ZCode stores `mcp.servers`: a file that writes `mcp` as a scalar hides
    /// the servers behind a shape the reader cannot follow.
    #[test]
    fn nested_key_with_a_scalar_parent_is_unknown() {
        let read = read_json(r#"{"mcp": "on"}"#, "mcp.servers").unwrap();
        assert!(read.rows.is_empty());
        assert!(
            read.unrecognised[0].contains("`mcp.servers`"),
            "{:?}",
            read.unrecognised
        );
    }

    /// A key that is there but empty in the vendor's own way means no servers:
    /// Vibe writes `mcp_servers = []` when nothing is configured.
    #[test]
    fn an_empty_key_is_an_empty_file() {
        let toml = read_toml("mcp_servers = []\n", "mcp_servers").unwrap();
        assert!(toml.rows.is_empty() && toml.unrecognised.is_empty());

        let yaml = read_yaml("mcpServers:\n", "mcpServers").unwrap();
        assert!(yaml.rows.is_empty() && yaml.unrecognised.is_empty());

        let list = read_yaml_list("mcpServers:\n", "mcpServers").unwrap();
        assert!(list.rows.is_empty() && list.unrecognised.is_empty());

        let json = read_json(r#"{"mcpServers": null}"#, "mcpServers").unwrap();
        assert!(json.rows.is_empty() && json.unrecognised.is_empty());
    }

    /// `mcp_servers = "oops"` is a key of the wrong type, not an empty file.
    #[test]
    fn toml_key_of_wrong_shape_is_unknown() {
        let read = read_toml("mcp_servers = \"oops\"\n", "mcp_servers").unwrap();
        assert!(read.rows.is_empty());
        assert!(
            read.unrecognised[0].contains("not a table of servers"),
            "{:?}",
            read.unrecognised
        );
    }

    /// Nothing read means the source is unknown; some rows read means the probe
    /// stays `found` and names the part it could not read.
    #[test]
    fn an_unrecognised_shape_is_unknown_not_empty() {
        use crate::model::Severity;
        let notes = vec!["`mcpServers` is present but not a list of servers".to_string()];
        let (probe, detail, finding) =
            unrecognised_shape("~/.continue/config.yaml", "Continue", &notes, false);
        assert_eq!(probe, ProbeResult::Unreadable);
        assert_eq!(detail, notes[0]);
        assert_eq!(finding.kind, FindingKind::ConfigUnrecognised);
        assert_eq!(finding.severity, Severity::Blocker);
        assert!(finding.detail.contains("unknown, not zero"));

        let (probe, _, finding) =
            unrecognised_shape("~/.config/goose/config.yaml", "Goose", &notes, true);
        assert_eq!(probe, ProbeResult::Found);
        assert!(finding.detail.contains("rest were read"));
    }

    #[test]
    fn yaml_that_does_not_parse_is_an_error() {
        assert!(read_yaml("extensions: [", "extensions").is_err());
    }

    /// A command array is not always one element: providers accept a command
    /// with leading arguments, and `args` follows them. Replacing the tail
    /// reported a launch command the vendor never runs.
    #[test]
    fn command_array_tail_is_kept_when_args_are_present() {
        let raw =
            r#"{"mcpServers":{"demo":{"command":["docker","mcp"],"args":["gateway","run"]}}}"#;
        let servers = read_json(raw, "mcpServers").unwrap().rows;
        let entry = &servers[0].1;
        assert_eq!(entry.command.as_deref(), Some("docker"));
        assert_eq!(entry.args, vec!["mcp", "gateway", "run"]);
    }

    #[test]
    fn json_array_command_is_split() {
        let raw = r#"{"mcp":{"demo":{"command":["npx","-y","pkg"],"enabled":false}}}"#;
        let servers = read_json(raw, "mcp").unwrap().rows;
        let entry = &servers[0].1;
        assert_eq!(entry.command.as_deref(), Some("npx"));
        assert_eq!(entry.args, vec!["-y", "pkg"]);
        assert!(!entry.enabled);
    }

    fn test_row(id: &str, name: &str, agent: &str, file: &str) -> McpServer {
        let mut row = read_one_json(&format!(
            r#"{{"mcpServers":{{"{name}":{{"command":"run"}}}}}}"#
        ))
        .servers
        .remove(0);
        row.id = id.to_string();
        row.name = name.to_string();
        row.display_name = name.to_string();
        row.agent = agent.to_string();
        row.source = Provenance::new(file, Some(1));
        row
    }

    /// The display name is the most frequent declared spelling after case
    /// folding, ties break lexically, and every row of the group gets it.
    #[test]
    fn assign_display_names_votes_by_declaration_and_folds_case() {
        let mut rows = vec![
            test_row("remote:a", "Zeta", "claude", "~/.a"),
            test_row("remote:a", "Alpha", "codex", "~/.b"),
            test_row("remote:a", "alpha", "cursor", "~/.c"),
        ];
        assign_display_names(&mut rows);
        assert!(rows.iter().all(|row| row.display_name == "alpha"));

        let mut tie = vec![
            test_row("remote:b", "Beta", "claude", "~/.a"),
            test_row("remote:b", "alpha", "codex", "~/.b"),
        ];
        assign_display_names(&mut tie);
        assert!(tie.iter().all(|row| row.display_name == "alpha"));

        let mut mixed = vec![test_row("remote:c", "Context7", "freemilk", "~/.a")];
        assign_display_names(&mut mixed);
        assert_eq!(mixed[0].display_name, "context7", "always lowercase");
    }

    /// Shared-reader clones of one declaration count once, so a file read by
    /// four agents cannot outvote another agent's spelling.
    #[test]
    fn shared_reader_clones_count_once_in_the_vote() {
        let mut rows = vec![
            test_row("remote:a", "zeta", "claude", "~/.claude.json"),
            test_row("remote:a", "zeta", "mimocode", "~/.claude.json"),
            test_row("remote:a", "zeta", "warp", "~/.claude.json"),
            test_row("remote:a", "zeta", "gptme", "~/.claude.json"),
            test_row("remote:a", "alpha", "codex", "~/.codex/config.toml"),
        ];
        assign_display_names(&mut rows);
        assert!(rows.iter().all(|row| row.display_name == "alpha"));
    }

    #[test]
    fn different_identities_keep_independent_display_names() {
        let mut rows = vec![
            test_row("remote:a", "Context7", "freemilk", "~/.a"),
            test_row("remote:b", "Context7", "codex", "~/.b"),
        ];
        assign_display_names(&mut rows);
        assert!(rows.iter().all(|row| row.display_name == "context7"));
        rows[0].display_name.clear();
        assign_display_names(&mut rows);
        assert_eq!(rows[0].display_name, "context7");
        assert_eq!(rows[1].display_name, "context7");
    }

    /// Assign display names, compare, and stamp the rows as `read_with` does.
    fn compare(mut rows: Vec<McpServer>) -> (Vec<Finding>, Vec<McpServer>) {
        assign_display_names(&mut rows);
        let (findings, labels) = divergence(&rows);
        for row in &mut rows {
            if let Some(fields) = labels.get(&row.id) {
                row.divergent = fields.clone();
            }
        }
        (findings, rows)
    }

    #[test]
    fn aliases_with_the_same_endpoint_are_one_group_with_no_finding() {
        let json = |name: &str| {
            read_one_json(&format!(
                r#"{{"mcpServers":{{"{name}":{{"url":"https://mcp.context7.com/mcp"}}}}}}"#
            ))
            .servers
            .remove(0)
        };
        let mut free = json("Context7");
        free.agent = "freemilk".into();
        free.source = Provenance::new("~/.freemilk/integrations.json", Some(1));
        let mut claude = json("context7");
        claude.agent = "claude".into();
        claude.source = Provenance::new("~/.claude.json", Some(1));

        let (findings, rows) = compare(vec![free, claude]);
        assert!(findings.is_empty(), "{findings:?}");
        assert!(rows.iter().all(|row| row.display_name == "context7"));
        assert!(rows.iter().all(|row| row.divergent.is_empty()));
        assert_eq!(rows[0].id, rows[1].id);
    }

    #[test]
    fn same_name_with_a_remote_and_a_launcher_identity_stays_two_groups() {
        let remote =
            read_one_json(r#"{"mcpServers":{"context7":{"url":"https://mcp.context7.com/mcp"}}}"#)
                .servers
                .remove(0);
        let stdio = read_one_json(
            r#"{"mcpServers":{"context7":{"command":"npx","args":["-y","@upstash/context7-mcp"]}}}"#,
        )
        .servers
        .remove(0);
        let mut stdio = stdio;
        stdio.agent = "mimocode".into();
        let mut remote_row = remote;
        remote_row.agent = "claude".into();

        let (findings, rows) = compare(vec![remote_row, stdio]);
        assert_ne!(rows[0].id, rows[1].id);
        assert!(rows.iter().all(|row| row.display_name == "context7"));
        assert!(findings.is_empty(), "{findings:?}");
        assert!(rows.iter().all(|row| row.divergent.is_empty()));
    }

    #[test]
    fn one_identity_with_different_launcher_args_is_a_divergent_group() {
        let first =
            read_one_json(r#"{"mcpServers":{"s":{"command":"npx","args":["-y","pkg","--a"]}}}"#)
                .servers
                .remove(0);
        let second =
            read_one_json(r#"{"mcpServers":{"s":{"command":"npx","args":["-y","pkg","--b"]}}}"#)
                .servers
                .remove(0);
        let mut second = second;
        second.agent = "y".into();

        let (findings, rows) = compare(vec![first, second]);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].title, "s is defined differently across agents");
        assert_eq!(
            findings[0].target,
            Some(FindingTarget::McpServerOverview {
                id: rows[0].id.clone(),
                name: "s".into(),
            })
        );
        assert!(
            rows.iter()
                .all(|row| row.divergent == vec!["args".to_string()])
        );
    }

    #[test]
    fn sse_and_http_on_one_url_are_one_group_that_diverges_on_transport() {
        let http = read_one_json(
            r#"{"mcpServers":{"s":{"type":"http","url":"https://mcp.example.com/mcp"}}}"#,
        )
        .servers
        .remove(0);
        let sse = read_one_json(
            r#"{"mcpServers":{"s":{"type":"sse","url":"https://mcp.example.com/mcp"}}}"#,
        )
        .servers
        .remove(0);
        let mut sse = sse;
        sse.agent = "y".into();

        let (findings, rows) = compare(vec![http, sse]);
        assert_eq!(rows[0].id, rows[1].id);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(
            findings[0].detail.contains("transport"),
            "{}",
            findings[0].detail
        );
        assert!(
            rows.iter()
                .all(|row| row.divergent == vec!["transport".to_string()])
        );
    }

    #[test]
    fn one_agent_with_two_aliases_diverges_only_on_a_compared_field() {
        let personal = read_one_json(
            r#"{"mcpServers":{"Notion Personal":{"url":"https://mcp.notion.com/mcp"}}}"#,
        )
        .servers
        .remove(0);
        let work =
            read_one_json(r#"{"mcpServers":{"Notion Work":{"url":"https://mcp.notion.com/mcp"}}}"#)
                .servers
                .remove(0);
        let mut personal = personal;
        personal.source = Provenance::new("~/.a.json", Some(1));
        let mut work = work;
        work.source = Provenance::new("~/.b.json", Some(1));
        personal.agent = "claude".into();
        work.agent = "claude".into();

        // Differing names alone are aliases, not a divergence.
        let (findings, _) = compare(vec![personal.clone(), work.clone()]);
        assert!(findings.is_empty(), "{findings:?}");

        // A compared field makes the group divergent and raises one finding.
        work.args = vec!["--tenant".into()];
        let (findings, rows) = compare(vec![personal.clone(), work]);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(
            rows.iter()
                .all(|row| row.divergent == vec!["args".to_string()])
        );
        assert!(rows.iter().all(|row| row.display_name == "notion personal"));
    }

    /// The Freemilk alias, a Claude declaration and a same-named local stdio
    /// server in one scratch home: aliases merge by endpoint, while the stdio
    /// server with its own launch identity stays a separate row.
    #[test]
    fn a_whole_read_groups_aliases_by_identity_and_keeps_same_named_stdio_apart() {
        let home = std::env::temp_dir().join(format!(
            "atb-mcp-identity-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        let config = crate::paths::with_home(&home, crate::config::dir);
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("registry.toml"),
            "[[mcp]]\npath = \"~/.freemilk/integrations.json\"\nformat = \"freemilk_json\"\nkey = \"\"\nowners = [\"freemilk\"]\n",
        )
        .unwrap();
        let integrations = home.join(".freemilk/integrations.json");
        std::fs::create_dir_all(integrations.parent().unwrap()).unwrap();
        std::fs::write(
            &integrations,
            r#"[
  { "id": "1", "name": "Context7", "isOn": true,
    "kind": { "mcp": { "server": { "url": "https://mcp.context7.com/mcp" } } } }
]"#,
        )
        .unwrap();
        std::fs::write(
            home.join(".claude.json"),
            r#"{"mcpServers":{"context7":{"url":"https://mcp.context7.com/mcp"}}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.join(".config/mimocode")).unwrap();
        std::fs::write(
            home.join(".config/mimocode/config.json"),
            r#"{"mcp":{"context7":{"type":"local","command":["npx","-y","@upstash/context7-mcp"]}}}"#,
        )
        .unwrap();
        crate::paths::with_home(&home, || {
            let tables = registry::tables_in(&crate::config::dir());
            let out = read_all(&tables);
            let claude = out
                .servers
                .iter()
                .find(|row| row.agent == "claude" && row.source.file == "~/.claude.json")
                .expect("the Claude declaration");
            let freemilk = out
                .servers
                .iter()
                .find(|row| row.agent == "freemilk")
                .expect("the FreeMilk declaration");
            assert_eq!(claude.name, "context7");
            assert_eq!(freemilk.name, "Context7");
            assert_eq!(claude.id, freemilk.id);
            assert_eq!(claude.display_name, "context7");
            assert_eq!(freemilk.display_name, "context7");
            assert!(
                !out.findings.iter().any(|finding| {
                    finding.kind == FindingKind::McpDivergent
                        && finding.target
                            == Some(FindingTarget::McpServerOverview {
                                id: claude.id.clone(),
                                name: "context7".into(),
                            })
                }),
                "{:?}",
                out.findings
            );

            let mimo = out
                .servers
                .iter()
                .find(|row| row.agent == "mimocode" && row.source.file.ends_with("config.json"))
                .expect("the MiMoCode stdio declaration");
            assert_eq!(mimo.display_name, "context7");
            assert_ne!(mimo.id, claude.id);
            assert_ne!(mimo.subtitle, claude.subtitle);
            assert!(
                !out.findings.iter().any(|finding| {
                    finding.kind == FindingKind::McpDivergent
                        && finding.target
                            == Some(FindingTarget::McpServerOverview {
                                id: mimo.id.clone(),
                                name: "context7".into(),
                            })
                }),
                "{:?}",
                out.findings
            );
        });
        let _ = std::fs::remove_dir_all(&home);
    }
}
