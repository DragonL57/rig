//! A folder that is the person's alone: what rig keeps there (an output that may hold a secret, its
//! log, its keys) no other user of the machine reads. On macOS and Linux its mode says so (0700);
//! on Windows its access list, which what is made in it inherits (`private/windows.rs`).

use std::io;
use std::path::Path;

#[cfg(windows)]
mod windows;

/// Make the folder `path`, and those above it that are missing, the person's alone. One that is
/// there already stays as it is, but on Windows, where a folder starts with the list of the one
/// above it: that one is given its own once.
pub fn folder(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
        .recursive(true)
        .create(path);
    #[cfg(windows)]
    return std::fs::create_dir_all(path).and_then(|()| windows::protect(path));
}

/// Whether `path` is a folder, no link to one, that only this user reaches.
#[cfg(unix)]
pub(crate) fn mine(path: &Path) -> bool {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    std::fs::symlink_metadata(path).is_ok_and(|held| {
        held.is_dir() && held.uid() == uid() && held.permissions().mode() & 0o077 == 0
    })
}

/// Whether `path` is a folder, no link to one: Windows' temporary folder is the person's own
/// already, so nobody else makes one there first, and [`folder`] gave this one its list.
#[cfg(windows)]
pub(crate) fn mine(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|held| held.is_dir())
}

/// This user, as a name in a folder that users share.
#[cfg(unix)]
pub(crate) fn uid() -> u32 {
    // SAFETY: getuid takes nothing, touches nothing and cannot fail.
    unsafe { libc::getuid() }
}

#[cfg(test)]
#[path = "private_tests.rs"]
mod tests;
