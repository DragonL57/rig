//! A reply's words as the model writes them, for the interface to draw while it writes
//! (`Event::Writing`): each piece the provider hands on, a request that waits to be asked again or
//! is, and the reply's end once its turn is counted, so the `Answer` that follows names the words
//! already shown. Only a run shown in an interface sends them: the trace, stdout and `--json` keep
//! the answer whole, as their contract has it (K6).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use contracts::pace::Pace;
use protocol::{Event, Writing};

/// Whether the reply of the turn running has sent words, or how far it is.
#[derive(Default)]
pub(crate) struct Written(AtomicBool);

impl Written {
    /// More of the reply's words, sent where `send` sends.
    pub(crate) fn more(&self, text: &str, send: impl Fn(Event)) {
        self.0.store(true, Ordering::Relaxed);
        send(Event::Writing(Writing::More(text.to_string())));
    }

    /// More of what the model says of its reasoning, sent where `send` sends.
    pub(crate) fn thought(&self, text: &str, send: impl Fn(Event)) {
        self.0.store(true, Ordering::Relaxed);
        send(Event::Writing(Writing::Thought(text.to_string())));
    }

    /// How far the reply is, sent where `send` sends.
    pub(crate) fn pace(&self, pace: Pace, send: impl Fn(Event)) {
        self.0.store(true, Ordering::Relaxed);
        send(Event::Writing(Writing::Pace(crate::server::wire::pace(
            pace,
        ))));
    }

    /// The model sums up the conversation: until the reply is over, it is not the task's.
    pub(crate) fn summing_up(&self, send: impl Fn(Event)) {
        self.0.store(true, Ordering::Relaxed);
        send(Event::Writing(Writing::SummingUp));
    }

    /// The request is asked again: the words it sent are void.
    pub(crate) fn again(&self, send: impl Fn(Event)) {
        if self.0.swap(false, Ordering::Relaxed) {
            send(Event::Writing(Writing::Again));
        }
    }

    /// The request waits `pause` before it is asked again, because of `why`.
    pub(crate) fn waits(why: &str, pause: Duration, send: impl Fn(Event)) {
        send(Event::Writing(Writing::Waits {
            why: why.to_string(),
            millis: u64::try_from(pause.as_millis()).unwrap_or(u64::MAX),
        }));
    }

    /// The turn ended: its reply, when it sent words, is over.
    pub(crate) fn over(&self, send: impl Fn(Event)) {
        if self.0.swap(false, Ordering::Relaxed) {
            send(Event::Writing(Writing::Over));
        }
    }
}
