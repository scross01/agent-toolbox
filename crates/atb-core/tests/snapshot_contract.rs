//! The wire contract between the core and the interface: one snapshot's JSON.
//!
//! `ui/src/snapshot.fixture.json` is the same document, and `ui/src/contract.test.ts`
//! holds it to `ui/src/types.ts` by field name. A field renamed on either side
//! fails one of the two checks, so the hand-written TypeScript types cannot
//! drift from the Rust model without a test going red.
//!
//! The fixture is a shape, not a real machine: every optional field is set, so
//! its key appears and a rename is visible. Regenerate it with:
//!
//! `UPDATE_FIXTURE=1 cargo test -p atb-core --test snapshot_contract`

use atb_core::model::*;
use std::collections::BTreeMap;

fn fixture_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/snapshot.fixture.json")
}

fn shape() -> Snapshot {
    let roots = vec![RootInfo {
        path: "~/.contract".into(),
        exists: true,
        label: "contract config".into(),
    }];
    Snapshot {
        schema: 1,
        generated_at: "2026-12-10T00:00:00Z".into(),
        host: "contract-host".into(),
        duration_ms: 12,
        counters: Counters {
            agents: 1,
            agents_installed: 1,
            agents_cli: 1,
            agents_desktop: 0,
            agents_orchestrators: 0,
            mcp_servers: 1,
            mcp_declarations: 1,
            model_providers: 1,
            provider_declarations: 1,
            skills: 1,
            findings: 1,
            ignored: 1,
            broken: 1,
            credentials: 0,
            attention: 0,
            notes: 0,
        },
        agents: vec![Agent {
            id: "contract-agent".into(),
            name: "Contract Agent".into(),
            kind: AgentKind::Cli,
            discontinued: false,
            roles: vec![AgentRole::Harness, AgentRole::Orchestrator],
            hosts: Some(vec![HostedAgent {
                agent: "contract-harness".into(),
                state: HostState::Configured,
                source: Some(
                    Provenance::new("~/.contract/settings.json", Some(4))
                        .with_path("/Users/contract/.contract/settings.json"),
                ),
            }]),
            no_own_counts: vec![CountColumn::Mcp, CountColumn::Skills],
            state: InstallState::Installed,
            binary: Some("~/.local/bin/contract".into()),
            roots: roots.clone(),
            surfaces: vec![SurfaceState {
                surface: Surface::Cli,
                state: InstallState::Installed,
                binary: Some("~/.local/bin/contract".into()),
                app: Some("/Applications/Contract.app".into()),
                roots,
            }],
            mcp_servers: Some(1),
            model_providers: Some(1),
            skills: 1,
            plugins: Some(1),
            hooks: Some(1),
            mcp_shared: 0,
            skills_shared: 0,
            last_used: Some("2026-12-09T10:00:00Z".into()),
            sessions: Some(4),
            tokens: Some(1200),
            cost_usd: Some(0.25),
        }],
        mcp: vec![McpServer {
            name: "contract-server".into(),
            id: "remote:contract".into(),
            display_name: "contract-server".into(),
            subtitle: "example.invalid/mcp".into(),
            agent: "contract-agent".into(),
            shared: false,
            transport: Transport::Http,
            command: Some("contract-runner".into()),
            args: vec!["--flag".into()],
            env: BTreeMap::from([("CONTRACT_KEY".into(), "not-a-secret".into())]),
            url: Some("https://example.invalid/mcp".into()),
            headers: BTreeMap::from([("X-Contract".into(), "yes".into())]),
            enabled: true,
            source: Provenance::new("~/.contract/mcp.json", Some(3))
                .with_path("/Users/contract/.contract/mcp.json"),
            redacted: vec!["CONTRACT_KEY".into()],
            read_only: true,
            writable: false,
            divergent: vec!["command".into(), "env (CONTRACT_KEY)".into()],
            app: Some("Contract App".into()),
            snippet: "{\n  \"contract-server\": {}\n}".into(),
            normalised: Some(atb_core::model::NormalisedForms {
                json: "{\n  \"contract-server\": {\n    \"command\": \"contract-runner\"\n  }\n}"
                    .into(),
                toml: Some("[contract-server]\ncommand = \"contract-runner\"\n".into()),
                toml_array: Some(
                    "[[mcp_servers]]\nname = \"contract-server\"\ncommand = \"contract-runner\"\n"
                        .into(),
                ),
                yaml: Some("contract-server:\n  command: contract-runner\n".into()),
            }),
        }],
        providers: vec![ModelProvider {
            key: "https://api.example.invalid".into(),
            endpoint: Some("https://api.example.invalid".into()),
            name: "Contract Gateway".into(),
            agents: vec!["contract-agent".into()],
            declarations: vec![ProviderDeclaration {
                agent: "contract-agent".into(),
                name: "Contract Gateway".into(),
                endpoint: Some("https://api.example.invalid".into()),
                auth: ProviderAuth::EnvKey,
                auth_ref: Some("CONTRACT_API_KEY".into()),
                active: true,
                configured: true,
                enabled: None,
                from_database: false,
                source: Provenance::new("~/.contract/config.toml", Some(2))
                    .with_path("/Users/contract/.contract/config.toml"),
                redacted: vec!["apiKey".into()],
                snippet:
                    "[model_providers.contract]\nbase_url = \"https://api.example.invalid/v1\""
                        .into(),
                normalised: Some(
                    "{\n  \"Contract Gateway\": {\n    \"endpoint\": \"https://api.example.invalid\",\n    \"auth\": \"env_key\",\n    \"redacted\": [\n      \"apiKey\"\n    ]\n  }\n}"
                        .into(),
                ),
            }],
        }],
        built_in_skills: vec![BuiltInSkill {
            name: "contract-built-in".into(),
            description: Some("A skill the vendor ships.".into()),
            agent: "contract-agent".into(),
            dir: "~/.contract/builtin/skills/contract-built-in".into(),
            disabled: true,
            bytes: 512,
            lines: 12,
        }],
        plugins: vec![Plugin {
            name: "contract-plugin".into(),
            agent: "contract-agent".into(),
            marketplace: Some("contract-marketplace".into()),
            enabled: Some(true),
            source: Provenance::new("~/.contract/settings.json", Some(3))
                .with_path("/Users/contract/.contract/settings.json"),
            redacted: vec!["name".into()],
        }],
        hooks: vec![Hook {
            agent: "contract-agent".into(),
            event: "SessionStart".into(),
            enabled: Some(false),
            source: Provenance::new("~/.contract/settings.json", Some(3))
                .with_path("/Users/contract/.contract/settings.json"),
        }],
        skills: vec![Skill {
            name: "contract-skill".into(),
            description: Some("A skill that pins the shape.".into()),
            state: SkillState::Shared,
            copies: vec![SkillCopy {
                dir: "~/.agents/skills/contract-skill".into(),
                real_path: "~/.agents/skills/contract-skill".into(),
                hash: "0000".into(),
                bytes: Some(12),
                agents: vec!["contract-agent".into()],
                owners: vec!["contract-agent".into()],
                is_symlink: true,
                place: Some(CopyPlace::Hub),
                valid: true,
                problem: Some("A problem line.".into()),
                mismatch: false,
                disabled: true,
                broken: false,
                removable: true,
            }],
            agents: vec!["contract-agent".into()],
            owners: vec!["contract-agent".into()],
            disabled_in: vec!["other-agent".into()],
            installed_from: Some(InstallSource {
                source: "contract/example".into(),
                commit: Some("0123456789abcdef".into()),
                skill_path: Some("skills/contract-skill".into()),
                computed_hash: Some("not-serialised".into()),
                skill_folder_hash: Some("not-serialised".into()),
            }),
            install_check: Some(InstallCheck::Match),
            bytes: 2048,
            lines: 40,
        }],
        findings: vec![Finding {
            id: "F-0123abc4".into(),
            ignored: true,
            severity: Severity::Blocker,
            concern: Concern::Broken,
            kind: FindingKind::ConfigUnreadable,
            category: FindingCategory::Mcp,
            also_in: vec![FindingCategory::Provider],
            agents: vec!["contract-agent".into()],
            title: "Contract finding".into(),
            detail: "A detail line.".into(),
            evidence: Provenance::new("~/.contract/mcp.json", Some(1)),
            target: Some(FindingTarget::AppDatabase {
                app: "Contract".into(),
                path: "~/.contract/data.db".into(),
            }),
            remediation: Some("Rewrite the file.".into()),
        }],
        ignored_findings: vec![IgnoredFinding {
            id: "F-0123abc4".into(),
            title: "Contract finding".into(),
            file: "~/.contract/mcp.json".into(),
        }],
        probes: vec![Probe {
            path: "~/.contract/mcp.json".into(),
            label: "Contract".into(),
            result: ProbeResult::Found,
            detail: Some("`servers` map".into()),
        }],
        usage: Some(UsageState {
            available: true,
            // A shape fixture, not a coherent answer: every optional key is set
            // so a rename of any of them shows up in the JSON.
            cause: Some(UsageCause::Timeout),
            total_tokens: Some(1200),
            total_sessions: Some(4),
            endpoint: Some("http://127.0.0.1:8080".into()),
            path: Some("~/.agentsview".into()),
            detail: Some("A detail line.".into()),
            sessions_detail: Some("A sessions detail.".into()),
            by_agent: BTreeMap::from([(
                "contract-agent".into(),
                AgentUsage {
                    sessions: Some(4),
                    tokens: Some(1200),
                    cost_usd: Some(0.25),
                    last_used: Some("2026-12-09T10:00:00Z".into()),
                    windows: Some(UsageWindows {
                        d7: Some(UsageWindow {
                            tokens: Some(40),
                            cost_usd: Some(0.02),
                        }),
                        d30: Some(UsageWindow {
                            tokens: Some(400),
                            cost_usd: Some(0.08),
                        }),
                        d365: Some(UsageWindow {
                            tokens: Some(1100),
                            cost_usd: Some(0.22),
                        }),
                    }),
                },
            )]),
            unmapped: vec![UnmappedHarness {
                name: "contract-harness".into(),
                sessions: 2,
                tokens: Some(300),
            }],
            monitored: Some(vec!["contract-agent".into()]),
        }),
    }
}

