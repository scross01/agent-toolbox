//! IDE-hosted extensions that are their own product: a host editor's
//! extension directory plus the folder-name prefix the extension installs
//! under. The folder name carries a version, so no literal path can name it.

use super::ScanPath;
use crate::platform::common;

pub struct IdeExtension {
    /// Registry id of the extension's own row.
    pub agent: &'static str,
    /// The host editor's extensions directory (platform-scoped).
    pub host: ScanPath,
    /// Every matching child directory starts with this prefix.
    pub prefix: &'static str,
}

pub const IDE_EXTENSIONS: &[IdeExtension] = &[IdeExtension {
    agent: "antigravity",
    host: common(".vscode/extensions"),
    prefix: "google.google-antigravity-",
}];

/// Matching child directories of `host`, sorted; empty when the host
/// directory is absent or has no child with the prefix.
pub fn matched(signal: &IdeExtension, host: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(host) else {
        return Vec::new();
    };
    let mut found: Vec<std::path::PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(signal.prefix))
        })
        .collect();
    found.sort();
    found
}
