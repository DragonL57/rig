//! What the session spent in all: the saved session's steps to begin with, then each model turn
//! (its agents' too). The interface is told the whole of it each time it grows.

use contracts::history::{Session, Spent};

use super::Output;
use crate::sync::lock;

/// The main agent's last request size and the model's window, read together.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Context {
    pub(super) used: u64,
    pub(super) window: u64,
    pub(super) ceiling: u64,
}

impl Output {
    /// Begin from what `session`'s tasks spent before: a resumed session shows its whole spend.
    pub(crate) fn spent_before(&self, session: &Session) {
        let steps = session.turns.iter().flat_map(|turn| &turn.steps);
        let before = steps.fold(Spent::default(), |all, step| add(all, step.spent));
        let used = session
            .turns
            .iter()
            .flat_map(|turn| &turn.steps)
            .rfind(|step| step.what == "model" && step.agent.is_empty())
            .map_or(0, |step| step.spent.input_tokens + step.spent.output_tokens);
        lock(&self.context).used = used;
        *lock(&self.total) = before;
        if !before.is_empty() {
            self.tell_total(before);
        }
    }

    /// The model's context window in tokens (`0` when unknown), refreshed when `/model` changes.
    pub(crate) fn set_context_window(&self, window: u64) {
        lock(&self.context).window = window;
    }

    /// Rig's auto-compaction ceiling in tokens, for the near-compaction warning.
    pub(crate) fn set_context_ceiling(&self, ceiling: u64) {
        lock(&self.context).ceiling = ceiling;
    }

    /// The tokens the main agent's last request held, for the interface's live fill.
    pub(crate) fn set_context_used(&self, used: u64) {
        lock(&self.context).used = used;
    }

    /// What the session spent in all so far.
    pub(crate) fn total(&self) -> Spent {
        *lock(&self.total)
    }

    /// `spent` more, told to the interface.
    pub(crate) fn spend(&self, spent: Spent) {
        let total = {
            let mut total = lock(&self.total);
            *total = add(*total, spent);
            *total
        };
        self.tell_total(total);
    }

    fn tell_total(&self, total: Spent) {
        if let Some(ui) = &self.ui {
            let context = *lock(&self.context);
            ui.send(protocol::Event::Total(protocol::Total {
                input_tokens: total.input_tokens,
                cached_tokens: total.cached_tokens,
                output_tokens: total.output_tokens,
                cost: total.cost,
                context_used: context.used,
                context_window: context.window,
                context_ceiling: context.ceiling,
            }));
        }
    }
}

/// The tokens and the money of both: how fast they went is a model's, not the session's.
fn add(all: Spent, more: Spent) -> Spent {
    Spent {
        input_tokens: all.input_tokens + more.input_tokens,
        cached_tokens: all.cached_tokens + more.cached_tokens,
        written_tokens: all.written_tokens + more.written_tokens,
        output_tokens: all.output_tokens + more.output_tokens,
        cost: all.cost + more.cost,
        ..all
    }
}

#[cfg(test)]
#[path = "spent_tests.rs"]
mod tests;
