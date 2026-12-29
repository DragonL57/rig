//! The hooks that never started: a guard that does not run refuses nothing, and the call goes on
//! as if it had agreed, so the person is told, once in a session for each.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;

use ::plugins::{Handler, Plugin, Program};

use crate::printable::one_line;
use crate::sync::lock;

#[derive(Default)]
pub(super) struct Unstarted(Mutex<Lines>);

#[derive(Default)]
struct Lines {
    /// Each hook that did not start, by its session.
    seen: HashSet<(String, String)>,
    /// What is yet to be told, by its session.
    waiting: Vec<(String, String)>,
}

impl Unstarted {
    /// `handler` of `plugin` did not start in `session`, and `why`.
    pub(super) fn add(&self, session: &str, (plugin, handler): (&Plugin, &Handler), why: &str) {
        let program = match &handler.program {
            Program::Bare(name) => name.clone(),
            Program::At(path) => beside(path, &plugin.root),
        };
        let hook = one_line(&format!("plugin {}: its hook {program}", plugin.name));
        let mut lines = lock(&self.0);
        if lines.seen.insert((session.to_string(), hook.clone())) {
            let why = one_line(why);
            let line = format!("rig: {hook} did not start ({why}): rig goes on without it\n");
            lines.waiting.push((session.to_string(), line));
        }
    }

    /// The lines for `session` not yet told.
    pub(super) fn take(&self, session: &str) -> Option<String> {
        let mut lines = lock(&self.0);
        let mut said = String::new();
        lines.waiting.retain(|(of, line)| {
            let ours = of == session;
            if ours {
                said.push_str(line);
            }
            !ours
        });
        (!said.is_empty()).then_some(said)
    }
}

/// `path` as the plugin's `hooks.json` wrote it, where it is inside the plugin.
fn beside(path: &Path, root: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(inside) => format!("./{}", tools::workspace::written(inside)),
        Err(_outside) => tools::workspace::written(path),
    }
}
