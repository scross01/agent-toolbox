//! Atomic file replacement and private-file writes.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::Ordering;

use super::{restrict, TEMP_COUNTER};

/// Replace `path` with `text` as a private file: `0600` on unix whether or not
/// it existed, and no backup or journal entry. For the one credential the user
/// chooses to keep (the Agents View token): a settings write would copy it into
/// both, and those are never a place for a secret.
pub(crate) fn replace_private(path: &Path, text: &str) -> io::Result<()> {
    // The mode is set before the rename, not after: a pre-existing 0644 file
    // must never be world-readable for the moment between the two.
    atomic_write_as(path, text, Some(0o600))
}

/// Write beside the target, then rename over it. A symlink is refused rather
/// than followed: renaming over it would replace the user's link with a regular
/// file, and writing through it would edit a file the plan never named.
pub(super) fn atomic_write(target: &Path, content: &str) -> io::Result<()> {
    atomic_write_as(target, content, target_mode(target))
}

fn atomic_write_as(target: &Path, content: &str, mode: Option<u32>) -> io::Result<()> {
    if fs::symlink_metadata(target).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is a symlink; resolve it and target the real file",
                target.display()
            ),
        ));
    }
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let name = target
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    // The temp file is created with the umask, and the rename would carry that
    // mode onto the target: a private config would become readable by others.
    let tmp = parent.join(format!(
        ".{name}.{}-{}.atb-tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    // Create the temporary file private, before any configuration bytes land
    // in it. The umask is not trusted to hide credentials, even briefly.
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&tmp)?;
    file.write_all(content.as_bytes())?;
    drop(file);
    if let Some(mode) = mode {
        if let Err(error) = restrict(&tmp, mode) {
            let _ = fs::remove_file(&tmp);
            return Err(error);
        }
    }
    match fs::rename(&tmp, target) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&tmp);
            Err(error)
        }
    }
}

/// The mode a replaced file must keep. A new file holds credentials as often as
/// an old one, so it starts private.
#[cfg(unix)]
fn target_mode(target: &Path) -> Option<u32> {
    match fs::symlink_metadata(target) {
        Ok(meta) => Some(meta.permissions().mode() & 0o777),
        Err(_) => Some(0o600),
    }
}

#[cfg(not(unix))]
fn target_mode(_target: &Path) -> Option<u32> {
    None
}
