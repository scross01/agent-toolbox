//! Read-only check of an installed skill against the upstream folder tree its
//! install record names.
//!
//! A v3 lock stores `skillFolderHash`, the git tree id of the skill folder in
//! the source repository. This module fetches that tree from GitHub and compares
//! each file's git blob id with the copy in the shared hub. Nothing is written:
//! no file, no backup, no journal.
//!
//! The GitHub request is made only when a person asks for it
//! (`atb skills --verify`). It never runs as part of a scan, and a failure to
//! reach GitHub is reported as "not checked" rather than as a change.

use super::hash::{EXCLUDED_DIRS, EXCLUDED_FILES};
use super::{installed_hub_dir, manifest};
use crate::model::InstallSource;
use crate::paths;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const API: &str = "https://api.github.com";
/// How many changed files get a second request to tell an edit from a line
/// ending or a whitespace change. Enough for a normal skill; a cap keeps the
/// request count bounded. A file beyond the cap is named as unchecked and is
/// never counted as drift.
const BLOB_FETCH_LIMIT: usize = 5;
/// At most this many skills are checked at once: each check spawns curl and
/// spends GitHub's anonymous rate limit.
const VERIFY_WORKERS: usize = 4;

#[derive(Debug, Serialize)]
pub struct InstallVerification {
    pub name: String,
    /// The hub directory that was compared, as the user writes home.
    pub dir: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The upstream tree the install record names.
    pub tree: String,
    pub state: VerifyState,
    /// Why the check could not run; absent when it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Files present on both sides.
    pub compared: usize,
    /// Files that differ in a way that counts, plus the files that are missing
    /// here or extra. A file that differs only in its line endings or in
    /// whitespace is named in `changed` but not counted, as the installer's own
    /// hash ignores CRLF and a reformatted copy is the same content. A file the
    /// fetch cap left unchecked is not counted either.
    pub differing: usize,
    pub changed: Vec<FileDifference>,
    pub missing: Vec<String>,
    pub extra: Vec<String>,
    /// Files whose bytes differ but whose line endings and whitespace were not
    /// compared: the check stops after a few extra requests. Named, not counted:
    /// the record cannot say whether the difference is real.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unchecked: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerifyState {
    Match,
    Changed,
    Unknown,
}

impl VerifyState {
    /// 0 when the files match, 1 when they differ, 3 when nothing could be
    /// checked. The same codes the rest of the CLI uses.
    pub fn exit_code(self) -> i32 {
        match self {
            VerifyState::Match => 0,
            VerifyState::Changed => 1,
            VerifyState::Unknown => 3,
        }
    }
}

/// One code for a set of checks: changed outranks unknown, because a difference
/// is a fact and an unreachable upstream is a limit. Kept beside the per-check
/// code so the aggregate cannot drift from it.
pub fn every_exit_code(states: impl IntoIterator<Item = VerifyState>) -> i32 {
    let mut code = 0;
    for state in states {
        match state.exit_code() {
            1 => return 1,
            3 => code = 3,
            _ => {}
        }
    }
    code
}

/// One file that differs, and every way it differs. A file can be wrong in
/// more than one way at once: an edited script whose bit also changed names
/// both, so one run is enough to know what to fix.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct FileDifference {
    pub path: String,
    /// Never empty. `content`, `line_endings` or `whitespace` first where
    /// present, then the bit, then `kind`.
    pub kinds: Vec<DifferenceKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DifferenceKind {
    /// The bytes differ, and not only in their line endings or whitespace.
    Content,
    /// The bytes are equal once CRLF becomes LF.
    LineEndings,
    /// The bytes differ after line endings are normalised, but are equal once
    /// runs of whitespace collapse: extra spaces, a tab for spaces, indentation.
    Whitespace,
    /// The executable bit differs: a script that can no longer run, or one that
    /// suddenly can.
    Mode,
    /// One side has a file where the other has a link, or the reverse.
    Kind,
}

impl DifferenceKind {
    /// The one phrase per kind, printed by the CLI and the interface alike.
    pub fn label(self) -> &'static str {
        match self {
            DifferenceKind::Content => "content differs",
            DifferenceKind::LineEndings => "line endings only",
            DifferenceKind::Whitespace => "whitespace only",
            DifferenceKind::Mode => "executable bit differs",
            DifferenceKind::Kind => "file where the source has a link",
        }
    }
}

