//! The context block gathered where an agent is built, not where a session is set up. Gathering
//! it asks git about the repository, tens of milliseconds in a small tree and seconds in a large
//! one, and a session's prompt was drawn only after it (a start of 64 ms against 26). A lane
//! tells the interface it started first; its thread then reads the context, gathered once for
//! every lane and agent that shares it.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use agent::context::Context;
use contracts::history::Session;

use super::Gathered;

type Gather = Box<dyn FnOnce() -> Gathered + Send>;

/// A context gathered the first time it is read.
#[derive(Clone)]
pub(crate) struct Late(Arc<LazyLock<Gathered, Gather>>);

impl Late {
    /// What `gather` returns, asked when the context is first read.
    pub(crate) fn new(gather: impl FnOnce() -> Gathered + Send + 'static) -> Self {
        Self(Arc::new(LazyLock::new(Box::new(gather))))
    }

    /// A context already gathered, as a test gives one.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn said(now: String) -> Self {
        Self::new(move || Gathered {
            lasting: String::new(),
            plain: String::new(),
            now,
            left_out: None,
        })
    }

    /// The context: gathered now if no one read it yet (another reader waits for the same one).
    pub(crate) fn get(&self) -> Context<'_> {
        Context {
            lasting: &self.0.lasting,
            now: &self.0.now,
        }
    }

    /// The same for a lean conversation ([`Gathered::plain`]).
    pub(crate) fn plain(&self) -> Context<'_> {
        Context {
            lasting: &self.0.plain,
            now: &self.0.now,
        }
    }

    /// What was left out of it, as the person is told it: gathered as [`Late::get`] does.
    pub(crate) fn left_out(&self) -> Option<&str> {
        self.0.left_out.as_deref()
    }

    /// This context going on from `session` ([`super::resumed`]): itself for a session that has
    /// done nothing.
    pub(crate) fn resumed(&self, session: &Session, root: &Path) -> Self {
        if session.turns.is_empty() {
            return self.clone();
        }
        let (fresh, session, root) = (self.clone(), session.clone(), root.to_path_buf());
        Self::new(move || Gathered {
            lasting: fresh.get().lasting.to_string(),
            plain: fresh.plain().lasting.to_string(),
            now: super::resumed(fresh.get().now, &session, &root),
            left_out: fresh.left_out().map(str::to_string),
        })
    }
}

#[cfg(test)]
#[path = "late_tests.rs"]
mod tests;
