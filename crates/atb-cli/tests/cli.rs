//! The CLI's file-writing contract, run as the real binary against a scratch home.

use std::process::Command;

fn scratch_home(tag: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!("atb-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    home
}

/// `atb snapshot --out` is the one snapshot export: it writes the file the
/// static UI reads, with usage, and exits 0.
#[test]
fn snapshot_writes_a_file_and_exits_zero() {
    let home = scratch_home("snapshot");
    let out = home.join("snapshot.json");

    let status = Command::new(env!("CARGO_BIN_EXE_atb"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .args(["snapshot", "--out"])
        .arg(&out)
        .status()
        .unwrap();

    assert!(status.success());
    let text = std::fs::read_to_string(&out).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(
        value.get("schema").is_some(),
        "the snapshot is the model: {text}"
    );
    assert!(
        value.get("usage").is_some(),
        "the export carries usage: {text}"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// `atb journal` says so and exits 1 when the journal cannot be read; an
/// absent journal is still an empty one, not a failure.
#[test]
fn journal_reports_a_corrupt_file_and_is_empty_when_absent() {
    let home = scratch_home("journal");

    let absent = Command::new(env!("CARGO_BIN_EXE_atb"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .arg("journal")
        .output()
        .unwrap();
    assert_eq!(absent.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&absent.stdout).contains("no writes recorded"),
        "an absent journal is empty: {}",
        String::from_utf8_lossy(&absent.stdout)
    );

    let dir = home.join(".agent-toolbox");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("journal.jsonl"), "not json\n").unwrap();

    let corrupt = Command::new(env!("CARGO_BIN_EXE_atb"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .arg("journal")
        .output()
        .unwrap();
    assert_eq!(
        corrupt.status.code(),
        Some(1),
        "a corrupt journal is unreadable, not empty"
    );
    let stderr = String::from_utf8_lossy(&corrupt.stderr);
    assert!(
        stderr.contains("journal"),
        "stderr names the journal: {stderr}"
    );
    assert!(
        !String::from_utf8_lossy(&corrupt.stdout).contains("no writes recorded"),
        "a corrupt journal must not be reported as empty"
    );

    let _ = std::fs::remove_dir_all(&home);
}

/// `atb scan` no longer writes a snapshot: the flag is gone, not silently ignored.
#[test]
fn scan_no_longer_writes_a_snapshot_file() {
    let output = Command::new(env!("CARGO_BIN_EXE_atb"))
        .args(["scan", "--out", "/tmp/atb-should-not-exist.json"])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(2),
        "clap rejects the unknown flag"
    );
    assert!(!std::path::Path::new("/tmp/atb-should-not-exist.json").exists());
}

/// `--delegate` names the vendor path: when the vendor cannot run the verb the
/// command refuses, instead of silently editing the file itself.
#[test]
fn delegate_refuses_a_verb_the_vendor_cannot_run() {
    let home = scratch_home("delegate");
    std::fs::write(
        home.join(".claude.json"),
        r#"{"mcpServers":{"s":{"command":"run"}}}"#,
    )
    .unwrap();

    let delegated = Command::new(env!("CARGO_BIN_EXE_atb"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .args(["mcp", "--agent", "claude", "--disable", "s", "--delegate"])
        .output()
        .unwrap();
    assert_eq!(delegated.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&delegated.stderr);
    assert!(stderr.contains("--delegate"), "{stderr}");
    assert!(stderr.contains("natively"), "{stderr}");

    // Without the flag the same disable still previews a native edit.
    let native = Command::new(env!("CARGO_BIN_EXE_atb"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .args(["mcp", "--agent", "claude", "--disable", "s"])
        .output()
        .unwrap();
    assert_eq!(native.status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&home);
}

/// A delegated delete previews the exact vendor argv, scope included. The vendor
/// table only lists vendors with a proven remove, so the no-argv refusal has no
/// row to seed here; `remove_argv`'s unit test covers the None case.
#[test]
fn delegate_previews_the_scoped_remove_argv() {
    let home = scratch_home("delegate-preview");
    std::fs::write(
        home.join(".claude.json"),
        r#"{"mcpServers":{"s":{"command":"run"}}}"#,
    )
    .unwrap();

    let delegated = Command::new(env!("CARGO_BIN_EXE_atb"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .args(["mcp", "--agent", "claude", "--delete", "s", "--delegate"])
        .output()
        .unwrap();
    assert_eq!(
        delegated.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&delegated.stderr)
    );
    let stdout = String::from_utf8_lossy(&delegated.stdout);
    assert!(
        stdout.contains("claude mcp remove -s user s"),
        "the preview names the proven scope: {stdout}"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// Put a fake `claude` on a scratch PATH so a delegated apply runs a script
/// instead of the real vendor binary.
#[cfg(unix)]
fn fake_claude(home: &std::path::Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let path = bin.join("claude");
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
fn atb_with_path(home: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_atb"))
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("PATH", home.join("bin"))
        .args(args)
        .output()
        .unwrap()
}

/// A vendor that exits 0 without touching the file is refused: the removal did
/// not happen here. The pending line and the unused backup go too.
#[cfg(unix)]
#[test]
fn delegate_apply_refuses_a_vendor_that_changed_nothing() {
    let home = scratch_home("delegate-noop");
    fake_claude(&home, "exit 0");
    let config = home.join(".claude.json");
    let before = r#"{"mcpServers":{"s":{"command":"run"}}}"#;
    std::fs::write(&config, before).unwrap();

    let out = atb_with_path(
        &home,
        &[
            "mcp",
            "--agent",
            "claude",
            "--delete",
            "s",
            "--delegate",
            "--apply",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("did not change"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
    let journal = home.join(".agent-toolbox/journal.jsonl");
    assert!(
        std::fs::read_to_string(&journal)
            .unwrap_or_default()
            .trim()
            .is_empty(),
        "the pending line is gone"
    );
    let backups = home.join(".agent-toolbox/backups");
    assert_eq!(
        std::fs::read_dir(&backups)
            .map(|dir| dir.count())
            .unwrap_or(0),
        0,
        "the unused backup is removed"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// A vendor that really removes the entry commits the journal line, and undo
/// restores the exact bytes.
#[cfg(unix)]
#[test]
fn delegate_apply_commits_a_real_change_and_undo_restores_it() {
    let home = scratch_home("delegate-apply");
    fake_claude(&home, r#"echo '{"mcpServers":{}}' > "$HOME/.claude.json""#);
    let config = home.join(".claude.json");
    let before = r#"{"mcpServers":{"s":{"command":"run"}}}"#;
    std::fs::write(&config, before).unwrap();

    let out = atb_with_path(
        &home,
        &[
            "mcp",
            "--agent",
            "claude",
            "--delete",
            "s",
            "--delegate",
            "--apply",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        "{\"mcpServers\":{}}\n"
    );

    let undo = atb_with_path(&home, &["undo"]);
    assert_eq!(
        undo.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&undo.stderr)
    );
    assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
    let _ = std::fs::remove_dir_all(&home);
}

/// The shipped binary's write glue: apply journals the edit, undo restores the
/// exact bytes and drops the backup, and a second undo says there is nothing.
#[test]
fn apply_then_undo_restores_the_file() {
    let home = scratch_home("apply-undo");
    let config = home.join(".claude.json");
    let before = r#"{"mcpServers":{"s":{"command":"run"}}}"#;
    std::fs::write(&config, before).unwrap();
    let atb = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_atb"))
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .args(args)
            .output()
            .unwrap()
    };

    let applied = atb(&["mcp", "--agent", "claude", "--disable", "s", "--apply"]);
    assert_eq!(
        applied.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    assert_ne!(
        std::fs::read_to_string(&config).unwrap(),
        before,
        "the file was edited"
    );

    let journal = atb(&["journal"]);
    assert!(String::from_utf8_lossy(&journal.stdout).contains(".claude.json"));
    let backups = home.join(".agent-toolbox/backups");
    assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);

    let undone = atb(&["undo"]);
    assert_eq!(undone.status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        before,
        "exact bytes restored"
    );
    assert_eq!(
        std::fs::read_dir(&backups).unwrap().count(),
        0,
        "the backup is gone"
    );

    let again = atb(&["undo"]);
    assert_eq!(again.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&again.stderr).contains("nothing to undo"));

    let _ = std::fs::remove_dir_all(&home);
}

/// The first URL save creates the settings file; undo restores absence, so a
/// fresh machine is not left with an empty config that looks hand-written.
#[test]
fn undo_creation_cli_restores_absence_after_first_url_save() {
    let home = scratch_home("undo-creation");
    let atb = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_atb"))
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .args(args)
            .output()
            .unwrap()
    };

    let saved = atb(&["config", "--agentsview-url", "http://127.0.0.1:8080"]);
    assert_eq!(
        saved.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    let config = home.join(".config/agent-toolbox/config.toml");
    assert!(config.is_file(), "the first save creates the settings file");
    assert!(
        std::fs::read_to_string(&config)
            .unwrap()
            .contains("agentsview_url")
    );

    let undone = atb(&["undo"]);
    assert_eq!(
        undone.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&undone.stderr)
    );
    assert!(!config.exists(), "undo restores absence");
    assert_eq!(
        std::fs::read_dir(home.join(".agent-toolbox/backups"))
            .unwrap()
            .count(),
        0,
        "the spent backup is removed"
    );

    let _ = std::fs::remove_dir_all(&home);
}

/// The CLI shares the core patch: a token-only save keeps the endpoint, writes
/// no journal entry, and a read-only display never echoes the token.
#[test]
fn settings_adapter_cli_token_only_preserves_url_and_adds_no_journal() {
    let home = scratch_home("settings-adapter-token");
    let atb = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_atb"))
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .args(args)
            .output()
            .unwrap()
    };
    let config = home.join(".config/agent-toolbox/config.toml");
    let token = home.join(".config/agent-toolbox/agentsview.token");
    let journal = home.join(".agent-toolbox/journal.jsonl");

    let saved = atb(&["config", "--agentsview-url", "http://127.0.0.1:9100"]);
    assert_eq!(
        saved.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    let config_before = std::fs::read_to_string(&config).unwrap();
    let journal_before = std::fs::read_to_string(&journal).unwrap();

    let token_saved = atb(&["config", "--agentsview-token", "secret-token"]);
    assert_eq!(
        token_saved.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&token_saved.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        config_before,
        "a token-only save preserves the endpoint"
    );
    assert_eq!(std::fs::read_to_string(&token).unwrap(), "secret-token");
    assert_eq!(
        std::fs::read_to_string(&journal).unwrap(),
        journal_before,
        "a token-only save adds no journal entry"
    );

    // Omitting both flags is Keep for both fields: a read-only display.
    let shown = atb(&["config"]);
    assert_eq!(shown.status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(&config).unwrap(), config_before);
    let stdout = String::from_utf8_lossy(&shown.stdout);
    assert!(!stdout.contains("secret-token"), "{stdout}");

    let _ = std::fs::remove_dir_all(&home);
}

/// A failed URL write after the token write restores the previous token and
/// exits 3, with no token value in the diagnostics.
#[test]
fn settings_adapter_cli_failed_combined_change_exits_3_and_restores_token() {
    let home = scratch_home("settings-adapter-fail");
    let config = home.join(".config/agent-toolbox/config.toml");
    let token = home.join(".config/agent-toolbox/agentsview.token");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    let before = "agentsview_url = \"http://127.0.0.1:8080\"\n";
    std::fs::write(&config, before).unwrap();
    std::fs::write(&token, "old-token").unwrap();
    // A directory where the journal file belongs makes the URL write fail after
    // the token write has succeeded.
    let data = home.join(".agent-toolbox");
    std::fs::create_dir_all(data.join("journal.jsonl")).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_atb"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .args([
            "config",
            "--agentsview-url",
            "http://127.0.0.1:9999",
            "--agentsview-token",
            "new-secret-token",
        ])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("the previous token was restored"),
        "{stderr}"
    );
    assert!(!stderr.contains("new-secret-token"), "{stderr}");
    assert!(!stderr.contains("old-token"), "{stderr}");
    assert_eq!(
        std::fs::read_to_string(&token).unwrap(),
        "old-token",
        "the previous token is restored"
    );
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        before,
        "the URL stays unchanged"
    );

    let _ = std::fs::remove_dir_all(&home);
}

/// `atb doctor` is the CI surface: the exit code, the JSON envelope, SARIF
/// precedence and the ignore round-trip, all on one real run.
#[test]
fn doctor_reports_and_ignores_a_finding() {
    let home = scratch_home("doctor");
    std::fs::write(home.join(".claude.json"), "{ not json").unwrap();
    let runtime = home.join("runtime");
    std::fs::create_dir_all(&runtime).unwrap();

    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_atb"))
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            // Keep the usage probe away from any daemon of the real session.
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("NO_COLOR", "1")
            .args(args)
            .output()
            .unwrap()
    };

    let plain = run(&["doctor"]);
    assert_eq!(plain.status.code(), Some(2), "{:?}", plain);
    let plain_text = String::from_utf8_lossy(&plain.stdout);
    assert!(plain_text.contains("Broken · 1"), "{plain_text}");
    assert!(!plain_text.contains("Blocker"), "{plain_text}");

    let json = run(&["--json", "doctor"]);
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["summary"]["exit"], 2);
    assert_eq!(value["summary"]["broken"], 1);
    assert_eq!(value["summary"]["credentials"], 0);
    let blocker = value["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|finding| finding["severity"] == "blocker")
        .expect("a blocker");
    let id = blocker["id"]
        .as_str()
        .expect("a blocker with an id")
        .to_string();
    // The text listing shows the title; the id is in the JSON.
    let title = blocker["title"]
        .as_str()
        .expect("a blocker title")
        .to_string();

    // `--sarif` wins over the global `--json`.
    let sarif = run(&["--json", "doctor", "--sarif"]);
    let report: serde_json::Value = serde_json::from_slice(&sarif.stdout).unwrap();
    assert_eq!(report["version"], "2.1.0");

    let ignored = run(&["doctor", "--ignore", &id]);
    assert_eq!(ignored.status.code(), Some(0), "{:?}", ignored);
    let listed = run(&["doctor", "--ignored"]);
    assert!(String::from_utf8_lossy(&listed.stdout).contains(&title));

    let restored = run(&["doctor", "--unignore", &id]);
    assert_eq!(restored.status.code(), Some(0), "{:?}", restored);
    // The blocker is active again.
    assert_eq!(run(&["doctor"]).status.code(), Some(2));

    let _ = std::fs::remove_dir_all(&home);
}

/// `atb agents --role` narrows by role, prints the Runs column and marks an
/// orchestrator row; `--json` carries roles and hosts.
#[test]
fn agents_lists_orchestrators_by_role_and_runs() {
    let home = scratch_home("agents-roles");
    std::fs::create_dir_all(home.join(".config/agent-toolbox")).unwrap();
    std::fs::create_dir_all(home.join(".my-orch")).unwrap();
    std::fs::write(
        home.join(".config/agent-toolbox/registry.toml"),
        r#"[[agents]]
id = "my-orch"
name = "My Orchestrator"
roots = ["~/.my-orch"]
roles = ["orchestrator"]
hosts = ["opencode"]
"#,
    )
    .unwrap();
    let runtime = home.join("runtime");
    std::fs::create_dir_all(&runtime).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_atb"))
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("NO_COLOR", "1")
            .args(args)
            .output()
            .unwrap()
    };

    let orchestrators = run(&["agents", "--role", "orchestrator"]);
    assert_eq!(orchestrators.status.code(), Some(0), "{:?}", orchestrators);
    let text = String::from_utf8_lossy(&orchestrators.stdout);
    assert!(text.contains("My Orchestrator · orchestrator"), "{text}");
    assert!(text.contains("OpenCode (capable)"), "{text}");
    assert!(text.contains("runs"), "{text}");

    let harnesses = run(&["agents", "--role", "harness"]);
    let text = String::from_utf8_lossy(&harnesses.stdout);
    assert!(!text.contains("My Orchestrator"), "{text}");

    let json = run(&["--json", "agents", "--role", "orchestrator"]);
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["filtered"], true);
    let row = value["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "my-orch")
        .expect("the overlay orchestrator");
    assert_eq!(row["roles"], serde_json::json!(["orchestrator"]));
    assert_eq!(row["hosts"][0]["agent"], "opencode");
    assert_eq!(row["hosts"][0]["state"], "capable");
    assert_eq!(
        row["no_own_counts"],
        serde_json::json!(["mcp", "skills", "providers", "plugins", "hooks"])
    );
    let _ = std::fs::remove_dir_all(&home);
}