/// Check one installed skill against the tree its record names. `path` is any
/// copy's directory, as `atb skills` shows it.
pub fn verify(path: &str) -> Result<InstallVerification, crate::error::CoreError> {
    verify_inner(path).map_err(crate::error::CoreError::Refused)
}

fn verify_inner(path: &str) -> Result<InstallVerification, String> {
    let sheet = super::sheet_at(path).map_err(|error| error.to_string())?;
    let Some(source) = manifest::install_lock().remove(&sheet.name) else {
        return Err(format!(
            "`{}` has no install record, so nothing names an upstream tree",
            sheet.name
        ));
    };
    verify_skill(&sheet.name, sheet.hub.as_deref(), &source)
}

/// The check for one already-resolved skill. `verify_all` reuses this so each
/// connected skill does not rebuild the whole scan.
fn verify_skill(
    name: &str,
    hub: Option<&Path>,
    source: &InstallSource,
) -> Result<InstallVerification, String> {
    let Some(tree) = source.skill_folder_hash.clone() else {
        return Err(format!(
            "the install record for `{name}` holds no skillFolderHash; run `npx skills add` again to record one"
        ));
    };
    let Some(dir) = hub else {
        return Err(format!("`{name}` has no copy in the shared hub to compare"));
    };

    let mut result = InstallVerification {
        name: name.to_string(),
        dir: paths::display(dir),
        source: source.source.clone(),
        commit: source.commit.clone(),
        tree,
        state: VerifyState::Unknown,
        reason: None,
        compared: 0,
        differing: 0,
        changed: Vec::new(),
        missing: Vec::new(),
        extra: Vec::new(),
        unchecked: Vec::new(),
    };

    let upstream = match upstream_tree(&source.source, &result.tree) {
        Ok(tree) => tree,
        Err(reason) => {
            result.reason = Some(reason);
            return Ok(result);
        }
    };
    let local = match local_files(dir) {
        Ok(files) => files,
        Err(error) => {
            result.reason = Some(format!("cannot read {}: {error}", result.dir));
            return Ok(result);
        }
    };

    let (mut changed, missing, extra) = compare(&upstream, &local);
    result.compared = upstream
        .keys()
        .filter(|path| local.contains_key(*path))
        .count();

    // A file whose bytes differ may differ only in its line endings or in
    // whitespace: the v2 folder hash ignores CRLF, and a reformatted copy is the
    // same content. A file the cap leaves unexamined is named unchecked rather
    // than counted as drift.
    let unchecked = resolve_formatting(&mut changed, BLOB_FETCH_LIMIT, &local, |path| {
        upstream
            .get(path)
            .and_then(|file| upstream_blob(&source.source, &file.sha).ok())
    });

    let (state, differing) = settle(&changed, &unchecked, missing.len(), extra.len());
    result.state = state;
    result.differing = differing;
    if state == VerifyState::Unknown && !unchecked.is_empty() {
        result.reason = Some(format!(
            "{} file(s) were not checked for line endings or whitespace; the check stops after {BLOB_FETCH_LIMIT} extra requests",
            unchecked.len()
        ));
    }
    result.changed = changed;
    result.missing = missing;
    result.extra = extra;
    result.unchecked = unchecked;
    Ok(result)
}

/// Tell an edit from a formatting change for at most `limit` files. A line
/// ending or whitespace difference is named as such; a file the cap leaves
/// unexamined loses its content verdict and is named unchecked: the check
/// cannot say whether those bytes are drift.
fn resolve_formatting(
    changed: &mut Vec<FileDifference>,
    limit: usize,
    local: &BTreeMap<String, LocalFile>,
    mut fetch: impl FnMut(&str) -> Option<Vec<u8>>,
) -> Vec<String> {
    let mut fetches = 0;
    let mut unchecked = Vec::new();
    for difference in changed.iter_mut() {
        let Some(index) = difference
            .kinds
            .iter()
            .position(|kind| *kind == DifferenceKind::Content)
        else {
            continue;
        };
        if fetches == limit {
            difference.kinds.remove(index);
            unchecked.push(difference.path.clone());
            continue;
        }
        let Some(local_file) = local.get(&difference.path) else {
            continue;
        };
        fetches += 1;
        let Some(bytes) = fetch(&difference.path) else {
            continue;
        };
        if normalize_line_endings(&bytes) == normalize_line_endings(&local_file.bytes) {
            difference.kinds[index] = DifferenceKind::LineEndings;
        } else if normalize_whitespace(&bytes) == normalize_whitespace(&local_file.bytes) {
            difference.kinds[index] = DifferenceKind::Whitespace;
        }
    }
    // A file whose only difference was the unchecked content is now empty.
    changed.retain(|difference| !difference.kinds.is_empty());
    unchecked
}

