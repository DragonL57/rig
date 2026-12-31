//! Fake Wayland and X11 clipboards on Linux, so a terminal flow can press Ctrl+V on a real picture.

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// A valid one-pixel red PNG, readable by the server's picture reader.
pub(crate) const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// A valid one-pixel green `BI_BITFIELDS` BMP, as Windows puts a screenshot on the clipboard.
pub(crate) const BMP: &[u8] = &[
    0x42, 0x4d, 0x46, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x42, 0x00, 0x00, 0x00, 0x28, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x20, 0x00, 0x03, 0x00,
    0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0x00, 0x00, 0xff, 0x00, 0x00,
    0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0x00, 0xff,
];

/// `wl-paste` and `xclip` on `PATH` that serve a picture when asked for its target.
pub(crate) struct Clipboard {
    dir: PathBuf,
    /// `PATH` with the fake clipboard tools first, so helper commands still resolve.
    pub(crate) path: String,
}

impl Clipboard {
    pub(crate) fn new() -> Self {
        Self::with_picture("image/png", PNG)
    }

    /// A clipboard offering `target` with `picture`'s bytes.
    pub(crate) fn with_picture(target: &str, picture: &[u8]) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let dir = std::env::temp_dir().join(format!(
            "rig-clipboard-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clip.bin");
        std::fs::write(&file, picture).unwrap();
        let wayland = format!(
            "#!/bin/sh\nif [ \"$1\" = --list-types ]; then printf '{target}\\n'; \\\n\
             elif [ \"$2\" = {target} ]; then cat '{}'; fi\n",
            file.display()
        );
        let xclip = format!(
            "#!/bin/sh\nif [ \"$4\" = TARGETS ]; then printf 'TARGETS\\n{target}\\n'; \\\n\
             elif [ \"$4\" = {target} ]; then cat '{}'; fi\n",
            file.display()
        );
        for (name, script) in [("wl-paste", wayland), ("xclip", xclip)] {
            let tool = dir.join(name);
            std::fs::write(&tool, script).unwrap();
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = format!(
            "{}:{}",
            dir.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        Self { dir, path }
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
