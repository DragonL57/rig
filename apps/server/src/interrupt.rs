//! The person stopping a task: Ctrl-C (SIGINT), SIGTERM or SIGHUP (the terminal gone) during it, or
//! Windows' console events for the same.
//! The task ends the way the time limit ends it: the command running is killed with everything it
//! started (commands run in their own session, so the terminal's signal never reaches them); the
//! gate approves nothing more, and the task ends at its next model turn as `interrupted` (exit
//! 130), with its `run.completed` event and its session saved. A second signal, or one while no
//! task runs (at the prompt line), quits at once. A signal stops every session's task; the
//! interface's keys stop one session's, by its id.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use crate::sync::{Kept, Named};

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

// How each system says so, and how the process ends at once there.
#[cfg(unix)]
use self::unix as os;
#[cfg(windows)]
use self::windows as os;

/// What the signal handler stops: every task running, in every session. Only atomics, so a signal
/// handler may use it.
pub(crate) struct Process {
    /// Raised by each stop: a task that began before it is stopped.
    generation: AtomicU64,
    /// How many tasks run.
    busy: AtomicUsize,
    /// Stopped while tasks ran: the next stop quits, until none runs.
    pending: AtomicBool,
}

/// The process's own: what its signal handler stops.
pub(crate) static PROCESS: Process = Process::new();

impl Process {
    const fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
            busy: AtomicUsize::new(0),
            pending: AtomicBool::new(false),
        }
    }

    /// Stop every task running. Returns whether to quit instead: none runs, or they were
    /// stopped already.
    pub(crate) fn stop(&self) -> bool {
        if self.busy.load(Ordering::SeqCst) == 0 {
            return true;
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.pending.swap(true, Ordering::SeqCst)
    }

    /// Whether the tasks running were stopped.
    pub(crate) fn stopping(&self) -> bool {
        self.pending.load(Ordering::SeqCst)
    }
}

/// One session's task: whether it runs, and whether it was stopped, by itself or by the process.
pub(crate) struct Interrupt {
    process: &'static Process,
    busy: AtomicBool,
    stopped: AtomicBool,
    /// The process's generation when the task began.
    began: AtomicU64,
}

impl Interrupt {
    /// A session's, stopped by the process's signals too.
    pub(crate) fn new() -> Self {
        Self::of(&PROCESS)
    }

    fn of(process: &'static Process) -> Self {
        Self {
            process,
            busy: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            began: AtomicU64::new(process.generation.load(Ordering::SeqCst)),
        }
    }

    /// A task starts: nothing has stopped it yet, not even a stop of the process before it.
    pub(crate) fn begin(&self) {
        self.stopped.store(false, Ordering::SeqCst);
        let now = self.process.generation.load(Ordering::SeqCst);
        self.began.store(now, Ordering::SeqCst);
        if !self.busy.swap(true, Ordering::SeqCst) {
            self.process.busy.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// The task ended.
    pub(crate) fn end(&self) {
        if self.busy.swap(false, Ordering::SeqCst)
            && self.process.busy.fetch_sub(1, Ordering::SeqCst) == 1
        {
            self.process.pending.store(false, Ordering::SeqCst);
        }
    }

    /// Whether the task was stopped: by the person, or by a stop of the process since it began.
    pub(crate) fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
            || self.began.load(Ordering::SeqCst) != self.process.generation.load(Ordering::SeqCst)
    }

    /// Stop the task. Returns whether to quit instead: no task runs, or it was stopped already.
    pub(crate) fn stop(&self) -> bool {
        !self.busy.load(Ordering::SeqCst) || self.stopped.swap(true, Ordering::SeqCst)
    }
}

impl Drop for Interrupt {
    fn drop(&mut self) {
        self.end();
    }
}

type Stop = Arc<dyn Fn() -> bool + Send + Sync>;

/// The sessions', agents' and jobs' stops by id, for the person's keys in the interface. Never
/// used by the signal handler.
static STOPS: Named<Stop> = Named::new();

/// A stop known by its id until this is dropped, when what it stops has ended: a stale id then
/// stops nothing.
pub(crate) type Known = Kept<Stop>;

/// Know `stop` as the stop of session `id`: it returns whether to quit instead.
pub(crate) fn register(id: &str, stop: impl Fn() -> bool + Send + Sync + 'static) -> Known {
    STOPS.keep(id, Arc::new(stop))
}

/// Know `flag` as the stop of agent or job `id`: a stop never quits for it.
pub(crate) fn register_flag(id: &str, flag: Arc<AtomicBool>) -> Known {
    register(id, move || {
        flag.store(true, Ordering::SeqCst);
        false
    })
}

/// What job `id` of lane `lane` is known by: each lane's jobs are numbered from one.
pub(crate) fn job_key(lane: &str, id: &str) -> String {
    format!("{lane}{JOB}{id}")
}

/// What sets a job's key apart: no session's or agent's id has it.
const JOB: char = '/';

/// Stop session `id`'s task: whether to quit instead (it was stopped already); an unknown one
/// is left alone.
pub(crate) fn stop(id: &str) -> bool {
    let quit = STOPS.find(id).is_some_and(|stop| stop());
    // A question the task waits on withdraws now, not at its next look.
    crate::server::ui::ring();
    quit
}

/// What the quitting thread does last, before the process ends: the binary's, which gives the
/// terminal back (a signal at the prompt quits through that thread, never past the interface).
static ON_QUIT: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// `last` is done by the quitting thread once every command is killed, before the process ends.
/// The first one set stays.
pub fn on_quit(last: fn()) {
    let _ = ON_QUIT.set(last);
}

/// Every command and monitor started is killed (they outlive the process otherwise), then what the
/// binary does last.
fn last() {
    tools::shell::kill_all();
    if let Some(last) = ON_QUIT.get() {
        last();
    }
}

/// Quit now, as a second Ctrl-C does, with [`last`] done first; it may be called from a signal
/// handler.
pub fn quit_now() -> ! {
    os::quit_now()
}

/// Told of Ctrl-C, a request to end and the terminal's going, for the rest of the process.
pub(crate) fn install() {
    os::install();
}

/// What the person is told when a signal stops the task.
const NOTE: &[u8] = b"\nrig: stopping the task (Ctrl-C again quits now)\n";

#[cfg(test)]
#[path = "interrupt_tests.rs"]
mod tests;
