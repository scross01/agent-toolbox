//! The vocabulary the CLI and the interface print: one JSON fixture generated
//! from the core's label functions.
//!
//! `ui/src/vocabulary.fixture.json` is the same document, and
//! `ui/src/vocabulary.test.ts` holds the interface's tables to it.
//! Regenerate with:
//!
//! `UPDATE_FIXTURE=1 cargo test -p atb-core --test vocabulary`

use atb_core::model::{Concern, InstallState, Severity, Surface, Transport};
use atb_core::paths::short_binary;
use atb_core::skills::verify::DifferenceKind;
use serde_json::{Map, Value, json};

fn entry(label: &str) -> Value {
    json!({ "label": label })
}

fn vocabulary() -> Value {
    let mut severity = Map::new();
    for (key, value) in [
        ("blocker", Severity::Blocker),
        ("attention", Severity::Attention),
        ("note", Severity::Note),
    ] {
        severity.insert(key.into(), json!({ "glyph": value.glyph() }));
    }
    let mut concern = Map::new();
    for value in [
        Concern::Broken,
        Concern::Credentials,
        Concern::Attention,
        Concern::Note,
    ] {
        concern.insert(
            value.label().into(),
            json!({ "glyph": value.glyph(), "label": value.label() }),
        );
    }
    json!({
        "severity": severity,
        "concern": concern,
        "surface": {
            "cli": entry(Surface::Cli.label()),
            "desktop": entry(Surface::Desktop.label()),
            "ide": entry(Surface::Ide.label()),
        },
        "transport": {
            "stdio": entry(Transport::Stdio.label()),
            "http": entry(Transport::Http.label()),
            "sse": entry(Transport::Sse.label()),
            "in_process": entry(Transport::InProcess.label()),
        },
        "difference": {
            "content": entry(DifferenceKind::Content.label()),
            "line_endings": entry(DifferenceKind::LineEndings.label()),
            "whitespace": entry(DifferenceKind::Whitespace.label()),
            "mode": entry(DifferenceKind::Mode.label()),
            "kind": entry(DifferenceKind::Kind.label()),
        },
        "install_state": {
            "installed": entry(InstallState::Installed.label()),
            "config_only": entry(InstallState::ConfigOnly.label()),
            "not_found": entry(InstallState::NotFound.label()),
        },
        "short_binary": {
            "/Applications/Visual Studio Code.app/Contents/MacOS/Electron":
                entry(&short_binary("/Applications/Visual Studio Code.app/Contents/MacOS/Electron")),
            "/usr/local/bin/claude": entry(&short_binary("/usr/local/bin/claude")),
        },
    })
}

#[test]
fn the_vocabulary_fixture_is_current() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ui/src/vocabulary.fixture.json");
    let text = serde_json::to_string_pretty(&vocabulary()).unwrap() + "\n";
    if std::env::var_os("UPDATE_FIXTURE").is_some() {
        std::fs::write(&path, text).unwrap();
        return;
    }
    let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(
        on_disk, text,
        "regenerate with UPDATE_FIXTURE=1 cargo test -p atb-core --test vocabulary"
    );
}