/// A difference that counts: anything but formatting.
fn substantive(kind: &DifferenceKind) -> bool {
    !matches!(
        kind,
        DifferenceKind::LineEndings | DifferenceKind::Whitespace
    )
}

/// The verdict and the count. A file that differs only in its line endings or
/// whitespace, or one the cap left unchecked, is named but never counted. When
/// the checked files agree but some were not checked, the verdict is unknown,
/// never match.
fn settle(
    changed: &[FileDifference],
    unchecked: &[String],
    missing: usize,
    extra: usize,
) -> (VerifyState, usize) {
    let substantive_change = changed
        .iter()
        .any(|difference| difference.kinds.iter().any(substantive));
    if substantive_change || missing > 0 || extra > 0 {
        return (
            VerifyState::Changed,
            differing_files(changed, missing, extra),
        );
    }
    if !unchecked.is_empty() {
        return (VerifyState::Unknown, 0);
    }
    (VerifyState::Match, 0)
}

/// Run `work` for every index at most `workers` at a time, returning results in
/// index order. Every index runs exactly once.
fn in_parallel<T: Send>(count: usize, workers: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let workers = workers.min(count).max(1);
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<T>>> = Mutex::new((0..count).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= count {
                        break;
                    }
                    let value = work(index);
                    results.lock().unwrap()[index] = Some(value);
                }
            });
        }
    });
    results
        .into_inner()
        .unwrap()
        .into_iter()
        .map(|value| value.expect("every index ran exactly once"))
        .collect()
}

/// Every install record, checked with a bounded pool. A record whose skill has
/// no copy on disk is reported as not checked rather than dropped: the record
/// still says an install happened, and its absence is worth seeing. The answers
/// keep the lock's order, as the one-by-one check gave them.
pub fn verify_all() -> Vec<InstallVerification> {
    let scan = super::read_all(&crate::registry::tables());
    let lock = manifest::install_lock();
    // Resolving a record's skill is a scan lookup: cheap and read-only, so it
    // stays here. Only the checks (each spawning curl) go to the pool.
    let mut answers: Vec<Option<InstallVerification>> = (0..lock.len()).map(|_| None).collect();
    let mut to_check: Vec<(usize, String, Option<PathBuf>, &InstallSource)> = Vec::new();
    for (index, (name, source)) in lock.iter().enumerate() {
        let Some(skill) = scan.skills.iter().find(|skill| &skill.name == name) else {
            answers[index] = Some(unchecked(
                name,
                source,
                format!("no copy of `{name}` is installed"),
            ));
            continue;
        };
        to_check.push((
            index,
            skill.name.clone(),
            installed_hub_dir(&skill.copies),
            source,
        ));
    }

    let checks = in_parallel(to_check.len(), VERIFY_WORKERS, |index| {
        let (_, name, hub, source) = &to_check[index];
        match verify_skill(name.as_str(), hub.as_deref(), source) {
            Ok(check) => check,
            Err(reason) => unchecked(name, source, reason),
        }
    });
    for ((index, ..), check) in to_check.iter().zip(checks) {
        answers[*index] = Some(check);
    }

    answers
        .into_iter()
        .map(|answer| answer.expect("every install record got one answer"))
        .collect()
}

/// What the summary line counts: every file that differs in a way that counts,
/// a missing file and an extra one. A CRLF-only or whitespace-only file is
/// named, not counted.
fn differing_files(changed: &[FileDifference], missing: usize, extra: usize) -> usize {
    changed
        .iter()
        .filter(|difference| difference.kinds.iter().any(substantive))
        .count()
        + missing
        + extra
}

/// A record that could not be checked, with the reason it could not.
fn unchecked(name: &str, source: &InstallSource, reason: String) -> InstallVerification {
    InstallVerification {
        name: name.to_string(),
        dir: String::new(),
        source: source.source.clone(),
        commit: source.commit.clone(),
        tree: source.skill_folder_hash.clone().unwrap_or_default(),
        state: VerifyState::Unknown,
        reason: Some(reason),
        compared: 0,
        differing: 0,
        changed: Vec::new(),
        missing: Vec::new(),
        extra: Vec::new(),
        unchecked: Vec::new(),
    }
}

