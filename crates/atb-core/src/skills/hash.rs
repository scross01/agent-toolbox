//! The folder hash the `skills` installer records as `computedHash`.
//!
//! The installer's own rule, reproduced so a changed folder can be reported: the
//! files it writes, minus a few build artefacts, sorted by the bytes of their
//! `/`-separated relative paths, each fed to SHA-256 as
//! `path NUL length NUL content`. A text file's CRLF line endings are normalised
//! to LF first, so a checkout on Windows hashes the same as one on macOS.
//!
//! This is not a git tree hash: the global lock's `skillFolderHash` is one, and
//! it names a folder in the upstream repository. This hash describes the files
//! on disk here.

use super::frontmatter::hex;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Files the installer never writes for a skill. Shared with the upstream check,
/// so the hash and the tree comparison leave out the same entries.
pub(super) const EXCLUDED_FILES: [&str; 1] = ["metadata.json"];
/// Directories it never writes, and that are never part of a skill's content.
pub(super) const EXCLUDED_DIRS: [&str; 3] = [".git", "__pycache__", "__pypackages__"];

pub(super) fn folder_hash(root: &Path) -> io::Result<String> {
    let root_real = fs::canonicalize(root)?;
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let mut ancestors: HashSet<PathBuf> = HashSet::new();
    collect(root, "", &root_real, &mut ancestors, &mut files)?;

    // Byte order of the UTF-8 path, which is what `Buffer.compare` gives.
    files.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));

    let mut hash = Sha256::new();
    for (path, full) in files {
        let content = read_content(&full)?;
        hash.update(path.as_bytes());
        hash.update([0u8]);
        hash.update(content.len().to_string().as_bytes());
        hash.update([0u8]);
        hash.update(&content);
    }
    Ok(hex(&hash.finalize()))
}

/// Collect the files of one skill folder. A link counts as what it points at,
/// but only inside the folder: a link that leaves it, or that loops, is left
/// out, as the installer leaves it out.
fn collect(
    dir: &Path,
    prefix: &str,
    root_real: &Path,
    ancestors: &mut HashSet<PathBuf>,
    out: &mut Vec<(String, PathBuf)>,
) -> io::Result<()> {
    let dir_real = fs::canonicalize(dir)?;
    if !ancestors.insert(dir_real.clone()) {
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
            let Ok(target) = fs::canonicalize(&full) else {
                continue;
            };
            if target != root_real && !target.starts_with(root_real) {
                continue;
            }
            if target.is_dir() {
                if EXCLUDED_DIRS.contains(&name.as_str()) {
                    continue;
                }
                collect(&full, &format!("{path}/"), root_real, ancestors, out)?;
            } else {
                out.push((path, full));
            }
        } else if meta.is_dir() {
            if EXCLUDED_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect(&full, &format!("{path}/"), root_real, ancestors, out)?;
        } else if meta.is_file() {
            out.push((path, full));
        }
    }

    ancestors.remove(&dir_real);
    Ok(())
}

/// A file as the installer sees it: CRLF normalised for text.
fn read_content(path: &Path) -> io::Result<Vec<u8>> {
    Ok(normalize(fs::read(path)?))
}

/// CRLF becomes LF in a text file, so a Windows checkout hashes like a Unix
/// one. A file with a NUL byte is binary and is hashed as it is.
fn normalize(bytes: Vec<u8>) -> Vec<u8> {
    if bytes.contains(&0) || !bytes.windows(2).any(|pair| pair == b"\r\n") {
        return bytes;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("atb-hash-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch directory");
        dir
    }

    /// The vector a second implementation of the installer's rule produced:
    /// `sha256("SKILL.md" NUL "1" NUL "x")`.
    #[test]
    fn a_folder_hash_matches_the_installers_vector() {
        let dir = scratch("vector");
        fs::write(dir.join("SKILL.md"), "x").unwrap();
        assert_eq!(
            folder_hash(&dir).unwrap(),
            "14ad5f957e52425793e98b49f23cdde27af5f6ccac573b51d58ebdcf6bcb3898"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// Build artefacts, a cache directory and a link that leaves the folder are
    /// not part of what was installed, so they cannot make it look changed.
    #[test]
    fn excluded_entries_do_not_change_the_hash() {
        let dir = scratch("excluded");
        fs::write(dir.join("SKILL.md"), "x").unwrap();
        let before = folder_hash(&dir).unwrap();

        fs::write(dir.join("metadata.json"), "{}").unwrap();
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join(".git/HEAD"), "ref").unwrap();
        fs::create_dir_all(dir.join("__pycache__")).unwrap();
        fs::write(dir.join("__pycache__/a.pyc"), "cache").unwrap();

        let outside = scratch("hash-outside");
        fs::write(outside.join("notes.md"), "elsewhere").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.join("notes.md"), dir.join("notes.md")).unwrap();

        assert_eq!(folder_hash(&dir).unwrap(), before);

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn a_crlf_text_file_hashes_like_its_lf_form() {
        let unix = scratch("lf");
        let windows = scratch("crlf");
        fs::write(unix.join("SKILL.md"), "a\nb\n").unwrap();
        fs::write(windows.join("SKILL.md"), "a\r\nb\r\n").unwrap();
        assert_eq!(folder_hash(&unix).unwrap(), folder_hash(&windows).unwrap());
        let _ = fs::remove_dir_all(&unix);
        let _ = fs::remove_dir_all(&windows);
    }
}
