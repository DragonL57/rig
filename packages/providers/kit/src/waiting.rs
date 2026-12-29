//! How long an answer is waited for: until its deadline, or until whoever asked no longer wants
//! it (the person stopped the task). A request in flight is then ended under its reader, and a
//! pause between two attempts is cut short: a reply takes minutes, and a stop that waits for its
//! end is none.

use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

/// How often it is asked whether the answer is still wanted: a stop is a flag, a signal's too,
/// with no event to wait on.
pub(crate) const LOOK: Duration = Duration::from_millis(50);

/// Whoever is told why a request waits, and how long, before it is asked again.
type Pausing<'a> = &'a dyn Fn(&str, Duration);

/// What ends the wait for an answer.
#[derive(Clone, Copy)]
pub struct Wait<'a> {
    /// The latest moment an answer is of use; `None`: the client's own limit.
    pub until: Option<Instant>,
    /// Whether nobody wants the answer any more; `None`: it is wanted to its end.
    pub unwanted: Option<&'a (dyn Fn() -> bool + Sync)>,
    /// Told of each pause before another attempt, and what it is for: a person who waits minutes
    /// is owed why.
    pub pausing: Option<Pausing<'a>>,
}

impl Wait<'_> {
    /// Until `until` alone.
    #[must_use]
    pub const fn until(until: Option<Instant>) -> Self {
        Self {
            until,
            unwanted: None,
            pausing: None,
        }
    }

    /// Whether nobody wants the answer any more.
    #[must_use]
    pub fn over(&self) -> bool {
        self.unwanted.is_some_and(|unwanted| unwanted())
    }

    /// Wait `pause` before another attempt, as `why` asks for; whether there is to be one: not past
    /// the deadline, nor once nobody wants the answer.
    #[expect(
        clippy::disallowed_methods,
        reason = "a backoff between attempts, cut short when nobody wants the answer"
    )]
    pub(crate) fn pause(&self, pause: Duration, why: &dyn std::fmt::Display) -> bool {
        let end = Instant::now() + pause;
        if self.until.is_some_and(|until| end >= until) {
            return false;
        }
        if let Some(pausing) = self.pausing.filter(|_| !self.over()) {
            pausing(&why.to_string(), pause);
        }
        while !self.over() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            thread::sleep(left.min(LOOK));
        }
        false
    }

    /// `ask`, a request on `agent`, which is shut down under it once nobody wants the answer;
    /// whether it was.
    pub(crate) fn watched<T>(&self, agent: &ureq::Agent, ask: impl FnOnce() -> T) -> (T, bool) {
        let Some(unwanted) = self.unwanted else {
            return (ask(), false);
        };
        let (answered, waiting) = sync_channel::<()>(1);
        thread::scope(|scope| {
            let watch = thread::Builder::new().name("rig-wanted".into());
            let watch = watch.spawn_scoped(scope, move || {
                while waiting.recv_timeout(LOOK) == Err(RecvTimeoutError::Timeout) {
                    if unwanted() {
                        // A clone is the same agent: a shutdown takes one.
                        agent.clone().shutdown();
                        return true;
                    }
                }
                false
            });
            let answer = ask();
            // The watch ends with the answer (or as this unwinds). With no thread for one, the
            // answer was waited for to its end.
            drop(answered);
            let ended = watch.is_ok_and(|watch| watch.join().unwrap_or(true));
            (answer, ended)
        })
    }
}