#[test]
fn the_snapshot_shape_matches_the_interface_fixture() {
    let json = serde_json::to_string_pretty(&shape()).expect("the model serialises");
    let path = fixture_path();

    if std::env::var("UPDATE_FIXTURE").is_ok() {
        std::fs::write(&path, format!("{json}\n")).expect("write the fixture");
        let reparsed: serde_json::Value = serde_json::from_str(&json).expect("the fixture is JSON");
        assert_eq!(reparsed["schema"], 1);
        return;
    }

    let fixture = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    assert_eq!(
        json.trim(),
        fixture.trim(),
        "the snapshot shape changed. If the change is intended, regenerate with \
         `UPDATE_FIXTURE=1 cargo test -p atb-core --test snapshot_contract`"
    );
}

/// The enum values are part of the contract too: the interface writes them as
/// string unions, so a renamed variant is a breaking change even when no field
/// moved.
#[test]
fn every_enum_value_keeps_its_wire_name() {
    // Each helper's match is exhaustive with no wildcard, so a new variant
    // fails to compile until it is named in the helper. The arrays below are
    // the one manual step left: the compiler cannot see a missing element, so
    // a new variant also has to be added here and to the TS union by hand.
    let finding_kinds = [
        FindingKind::SecretInPlaintext,
        FindingKind::BrokenSymlink,
        FindingKind::SkillDrift,
        FindingKind::SkillDuplicate,
        FindingKind::SkillChanged,
        FindingKind::InvalidFrontmatter,
        FindingKind::McpDivergent,
        FindingKind::ConfigUnparseable,
        FindingKind::ConfigUnreadable,
        FindingKind::ConfigUnrecognised,
        FindingKind::UnusedAgent,
        FindingKind::PathAbsent,
        FindingKind::RegistryUnparseable,
        FindingKind::RegistryEntryRefused,
    ];
    for kind in finding_kinds {
        assert_eq!(wire(&kind), format!("\"{}\"", finding_kind_name(kind)));
    }
    let provider_auths = [
        ProviderAuth::Oauth,
        ProviderAuth::ApiKey,
        ProviderAuth::EnvKey,
        ProviderAuth::Command,
        ProviderAuth::None,
        ProviderAuth::Unknown,
    ];
    for auth in provider_auths {
        assert_eq!(wire(&auth), format!("\"{}\"", provider_auth_name(auth)));
    }

    let cases: Vec<(String, &str)> = vec![
        (wire(&AgentKind::Cli), "\"cli\""),
        (wire(&AgentKind::Desktop), "\"desktop\""),
        (wire(&AgentKind::IdeExtension), "\"ide_extension\""),
        (wire(&AgentRole::Harness), "\"harness\""),
        (wire(&AgentRole::Orchestrator), "\"orchestrator\""),
        (wire(&HostState::Configured), "\"configured\""),
        (wire(&HostState::Capable), "\"capable\""),
        (wire(&CountColumn::Mcp), "\"mcp\""),
        (wire(&CountColumn::Skills), "\"skills\""),
        (wire(&CountColumn::Providers), "\"providers\""),
        (wire(&CountColumn::Plugins), "\"plugins\""),
        (wire(&CountColumn::Hooks), "\"hooks\""),
        (wire(&InstallState::Installed), "\"installed\""),
        (wire(&InstallState::ConfigOnly), "\"config_only\""),
        (wire(&InstallState::NotFound), "\"not_found\""),
        (wire(&Surface::Cli), "\"cli\""),
        (wire(&Surface::Desktop), "\"desktop\""),
        (wire(&Surface::Ide), "\"ide\""),
        (wire(&Transport::Stdio), "\"stdio\""),
        (wire(&Transport::Http), "\"http\""),
        (wire(&Transport::Sse), "\"sse\""),
        (wire(&Transport::InProcess), "\"in_process\""),
        (wire(&Severity::Blocker), "\"blocker\""),
        (wire(&Severity::Attention), "\"attention\""),
        (wire(&Severity::Note), "\"note\""),
        (wire(&Concern::Broken), "\"broken\""),
        (wire(&Concern::Credentials), "\"credentials\""),
        (wire(&Concern::Attention), "\"attention\""),
        (wire(&Concern::Note), "\"note\""),
        (wire(&FindingCategory::Agent), "\"agent\""),
        (wire(&FindingCategory::Skill), "\"skill\""),
        (wire(&FindingCategory::Mcp), "\"mcp\""),
        (wire(&FindingCategory::Provider), "\"provider\""),
        (wire(&FindingCategory::Plugin), "\"plugin\""),
        (wire(&FindingCategory::Hook), "\"hook\""),
        (wire(&SkillState::Shared), "\"shared\""),
        (wire(&SkillState::Duplicate), "\"duplicate\""),
        (wire(&SkillState::Drift), "\"drift\""),
        (wire(&SkillState::Single), "\"single\""),
        (wire(&CopyPlace::Hub), "\"hub\""),
        (wire(&CopyPlace::Config), "\"config\""),
        (wire(&CopyPlace::Outside), "\"outside\""),
        (wire(&InstallCheck::Match), "\"match\""),
        (wire(&InstallCheck::Changed), "\"changed\""),
        (wire(&InstallCheck::Unverified), "\"unverified\""),
        (wire(&ProbeResult::Found), "\"found\""),
        (wire(&ProbeResult::Absent), "\"absent\""),
        (wire(&ProbeResult::Unreadable), "\"unreadable\""),
        (wire(&UsageCause::NotInstalled), "\"not_installed\""),
        (
            wire(&UsageCause::DaemonNotRunning),
            "\"daemon_not_running\"",
        ),
        (wire(&UsageCause::TokenRejected), "\"token_rejected\""),
        (
            wire(&UsageCause::ApiVersionNotUnderstood),
            "\"api_version_not_understood\"",
        ),
        (wire(&UsageCause::Timeout), "\"timeout\""),
    ];
    for (value, expected) in cases {
        assert_eq!(value, expected);
    }
}

