//! Long texts kept for the model to read again (`sed -n`, `rg`) instead of doing the work over: the
//! whole of an output the window left something out of (`shell::output`), and what went out of a
//! conversation that came to its size ([`put`]). Files live in a directory of the user's own under
//! the temporary directory (0700, each file 0600: a text may hold a secret), a day at most, and some
//! hundreds of MiB in all.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use crate::private;

/// How long a file is kept after it was last written.
const KEEP_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// The most a file keeps.
pub(crate) const MOST: u64 = 64 * 1024 * 1024;
/// The most the directory keeps in all; the oldest files go first.
const MOST_IN_ALL: u64 = 512 * 1024 * 1024;

/// Files made by this process, for a name no other takes.
static MADE: AtomicU64 = AtomicU64::new(0);

/// Put `text` at the end of `file`, one [`put`] made, or of a new one where there is none yet: where
/// it is; `None` where it could not be, or the file has grown past what one keeps.
#[must_use]
pub fn put(file: Option<&Path>, text: &str) -> Option<PathBuf> {
    put_under(&std::env::temp_dir(), file, text)
}

fn put_under(root: &Path, file: Option<&Path>, text: &str) -> Option<PathBuf> {
    let (path, mut opened) = match file {
        Some(path) => {
            // One removed meanwhile is not begun again: its lines would be numbered as others'.
            let opened = OpenOptions::new().append(true).open(path).ok()?;
            (opened.metadata().ok()?.len() < MOST).then(|| (path.to_path_buf(), opened))?
        }
        None => made(root)?,
    };
    opened.write_all(text.as_bytes()).ok()?;
    Some(path)
}

/// A new file under `root` (the temporary directory), after the old ones are removed; none when the
/// directory cannot be made, or is not this user's alone.
pub(crate) fn made(root: &Path) -> Option<(PathBuf, File)> {
    let dir = root.join(name());
    if !root.is_dir() || private::folder(&dir).is_err() || !private::mine(&dir) {
        return None;
    }
    prune(&dir);
    (0..100).find_map(|_| {
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("{}-{n}.log", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&path).ok()?;
        Some((path, file))
    })
}

/// The directory's name: this user's, so users sharing a temporary directory never meet (on
/// Windows each has their own).
fn name() -> String {
    #[cfg(unix)]
    return format!("rig-output-{}", private::uid());
    #[cfg(windows)]
    return "rig-output".into();
}

/// Remove what is older than [`KEEP_FOR`], then the oldest while the rest is over
/// [`MOST_IN_ALL`].
fn prune(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    let mut kept: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let held = entry.metadata().ok()?;
            let modified = held.modified().ok()?;
            Some((modified, held.len(), entry.path()))
        })
        .filter(|(_, _, path)| path.extension().is_some_and(|ext| ext == "log"))
        .filter(|(modified, _, path)| {
            let old = now
                .duration_since(*modified)
                .is_ok_and(|age| age > KEEP_FOR);
            !(old && fs::remove_file(path).is_ok())
        })
        .collect();
    kept.sort_unstable_by_key(|(modified, ..)| *modified);
    let mut total: u64 = kept.iter().map(|(_, size, _)| size).sum();
    for (_, size, path) in kept {
        if total <= MOST_IN_ALL {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total -= size;
        }
    }
}

#[cfg(test)]
#[path = "shelf_tests.rs"]
mod tests;
