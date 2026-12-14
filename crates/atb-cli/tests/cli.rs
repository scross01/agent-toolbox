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
