//! The gallery: rig's screens drawn as pictures, to look at them all at once. A tool, not a
//! check: each scene is a flow of the real binary at a pseudo-terminal with a scripted model
//! (as `tui`'s are), that takes a picture where a person would look, into
//! `target/rig-gallery/<scene>/<nn>-<name>.svg`, with `index.html` listing them all.
//!
//! ```sh
//! scripts/gallery            # every scene, then the page's path
//! scripts/gallery agents     # the scenes whose name holds `agents`
//! ```
//!
//! A scene fails only when a screen it waits for never comes. Nothing reaches a network or
//! spends anything, so the pictures are the same from one run to the next, but for the clocks.

use std::time::Duration;

use crate::common::shot;
use crate::common::term::Term;

mod agents;
mod attach;
mod human;
mod jobs;
mod plugins;
mod session;
mod split;
mod typing;
mod working;

/// How long a scene waits for what the screen should show.
const LONG: Duration = Duration::from_secs(30);

/// A scene's pictures, numbered as they are taken.
struct Scene {
    name: &'static str,
    taken: usize,
}

impl Scene {
    /// A scene named `name`, its folder emptied of an earlier run's pictures.
    fn new(name: &'static str) -> Self {
        let folder = shot::folder().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self { name, taken: 0 }
    }

    /// The screen of `term` now, as picture `name` (and as text beside it, to search).
    #[expect(
        clippy::disallowed_methods,
        reason = "a pause for the frame to settle: a picture taken mid-draw shows half a screen"
    )]
    fn shot(&mut self, term: &Term, name: &str) {
        std::thread::sleep(Duration::from_millis(150));
        self.taken += 1;
        let path = (shot::folder().join(self.name)).join(format!("{:02}-{name}", self.taken));
        std::fs::write(path.with_extension("svg"), term.svg()).unwrap();
        std::fs::write(path.with_extension("txt"), term.screen()).unwrap();
    }
}

/// Wait out the moment a question ignores keys as it comes up (the interface's `SETTLE`): a
/// scripted person is faster than a real one.
#[expect(
    clippy::disallowed_methods,
    reason = "the interface ignores keys for this long"
)]
fn settle() {
    std::thread::sleep(Duration::from_millis(350));
}

impl Drop for Scene {
    fn drop(&mut self) {
        shot::index(&shot::folder());
    }
}

/// A command that runs until the file `name` exists in the workspace (at most 20 s).
fn until_file(name: &str) -> String {
    format!("for i in $(seq 400); do [ -e {name} ] && break; sleep 0.05; done")
}