/// Every `FindingKind`, named independently of serde. No wildcard arm: a new
/// variant breaks this file at compile time, which is the reminder to add it
/// to the array above and to `ui/src/types.ts`.
fn finding_kind_name(kind: FindingKind) -> &'static str {
    match kind {
        FindingKind::SecretInPlaintext => "secret_in_plaintext",
        FindingKind::BrokenSymlink => "broken_symlink",
        FindingKind::SkillDrift => "skill_drift",
        FindingKind::SkillDuplicate => "skill_duplicate",
        FindingKind::SkillChanged => "skill_changed",
        FindingKind::InvalidFrontmatter => "invalid_frontmatter",
        FindingKind::McpDivergent => "mcp_divergent",
        FindingKind::ConfigUnparseable => "config_unparseable",
        FindingKind::ConfigUnreadable => "config_unreadable",
        FindingKind::ConfigUnrecognised => "config_unrecognised",
        FindingKind::UnusedAgent => "unused_agent",
        FindingKind::PathAbsent => "path_absent",
        FindingKind::RegistryUnparseable => "registry_unparseable",
        FindingKind::RegistryEntryRefused => "registry_entry_refused",
    }
}

/// Every `ProviderAuth`, named independently of serde; see
/// `finding_kind_name`.
fn provider_auth_name(auth: ProviderAuth) -> &'static str {
    match auth {
        ProviderAuth::Oauth => "oauth",
        ProviderAuth::ApiKey => "api_key",
        ProviderAuth::EnvKey => "env_key",
        ProviderAuth::Command => "command",
        ProviderAuth::None => "none",
        ProviderAuth::Unknown => "unknown",
    }
}

fn wire<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("an enum serialises")
}
