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

/// `wl-paste` and `xclip` on `PATH` that serve [`PNG`] when asked for picture targets.
pub(crate) struct Clipboard {
    dir: PathBuf,
    /// `PATH` with the fake clipboard tools first, so helper commands still resolve.
    pub(crate) path: String,
}

impl Clipboard {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let dir = std::env::temp_dir().join(format!(
            "rig-clipboard-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let picture = dir.join("clip.png");
        std::fs::write(&picture, PNG).unwrap();
        let wayland = format!(
            "#!/bin/sh\nif [ \"$1\" = --list-types ]; then printf 'image/png\\n'; \\\n\
             elif [ \"$2\" = image/png ]; then cat '{}'; fi\n",
            picture.display()
        );
        let xclip = format!(
            "#!/bin/sh\nif [ \"$4\" = TARGETS ]; then printf 'TARGETS\\nimage/png\\n'; \\\n\
             elif [ \"$4\" = image/png ]; then cat '{}'; fi\n",
            picture.display()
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
