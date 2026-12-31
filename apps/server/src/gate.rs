//! The app's answer to a tool's effect (A1, K5): one mode, no approval prompts. A command stays
//! in its sandbox by default, and a command that opted into the network runs outside it (B3, B6).
//! Once the person stops the task, nothing more runs.

use std::sync::Mutex;

use contracts::gate::{Effect, Gate, Needs, Verdict};

/// Refuses everything once the person stopped the task: nothing more runs after Ctrl-C.
pub(crate) struct Stoppable<'a> {
    pub inner: &'a dyn Gate,
    pub stopped: &'a (dyn Fn() -> bool + Sync),
}

pub(crate) const STOPPED: &str = "the person stopped the task";

/// Hold `person`'s attention for one `ask` question (K3), from the main session or from any agent
/// working beside it, on the lock of the person the run has (`Shared::asking`).
pub(crate) fn one_question(person: &Mutex<()>) -> std::sync::MutexGuard<'_, ()> {
    crate::sync::lock(person)
}

impl Gate for Stoppable<'_> {
    fn check(&self, effect: Effect) -> Verdict {
        if (self.stopped)() {
            return Verdict::Deny(STOPPED.into());
        }
        self.inner.check(effect)
    }

    fn settled(&self, effect: Effect) -> Option<Verdict> {
        Some(self.check(effect))
    }
}

/// The single answer to an effect: a confined command stays in its sandbox, and a command that
/// asked for the network runs outside it (B3, B6, K5).
pub(crate) struct Allow;

impl Gate for Allow {
    fn check(&self, effect: Effect) -> Verdict {
        match effect.needs {
            Needs::Sandbox => Verdict::Workspace,
            Needs::Open | Needs::ReadOnlyNetwork => Verdict::Allow,
        }
    }

    fn settled(&self, effect: Effect) -> Option<Verdict> {
        Some(self.check(effect))
    }
}
