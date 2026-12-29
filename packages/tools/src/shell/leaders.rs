//! The commands the shell tools have running, each with what ends it and all it started
//! ([`Tree`]), so a process that must end at once (a second Ctrl-C, a hangup) can end them first: a
//! command runs apart from rig's terminal, whose signals never reach it, and may outlive its
//! parent. A command is known by its pid, which stays taken while it is not reaped.

use std::io;
use std::process::{Child, Command};
use std::sync::Mutex;
use std::time::Duration;

use super::os::Tree;

/// How long the end of one command may last when everything is ending.
const WAIT: Duration = Duration::from_millis(300);

static LIVE: Mutex<Vec<(u32, Tree)>> = Mutex::new(Vec::new());

/// A command, listed until this is dropped (after the command is reaped).
#[must_use = "the command is unlisted when this is dropped"]
#[derive(Debug)]
pub struct Tracked(u32);

/// Start `command`, made by [`super::shell()`], [`super::led`] or [`super::scoped`], at the head of
/// all it starts, and list it.
pub fn spawn(command: &mut Command) -> io::Result<(Child, Tracked)> {
    let (child, tree) = Tree::spawn(command)?;
    crate::lock(&LIVE).push((child.id(), tree));
    let tracked = Tracked(child.id());
    Ok((child, tracked))
}

/// What ends `child` and all it started, while it is listed.
pub(super) fn tree(child: &Child) -> Option<Tree> {
    let live = crate::lock(&LIVE);
    (live.iter())
        .find(|(pid, _)| *pid == child.id())
        .map(|(_, tree)| tree.clone())
}

impl Drop for Tracked {
    fn drop(&mut self) {
        let mut live = crate::lock(&LIVE);
        if let Some(at) = live.iter().position(|(pid, _)| *pid == self.0) {
            let (_, tree) = live.swap_remove(at);
            Tree::let_go(&tree);
        }
    }
}

/// End every listed command with everything it started. Not for a signal handler: it locks and
/// lists processes.
pub fn kill_all() {
    let live = crate::lock(&LIVE).clone();
    end(&live);
}

/// End `commands`.
fn end(commands: &[(u32, Tree)]) {
    for (_, tree) in commands {
        tree.end(WAIT);
    }
}

#[cfg(test)]
#[path = "leaders_tests.rs"]
mod tests;
