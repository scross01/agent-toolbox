//! One skill folder's size, counted with the hash walk's rules.

use super::hash::{EXCLUDED_DIRS, EXCLUDED_FILES};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The bytes in a skill folder, with the same walk the folder hash uses:
/// excluded names are skipped, a link counts only when it stays inside the
/// root, and a loop is visited once. A link to a file counts as its target's
/// length, so the number matches what a copy of the folder would hold.
pub(super) fn folder_size(root: &Path) -> io::Result<u64> {
    let root_real = fs::canonicalize(root)?;
    let mut ancestors = HashSet::new();
    let mut total = 0;
    collect(root, &root_real, &mut ancestors, &mut total)?;
    Ok(total)
}

fn collect(
    dir: &Path,
    root_real: &Path,
    ancestors: &mut HashSet<PathBuf>,
    total: &mut u64,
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
                collect(&full, root_real, ancestors, total)?;
            } else {
                *total += fs::metadata(&full)?.len();
            }
        } else if meta.is_dir() {
            if EXCLUDED_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect(&full, root_real, ancestors, total)?;
        } else if meta.is_file() {
            *total += meta.len();
        }
    }

    ancestors.remove(&dir_real);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_sums_its_files_and_skips_excluded_ones() {
        let dir = std::env::temp_dir().join(format!("atb-size-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("nested")).unwrap();
        fs::write(dir.join("five"), "12345").unwrap();
        fs::write(dir.join("nested/three"), "abc").unwrap();
        fs::write(dir.join("metadata.json"), "not counted").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("five"), dir.join("link")).unwrap();

        let size = folder_size(&dir).unwrap();
        #[cfg(unix)]
        assert_eq!(size, 5 + 3 + 5, "the in-root link counts as its target");
        #[cfg(not(unix))]
        assert_eq!(size, 5 + 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_link_that_leaves_the_root_is_not_followed() {
        let dir = std::env::temp_dir().join(format!("atb-size-out-{}", std::process::id()));
        let outside = std::env::temp_dir().join(format!("atb-size-outside-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(dir.join("kept"), "ab").unwrap();
        fs::write(outside.join("hidden"), "1234567").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.join("hidden"), dir.join("escape")).unwrap();

        assert_eq!(folder_size(&dir).unwrap(), 2);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }
}
