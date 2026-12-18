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
    assert!(std::fs::read_to_string(&config)
        .unwrap()
        .contains("agentsview_url"));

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
