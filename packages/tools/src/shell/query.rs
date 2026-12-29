//! A command whose output is read as data, with a deadline (R10), killed past it with everything it
//! started as a `bash` command is; nothing of what it prints is rendered or cut for a model. One the
//! app runs for itself (`/diff`'s `git`, the shell `doctor` checks) answers with its stdout once it
//! exited well, its stderr dropped ([`heard`] leaves it); one a program of the model's runs, with
//! both ([`said`]).

use std::fmt;
use std::io;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::os;
use super::process::{self, Ending};

/// What is kept of what a query prints at most: an answer, not a stream.
const MOST: usize = 64 << 20;

/// Why a query gave no answer.
#[derive(Debug)]
pub enum Unanswered {
    /// It could not be started.
    Start(io::Error),
    /// It could not be waited for; it was killed.
    Lost(io::Error),
    /// It ended, not well: how, as a person reads it.
    Ended(String),
    /// Its deadline passed: it was killed, with everything it started.
    Late(Duration),
}

impl fmt::Display for Unanswered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start(error) => write!(f, "did not start: {error}"),
            Self::Lost(error) => write!(f, "could not be waited for: {error}"),
            Self::Ended(how) => f.write_str(how),
            Self::Late(wait) => write!(f, "did not end within {} s", wait.as_secs()),
        }
    }
}

/// What `command` printed on stdout, once it exited with 0 within `wait`. `command` is as
/// [`super::shell`] makes it, the leader of a session of its own, so the kill at the deadline
/// reaches everything it started.
pub fn query(mut command: Command, wait: Duration) -> Result<Vec<u8>, Unanswered> {
    command.stderr(Stdio::null());
    run(command, None, (wait, &|| false), Past::Cut)
}

/// [`query`], its stderr left where `command` has it, the person's unless set: `rig --update`'s
/// installer, which says there why it failed.
pub fn heard(command: Command, wait: Duration) -> Result<Vec<u8>, Unanswered> {
    run(command, None, (wait, &|| false), Past::Cut)
}

/// What a query does with what it prints past [`MOST`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Past {
    /// Kept up to it, the rest read and dropped: a `git` the app shows.
    Cut,
    /// No answer: a plugin's handler whose output is past the client's limit failed (Agent
    /// Plugins §7.3.2-3), whatever its first part says.
    Fails,
}

/// [`query`], with `input` written to its stdin, which is then closed, and stopped with all it
/// started once `stop` says so: a program of a plugin's, [`led`] (ARCHITECTURE.md G6). The input
/// is written on a thread of its own, so a command that prints before it reads all of it never
/// waits on rig; the thread is joined once the command ends (R8).
pub fn fed(
    mut command: Command,
    input: Option<&[u8]>,
    wait: Duration,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Unanswered> {
    command.stderr(Stdio::null());
    run(command, input, (wait, stop), Past::Fails)
}

/// A command's end, and what it printed on each stream, up to [`MOST`].
pub(super) struct Said {
    pub(super) ending: Ending,
    pub(super) out: Vec<u8>,
    pub(super) err: Vec<u8>,
    /// Why this may not be all it printed.
    missing: Option<Missing>,
}

/// Why what was read of a command may not be all it printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Missing {
    /// More than [`MOST`] came.
    Past,
    /// A process it left still holds the stream.
    Held,
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Past => write!(f, "printed more than {} MiB", MOST >> 20),
            Self::Held => f.write_str("left a process that still holds its output"),
        }
    }
}

impl Said {
    /// Whether what it printed until it ended is all here; what it left behind may print more.
    pub(super) fn within_bounds(&self) -> Result<(), String> {
        match self.missing {
            Some(past @ Missing::Past) => Err(past.to_string()),
            Some(Missing::Held) | None => Ok(()),
        }
    }
}

/// `command` run to its end with `input` on its stdin, what it printed on each stream kept: a
/// command a program of the model's runs, whose output it reads as data.
pub(super) fn said(
    mut command: Command,
    input: Option<&[u8]>,
    bounds: (Duration, &dyn Fn() -> bool),
) -> Result<Said, Unanswered> {
    let (reader, writer) = io::pipe().map_err(Unanswered::Start)?;
    command.stderr(writer);
    let errors = Printed::read(reader);
    let mut said = exchange(command, input, bounds)?;
    // What it left behind may hold the stream: what it printed until now is what there is.
    let _ = errors.ended.recv_timeout(process::DRAIN_GRACE);
    said.err = errors.taken();
    if errors.over.load(Ordering::SeqCst) {
        said.missing = Some(Missing::Past);
    }
    Ok(said)
}

