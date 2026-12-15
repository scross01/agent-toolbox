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