struct UpstreamFile {
    sha: String,
    mode: String,
}

#[derive(Deserialize)]
struct TreeAnswer {
    tree: Vec<TreeEntry>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    sha: String,
    #[serde(default)]
    mode: String,
}

/// The folder's files, keyed by their `/`-separated path inside it.
fn upstream_tree(source: &str, tree: &str) -> Result<BTreeMap<String, UpstreamFile>, String> {
    let url = format!("{API}/repos/{source}/git/trees/{tree}?recursive=1");
    let body = get(&url)?;
    let answer: TreeAnswer = serde_json::from_slice(&body)
        .map_err(|error| format!("GitHub answered with JSON this build does not read: {error}"))?;
    if answer.truncated {
        return Err("the upstream tree is too large for one GitHub answer".to_string());
    }
    let mut out = BTreeMap::new();
    for entry in answer.tree {
        // A submodule is not a file this copy carries, so it is not compared.
        if entry.kind == "blob" {
            out.insert(
                entry.path,
                UpstreamFile {
                    sha: entry.sha,
                    mode: entry.mode,
                },
            );
        }
    }
    Ok(out)
}

fn upstream_blob(source: &str, sha: &str) -> Result<Vec<u8>, String> {
    let body = get(&format!("{API}/repos/{source}/git/blobs/{sha}"))?;
    let value: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|error| format!("GitHub answered with JSON this build does not read: {error}"))?;
    let encoding = value.get("encoding").and_then(|v| v.as_str()).unwrap_or("");
    let content = value.get("content").and_then(|v| v.as_str()).unwrap_or("");
    if encoding != "base64" {
        return Err(format!("GitHub sent the blob as {encoding}"));
    }
    decode_base64(content).ok_or_else(|| "GitHub sent a blob this build cannot decode".to_string())
}