/// What a command prints on one stream, kept as it comes, [`MOST`] of it: what an exit left to a
/// background process is what was read. The rest is read and dropped: a pipe closed under the
/// command would kill it.
struct Printed {
    kept: Arc<Mutex<Vec<u8>>>,
    over: Arc<AtomicBool>,
    ended: Receiver<()>,
}

impl Printed {
    fn read(pipe: io::PipeReader) -> Self {
        let kept = Arc::new(Mutex::new(vec![]));
        let over = Arc::new(AtomicBool::new(false));
        let (to, past) = (Arc::clone(&kept), Arc::clone(&over));
        let ended = process::pump(pipe, "rig-query", move |bytes| {
            let mut kept = crate::lock(&to);
            let room = MOST.saturating_sub(kept.len());
            if bytes.len() > room {
                past.store(true, Ordering::SeqCst);
            }
            kept.extend(bytes.get(..bytes.len().min(room)).unwrap_or_default());
        });
        Self { kept, over, ended }
    }

    fn taken(&self) -> Vec<u8> {
        std::mem::take(&mut *crate::lock(&self.kept))
    }
}

fn run(
    command: Command,
    input: Option<&[u8]>,
    (wait, stop): (Duration, &dyn Fn() -> bool),
    past: Past,
) -> Result<Vec<u8>, Unanswered> {
    let said = exchange(command, input, (wait, stop))?;
    Err(match (said.ending, said.missing) {
        // A plugin's handler (G6): what was read may not be all of its output, so there is no
        // answer. What it left behind is not signalled here: its leader is reaped, so its pid may
        // already be another process's.
        (Ending::Exit(0), Some(why)) if past == Past::Fails => Unanswered::Ended(why.to_string()),
        (Ending::Exit(0), _) => return Ok(said.out),
        (Ending::Exit(code), _) => Unanswered::Ended(format!("exited {code}")),
        (Ending::Signal(signal), _) => Unanswered::Ended(format!("was killed by signal {signal}")),
        (Ending::TimedOut { .. }, _) => Unanswered::Late(wait),
        (Ending::Stopped { .. }, _) => Unanswered::Ended("was stopped".into()),
    })
}

fn exchange(
    mut command: Command,
    input: Option<&[u8]>,
    (wait, stop): (Duration, &dyn Fn() -> bool),
) -> Result<Said, Unanswered> {
    let (reader, writer) = io::pipe().map_err(Unanswered::Start)?;
    let stdin = match input {
        Some(_) => Stdio::piped(),
        None => Stdio::null(),
    };
    command.stdin(stdin).stdout(writer);
    // Listed until it is reaped, for a quit that cannot wait for it (`leaders`).
    let (mut child, _listed) = super::leaders::spawn(&mut command).map_err(Unanswered::Start)?;
    let done = Arc::new(AtomicBool::new(false));
    let writer = match (input, child.stdin.take()) {
        (Some(input), Some(stdin)) => {
            let (input, ended) = (input.to_vec(), Arc::clone(&done));
            let writing = std::thread::Builder::new().name("rig-query-input".into());
            // With no thread, the pipe goes with the closure: the command reads an empty input.
            writing.spawn(move || os::feed(stdin, &input, &ended)).ok()
        }
        (Some(_) | None, _) => None,
    };
    // The command holds the pipe's writing end now: ours goes, so its end is the output's end.
    drop(command);
    let started = Instant::now();
    let printed = Printed::read(reader);
    let bounds = (started + wait, stop);
    let watched = process::watch(&mut child, bounds, started, &printed.ended);
    // The command ended: what still holds its stdin without reading it is not written to.
    done.store(true, Ordering::SeqCst);
    if let Some(writer) = writer {
        // On Windows a write waits on whatever holds the other end: what the command left goes with
        // it (G6), so the thread is never held.
        #[cfg(windows)]
        if let Some(left) = super::leaders::tree(&child) {
            left.end(process::DRAIN_GRACE);
        }
        let _ = writer.join();
    }
    let (ending, _, closed) = watched.map_err(Unanswered::Lost)?;
    // What a background process it started still holds is not waited for past a grace.
    let drained = closed || printed.ended.recv_timeout(process::DRAIN_GRACE).is_ok();
    let missing = match (drained, printed.over.load(Ordering::SeqCst)) {
        (_, true) => Some(Missing::Past),
        (false, false) => Some(Missing::Held),
        (true, false) => None,
    };
    Ok(Said {
        ending,
        out: printed.taken(),
        err: vec![],
        missing,
    })
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