/// One HTTPS GET through the system's `curl`, so the core needs no TLS stack.
/// The token goes in on stdin: a command line is readable by other processes.
fn get(url: &str) -> Result<Vec<u8>, String> {
    let mut command = Command::new("curl");
    command
        .args([
            "-sS",
            "--fail",
            "--max-time",
            "20",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: agent-toolbox",
            "--config",
            "-",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Refuse a malformed token before running anything: a line break would
    // inject curl config directives.
    let auth = github_token()
        .map(|token| curl_auth_line(&token))
        .transpose()?;
    let mut child = command.spawn().map_err(|error| {
        format!("the GitHub check needs `curl` on PATH, and it could not run: {error}")
    })?;
    {
        let stdin = child.stdin.as_mut().expect("stdin is piped");
        if let Some(line) = &auth {
            stdin.write_all(line.as_bytes()).ok();
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("curl did not answer: {error}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if detail.is_empty() {
            "the GitHub request failed".to_string()
        } else {
            format!("the GitHub request failed: {detail}")
        });
    }
    Ok(output.stdout)
}

/// The curl config line carrying the token, or a refusal that never echoes it.
/// A line break would end the quoted value and inject config directives.
fn curl_auth_line(token: &str) -> Result<String, String> {
    if !crate::secrets::header_value_ok(token) {
        return Err(
            "the GitHub token contains a line break; refusing to pass it to curl".to_string(),
        );
    }
    let escaped = token.replace('\\', "\\\\").replace('"', "\\\"");
    Ok(format!("header = \"Authorization: Bearer {escaped}\"\n"))
}

/// `GITHUB_TOKEN` or `GH_TOKEN`, as the installer reads them.
fn github_token() -> Option<String> {
    ["GITHUB_TOKEN", "GH_TOKEN"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .filter(|token| !token.is_empty())
}

struct LocalFile {
    bytes: Vec<u8>,
    symlink: bool,
    /// The executable bit, or `None` where the platform has no such bit
    /// (Windows), so a missing bit is not invented there.
    executable: Option<bool>,
}

fn local_files(root: &Path) -> io::Result<BTreeMap<String, LocalFile>> {
    let mut out = BTreeMap::new();
    let mut ancestors = HashSet::new();
    walk(root, "", &mut ancestors, &mut out)?;
    Ok(out)
}

fn walk(
    dir: &Path,
    prefix: &str,
    ancestors: &mut HashSet<PathBuf>,
    out: &mut BTreeMap<String, LocalFile>,
) -> io::Result<()> {
    let real = fs::canonicalize(dir)?;
    if !ancestors.insert(real.clone()) {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if EXCLUDED_FILES.contains(&name.as_str()) {
            continue;
        }
        let path = format!("{prefix}{name}");
        let full = entry.path();
        let meta = fs::symlink_metadata(&full)?;
        if meta.file_type().is_symlink() {
            // A link is a blob of its target text in git.
            out.insert(
                path,
                LocalFile {
                    bytes: fs::read_link(&full)?.to_string_lossy().as_bytes().to_vec(),
                    symlink: true,
                    executable: None,
                },
            );
        } else if meta.is_dir() {
            if EXCLUDED_DIRS.contains(&name.as_str()) {
                continue;
            }
            walk(&full, &format!("{path}/"), ancestors, out)?;
        } else if meta.is_file() {
            out.insert(
                path,
                LocalFile {
                    bytes: fs::read(&full)?,
                    symlink: false,
                    executable: is_executable(&meta),
                },
            );
        }
    }
    ancestors.remove(&real);
    Ok(())
}

/// Compare the two sides. Every difference names the file and each way it
/// differs; an edit reads as `content`, a CRLF change as `line_endings`, a
/// whitespace-only change as `whitespace`, and both go with the bit when it also
/// changed.
fn compare(
    upstream: &BTreeMap<String, UpstreamFile>,
    local: &BTreeMap<String, LocalFile>,
) -> (Vec<FileDifference>, Vec<String>, Vec<String>) {
    let mut changed = Vec::new();
    let mut missing = Vec::new();
    for (path, file) in upstream {
        let Some(local_file) = local.get(path) else {
            missing.push(path.clone());
            continue;
        };
        let upstream_link = file.mode == "120000";
        let mut kinds = Vec::new();
        // A link has no executable bit of its own, so the two checks never
        // both fire for the same file.
        if upstream_link != local_file.symlink {
            kinds.push(DifferenceKind::Kind);
        } else if blob_sha(&local_file.bytes) != file.sha {
            kinds.push(DifferenceKind::Content);
        }
        if let (Some(upstream), Some(local)) =
            (upstream_executable(&file.mode), local_file.executable)
            && upstream != local
        {
            kinds.push(DifferenceKind::Mode);
        }
        if !kinds.is_empty() {
            changed.push(FileDifference {
                path: path.clone(),
                kinds,
            });
        }
    }
    let extra = local
        .keys()
        .filter(|path| !upstream.contains_key(*path))
        .cloned()
        .collect();
    (changed, missing, extra)
}

/// What git says about the executable bit. A mode this build does not know
/// (`040000`, a tree) answers `None` and is not compared.
fn upstream_executable(mode: &str) -> Option<bool> {
    match mode {
        "100755" => Some(true),
        "100644" | "100664" => Some(false),
        _ => None,
    }
}

/// The local executable bit, or `None` where the platform has none.
#[cfg(unix)]
fn is_executable(meta: &fs::Metadata) -> Option<bool> {
    use std::os::unix::fs::PermissionsExt;
    Some(meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(_meta: &fs::Metadata) -> Option<bool> {
    None
}

/// A git blob id: SHA-1 over `blob <len>NUL<bytes>`.
fn blob_sha(bytes: &[u8]) -> String {
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", bytes.len()).as_bytes());
    hash.update(bytes);
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// CRLF becomes LF, so a Windows checkout compares equal to its source.
fn normalize_line_endings(bytes: &[u8]) -> Vec<u8> {
    if !bytes.windows(2).any(|pair| pair == b"\r\n") {
        return bytes.to_vec();
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
            out.push(b'\n');
            index += 2;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    out
}

/// The text with every run of whitespace on a line collapsed to one space and
/// the line trimmed, so extra spaces, a tab for spaces or a re-indent compare
/// equal. Line structure is kept: a real edit still differs. A file with a NUL
/// byte is binary and is returned as it is.
fn normalize_whitespace(bytes: &[u8]) -> Vec<u8> {
    if bytes.contains(&0) {
        return bytes.to_vec();
    }
    let mut out = Vec::with_capacity(bytes.len());
    for (index, line) in bytes.split(|byte| *byte == b'\n').enumerate() {
        if index > 0 {
            out.push(b'\n');
        }
        let mut first = true;
        for word in line
            .split(|byte| byte.is_ascii_whitespace())
            .filter(|word| !word.is_empty())
        {
            if !first {
                out.push(b' ');
            }
            first = false;
            out.extend_from_slice(word);
        }
    }
    out
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        } as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upstream(mode: &str, sha: &str) -> UpstreamFile {
        UpstreamFile {
            sha: sha.into(),
            mode: mode.into(),
        }
    }

    fn local(bytes: &[u8], symlink: bool) -> LocalFile {
        LocalFile {
            bytes: bytes.to_vec(),
            symlink,
            executable: Some(false),
        }
    }

    fn local_executable(bytes: &[u8]) -> LocalFile {
        LocalFile {
            bytes: bytes.to_vec(),
            symlink: false,
            executable: Some(true),
        }
    }

    #[test]
    fn a_plain_token_makes_one_header_line() {
        assert_eq!(
            curl_auth_line("abc"),
            Ok("header = \"Authorization: Bearer abc\"\n".to_string())
        );
    }

    #[test]
    fn quotes_and_backslashes_are_escaped() {
        let line = curl_auth_line("a\"b\\c").unwrap();
        assert!(line.contains("a\\\"b\\\\c"), "{line}");
        assert_eq!(line.lines().count(), 1, "{line}");
    }

    /// A line break would end the quoted value and start a new curl directive.
    #[test]
    fn a_token_with_a_line_break_is_refused() {
        for token in ["SENTINELone\nSENTINELtwo", "SENTINELone\rSENTINELtwo"] {
            let error = curl_auth_line(token).expect_err("a line break is refused");
            assert!(!error.contains("SENTINELone"), "{error}");
            assert!(!error.contains("SENTINELtwo"), "{error}");
        }
    }

    #[test]
    fn a_blob_id_matches_git() {
        // `git hash-object` for a file holding one byte, "x".
        assert_eq!(blob_sha(b"x"), "c1b0730e0133447badcfd47fd144e254807b06e1");
    }

    /// A file edited and chmodded is named twice in one run: the reader does
    /// not fix the content, then run again to learn the bit is wrong too.
    #[test]
    fn an_edit_and_a_bit_change_are_both_named() {
        let upstream = BTreeMap::from([(
            "run.sh".to_string(),
            upstream("100755", &blob_sha(b"#!/bin/sh\n")),
        )]);
        let local = BTreeMap::from([("run.sh".to_string(), local(b"#!/bin/sh\n# edit\n", false))]);

        let (changed, _, _) = compare(&upstream, &local);
        assert_eq!(
            changed,
            [FileDifference {
                path: "run.sh".into(),
                kinds: vec![DifferenceKind::Content, DifferenceKind::Mode],
            }]
        );
    }

    #[test]
    fn the_two_sides_are_compared_by_content_and_kind() {
        let sha = blob_sha(b"same");
        let upstream = BTreeMap::from([
            ("SKILL.md".to_string(), upstream("100644", &sha)),
            ("gone.md".to_string(), upstream("100644", &sha)),
            (
                "script".to_string(),
                upstream("100755", "0".repeat(40).as_str()),
            ),
        ]);
        let local = BTreeMap::from([
            ("SKILL.md".to_string(), local(b"changed", false)),
            ("edited.md".to_string(), local(b"x", false)),
            ("script".to_string(), local(b"x", false)),
        ]);

        let (changed, missing, extra) = compare(&upstream, &local);
        assert_eq!(missing, ["gone.md"]);
        assert_eq!(extra, ["edited.md"]);
        assert_eq!(
            changed,
            [
                FileDifference {
                    path: "SKILL.md".into(),
                    kinds: vec![DifferenceKind::Content]
                },
                FileDifference {
                    path: "script".into(),
                    kinds: vec![DifferenceKind::Content, DifferenceKind::Mode]
                }
            ]
        );
    }

    /// A script that lost its executable bit, and one that gained it, are both
    /// differences. Content is compared first, so an edit is not hidden behind
    /// a mode change.
    #[test]
    fn a_lost_or_added_executable_bit_is_a_difference() {
        let sha = blob_sha(b"#!/bin/sh\n");
        let upstream = BTreeMap::from([
            ("run.sh".to_string(), upstream("100755", &sha)),
            ("plain.txt".to_string(), upstream("100644", &sha)),
            ("edited.sh".to_string(), upstream("100755", &sha)),
        ]);
        let local = BTreeMap::from([
            ("run.sh".to_string(), local(b"#!/bin/sh\n", false)),
            ("plain.txt".to_string(), local_executable(b"#!/bin/sh\n")),
            (
                "edited.sh".to_string(),
                local(b"#!/bin/sh # edited\n", false),
            ),
        ]);

        let (changed, _, _) = compare(&upstream, &local);
        assert_eq!(
            changed,
            [
                FileDifference {
                    path: "edited.sh".into(),
                    kinds: vec![DifferenceKind::Content, DifferenceKind::Mode]
                },
                FileDifference {
                    path: "plain.txt".into(),
                    kinds: vec![DifferenceKind::Mode]
                },
                FileDifference {
                    path: "run.sh".into(),
                    kinds: vec![DifferenceKind::Mode]
                }
            ]
        );
    }

    /// A platform without an executable bit (Windows) is not told that every
    /// script lost one.
    #[test]
    fn a_platform_without_the_bit_does_not_report_it() {
        let sha = blob_sha(b"x");
        let upstream = BTreeMap::from([("run.sh".to_string(), upstream("100755", &sha))]);
        let local = BTreeMap::from([(
            "run.sh".to_string(),
            LocalFile {
                bytes: b"x".to_vec(),
                symlink: false,
                executable: None,
            },
        )]);
        let (changed, _, _) = compare(&upstream, &local);
        assert!(changed.is_empty());
    }

    #[test]
    fn a_link_where_git_has_a_file_is_a_kind_difference() {
        let upstream =
            BTreeMap::from([("SKILL.md".to_string(), upstream("100644", &blob_sha(b"x")))]);
        let local = BTreeMap::from([("SKILL.md".to_string(), local(b"x", true))]);
        let (changed, _, _) = compare(&upstream, &local);
        assert_eq!(changed[0].kinds, [DifferenceKind::Kind]);
    }

    /// A file that differs only in CRLF or whitespace is named but not counted,
    /// and a missing or extra file is counted, so "N of M" names every file a
    /// reader must fix.
    #[test]
    fn the_summary_counts_every_file_that_counts() {
        let changed = vec![
            FileDifference {
                path: "SKILL.md".into(),
                kinds: vec![DifferenceKind::Content, DifferenceKind::Mode],
            },
            FileDifference {
                path: "run.sh".into(),
                kinds: vec![DifferenceKind::LineEndings],
            },
            FileDifference {
                path: "spaced.md".into(),
                kinds: vec![DifferenceKind::Whitespace],
            },
        ];
        assert_eq!(differing_files(&changed, 1, 2), 4);
        assert_eq!(
            differing_files(
                &[FileDifference {
                    path: "run.sh".into(),
                    kinds: vec![DifferenceKind::LineEndings, DifferenceKind::Whitespace],
                }],
                0,
                0
            ),
            0
        );
    }

    /// The cap is not a verdict: a sixth CRLF-only file is named unchecked, and
    /// the run says unknown rather than match or changed.
    #[test]
    fn a_file_beyond_the_fetch_cap_is_unchecked_not_changed() {
        let mut changed: Vec<FileDifference> = (0..6)
            .map(|index| FileDifference {
                path: format!("f{index}"),
                kinds: vec![DifferenceKind::Content],
            })
            .collect();
        let local: BTreeMap<String, LocalFile> = (0..6)
            .map(|index| (format!("f{index}"), local(b"a\n", false)))
            .collect();
        let mut calls = 0;
        let unchecked = resolve_formatting(&mut changed, 5, &local, |_| {
            calls += 1;
            Some(b"a\r\n".to_vec())
        });

        assert_eq!(calls, 5, "one request per file inside the cap");
        assert_eq!(unchecked, ["f5"]);
        assert!(changed.iter().all(|difference| difference.path != "f5"));
        assert!(
            changed
                .iter()
                .all(|difference| difference.kinds == [DifferenceKind::LineEndings])
        );
        assert_eq!(
            settle(&changed, &unchecked, 0, 0),
            (VerifyState::Unknown, 0)
        );
    }

    /// A checked difference beside an unchecked one keeps the verdict changed and
    /// is counted; the unchecked file is still named but adds nothing.
    #[test]
    fn a_checked_difference_still_counts_beside_an_unchecked_one() {
        let changed = vec![FileDifference {
            path: "run.sh".into(),
            kinds: vec![DifferenceKind::Mode],
        }];
        assert_eq!(
            settle(&changed, &["f5".to_string()], 0, 0),
            (VerifyState::Changed, 1)
        );
    }

    #[test]
    fn line_endings_alone_are_not_an_edit() {
        assert_eq!(
            normalize_line_endings(b"a\r\nb\r\n"),
            normalize_line_endings(b"a\nb\n")
        );
        assert_ne!(
            normalize_line_endings(b"a\r\nb"),
            normalize_line_endings(b"a\r\nc")
        );
    }

    /// A reformatted file (extra spaces, tabs, indentation) is named as a
    /// whitespace difference, not counted, and does not turn the verdict
    /// changed. A real difference beside it still does.
    #[test]
    fn whitespace_alone_is_named_but_not_an_edit() {
        assert_eq!(
            normalize_whitespace(b"a  b\t c  \n"),
            normalize_whitespace(b"a b c\n")
        );
        assert_ne!(
            normalize_whitespace(b"a b\n"),
            normalize_whitespace(b"a c\n")
        );
        // A binary file is compared as it is, so two different images never
        // read as a whitespace change.
        assert_ne!(
            normalize_whitespace(b"a\0 b"),
            normalize_whitespace(b"a\0  b")
        );

        let mut changed = vec![FileDifference {
            path: "SKILL.md".into(),
            kinds: vec![DifferenceKind::Content],
        }];
        let files = BTreeMap::from([("SKILL.md".to_string(), local(b"run  it\n", false))]);
        let unchecked =
            resolve_formatting(&mut changed, 5, &files, |_| Some(b"run it\r\n".to_vec()));
        assert!(unchecked.is_empty());
        assert_eq!(changed[0].kinds, [DifferenceKind::Whitespace]);
        assert_eq!(settle(&changed, &unchecked, 0, 0), (VerifyState::Match, 0));

        changed[0].kinds = vec![DifferenceKind::Whitespace, DifferenceKind::Mode];
        assert_eq!(
            settle(&changed, &unchecked, 0, 0),
            (VerifyState::Changed, 1)
        );
    }

    #[test]
    fn a_blob_is_decoded_from_githubs_base64() {
        assert_eq!(decode_base64("aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(decode_base64("aGVs\nbG8="), Some(b"hello".to_vec()));
    }

    #[test]
    fn a_truncated_tree_is_not_a_verdict() {
        let answer: TreeAnswer = serde_json::from_str(
            r#"{"sha":"x","truncated":true,"tree":[{"path":"a","type":"blob","sha":"b","mode":"100644"}]}"#,
        )
        .unwrap();
        assert!(answer.truncated);
        assert_eq!(answer.tree.len(), 1);
    }

    #[test]
    fn the_exit_code_says_what_was_found() {
        assert_eq!(VerifyState::Match.exit_code(), 0);
        assert_eq!(VerifyState::Changed.exit_code(), 1);
        assert_eq!(VerifyState::Unknown.exit_code(), 3);
    }

    #[test]
    fn the_aggregate_is_changed_then_unknown_then_match() {
        assert_eq!(every_exit_code([]), 0);
        assert_eq!(every_exit_code([VerifyState::Match]), 0);
        assert_eq!(
            every_exit_code([VerifyState::Match, VerifyState::Unknown]),
            3
        );
        assert_eq!(
            every_exit_code([VerifyState::Unknown, VerifyState::Changed]),
            1
        );
        assert_eq!(
            every_exit_code([
                VerifyState::Match,
                VerifyState::Unknown,
                VerifyState::Changed
            ]),
            1
        );
    }

    /// The pool changes only the latency: results come back in index order.
    #[test]
    fn the_pool_returns_results_in_index_order() {
        let squares = in_parallel(10, 4, |index| index * index);
        assert_eq!(squares, [0, 1, 4, 9, 16, 25, 36, 49, 64, 81]);
    }

    /// Each index is handed to exactly one worker.
    #[test]
    fn the_pool_runs_every_index_once() {
        let counts: Vec<AtomicUsize> = (0..10).map(|_| AtomicUsize::new(0)).collect();
        in_parallel(10, 4, |index| {
            counts[index].fetch_add(1, Ordering::Relaxed);
        });
        assert!(
            counts
                .iter()
                .all(|count| count.load(Ordering::Relaxed) == 1)
        );
    }

    #[test]
    fn an_empty_pool_returns_nothing() {
        let out: Vec<()> = in_parallel(0, 4, |_| ());
        assert!(out.is_empty());
    }

    #[test]
    fn more_workers_than_work_is_fine() {
        assert_eq!(in_parallel(3, 8, |index| index), [0, 1, 2]);
    }
}
