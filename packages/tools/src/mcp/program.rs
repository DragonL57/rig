//! A program of the model's, run in the engine (`engine`): what it asks for done here, many calls at
//! once, each with its hooks and its gate as a call of the model's own is (A1, G5), and the types of
//! what servers gave remembered (`known`).

mod ahead;
mod calls;
mod data;
mod report;
mod told;

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::ChildStdout;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use contracts::tool::{ToolError, ToolOutput};
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) use self::ahead::Ahead;
use self::ahead::{Noted, Slot};
use self::report::{End, Made};
pub(super) use self::told::Places;
use self::told::Told;
use super::Failure;
use super::peer::CHECK_STOP;
use super::process::Pipe;
use super::tool::Mcp;

/// The calls made at once, the rest waiting their turn.
const AT_ONCE: usize = 32;
/// The most calls a program makes: a loop that does not end is stopped by it.
const CALLS: usize = 2_000;
/// How long a program may run: each call has a limit of its own, far shorter.
const LIMIT: Duration = Duration::from_secs(600);
/// The most a program says at once: past what the engine may hold, it is no program's.
const LINE: u64 = 64 << 20;

/// What a program says, as its engine writes it (`engine/prelude.js`).
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Said {
    Ask(Ask),
    Print(String),
    End(End),
}

#[derive(Deserialize)]
struct Ask {
    id: u64,
    #[serde(flatten)]
    what: What,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum What {
    Call {
        server: String,
        tool: String,
        arguments: Value,
    },
    Read {
        server: String,
        uri: String,
    },
    Sh {
        command: String,
        input: Option<String>,
        #[serde(default)]
        network: bool,
    },
    Types(String),
}

/// The engine a session's programs run in: its process, and what it says.
pub(super) struct Engine {
    pipe: Pipe,
    said: Receiver<Vec<u8>>,
}

/// A program under way: what it asked for and got so far.
pub(super) struct Program<'a> {
    mcp: &'a Mcp<'a>,
    /// Told apart from the session's others by it.
    id: String,
    todo: Todo,
    /// How many of the calls it asked for are under way.
    open: AtomicUsize,
    made: Mutex<Made>,
}

/// The calls waiting for one of those that make them.
#[derive(Default)]
struct Todo {
    asks: Mutex<Asks>,
    change: Condvar,
}

#[derive(Default)]
struct Asks {
    /// What the program asks for, made first, and what it is seen to come to next.
    asked: VecDeque<Job>,
    ahead: VecDeque<Job>,
    closed: bool,
}

/// A call to make.
enum Job {
    /// One the program waits for; where it only reads, as what.
    Asked(Ask, Option<(ahead::Read, Noted)>),
    /// One it is thought to ask for next.
    Ahead(ahead::Read, Arc<Slot>),
}

impl Todo {
    fn add(&self, job: Job) {
        let mut asks = crate::lock(&self.asks);
        match &job {
            Job::Asked(..) => asks.asked.push_back(job),
            Job::Ahead(..) => asks.ahead.push_back(job),
        }
        drop(asks);
        self.change.notify_one();
    }

    /// The next call, waited for; `None` once there will be none.
    fn next(&self) -> Option<Job> {
        let asks = crate::lock(&self.asks);
        let none = |asks: &mut Asks| asks.asked.is_empty() && asks.ahead.is_empty() && !asks.closed;
        let asks = self.change.wait_while(asks, none);
        let mut asks = asks.unwrap_or_else(std::sync::PoisonError::into_inner);
        let next = asks.asked.pop_front().or_else(|| asks.ahead.pop_front());
        next.filter(|_| !asks.closed)
    }

    /// Whether nobody waits for a call any more.
    fn closed(&self) -> bool {
        crate::lock(&self.asks).closed
    }
}

/// Closes the calls' queue when it drops, however the program ends.
struct Closing<'t> {
    todo: &'t Todo,
    /// The engine of a program that has not said it ended: it goes too, as a call may wait to hand
    /// it an answer it will not read.
    engine: Option<&'t Pipe>,
}

impl Drop for Closing<'_> {
    fn drop(&mut self) {
        crate::lock(&self.todo.asks).closed = true;
        self.todo.change.notify_all();
        self.engine.inspect(|engine| engine.cut());
    }
}

impl<'a> Program<'a> {
    pub(super) fn new(mcp: &'a Mcp<'a>) -> Self {
        let id = mcp.programs.fetch_add(1, Ordering::Relaxed);
        Self {
            mcp,
            id: format!("program-{id}"),
            todo: Todo::default(),
            open: AtomicUsize::default(),
            made: Mutex::default(),
        }
    }

    /// `source` run to its end: what it printed, or why it failed with what it had done by then.
    pub(super) fn run(self, source: &str) -> Result<ToolOutput, ToolError> {
        let entries = self.mcp.servers.pool.entries();
        let held = crate::lock(&self.mcp.engine).take();
        let mut engine = (held.map_or_else(|| self.started(), Ok))
            .map_err(|why| ToolError::Failed(why.to_string()))?;
        let servers: Vec<&str> = entries.iter().map(|entry| entry.alias.as_str()).collect();
        let first = json!({"servers": servers, "program": source});
        let mut told = Told::new(self.mcp);
        // One that is gone since the program before is found so as it is followed.
        let _ = engine.pipe.hand(format!("{first}\n").into_bytes());
        let ended = std::thread::scope(|scope| {
            let mut closing = Closing {
                todo: &self.todo,
                engine: Some(&engine.pipe),
            };
            let work = || {
                let thread = std::thread::Builder::new().name("rig-mcp-call".into());
                thread
                    .spawn_scoped(scope, || self.work(&engine.pipe))
                    .is_ok()
            };
            let ended = self.follow(&engine.said, &mut told, &work);
            closing.engine.take_if(|_| ended.is_ok());
            ended
        });
        entries.iter().for_each(|entry| entry.keep());
        let ended = ended.unwrap_or_else(|stop| End {
            why: Some(match stop {
                Stop::Given(why) => why,
                Stop::Gone => format!("its engine ended ({})", engine.pipe.gone()),
            }),
            left: None,
        });
        // One that keeps nothing for the next program ends with this one.
        if ended.left.is_some() {
            *crate::lock(&self.mcp.engine) = Some(engine);
        }
        let spare = crate::lock(&self.mcp.ahead).end();
        let made = self.made.into_inner();
        let mut made = made.unwrap_or_else(std::sync::PoisonError::into_inner);
        made.spare(spare);
        let (why, printed, seen) = told.end(ended.why.as_deref());
        made.report(End { why, ..ended }, printed, seen)
    }

    /// An engine started, with nothing in it yet.
    fn started(&self) -> Result<Engine, Failure> {
        // A call waits to hand its answer over while the engine computes, so what comes faster than
        // it reads is never piled up here.
        let (say, said) = sync_channel(AT_ONCE);
        let launched = self.mcp.launched()?;
        let pipe = Pipe::start(launched, AT_ONCE, move |stdout, _| lines(stdout, &say))?;
        Ok(Engine { pipe, said })
    }

    /// What the program says, followed to its end, or to what stops it before.
    fn follow(
        &self,
        said: &Receiver<Vec<u8>>,
        told: &mut Told<'_>,
        work: &dyn Fn() -> bool,
    ) -> Result<End, Stop> {
        let given = |why: String| Err(Stop::Given(why));
        let mut time = Time {
            left: LIMIT,
            looked: Instant::now(),
        };
        let (mut calls, mut workers) = (0, 0);
        loop {
            if (self.mcp.servers.stopped)() {
                return given("it was stopped, by the person or at the task's limit".into());
            }
            if time.out(Instant::now(), (self.mcp.asking)()) {
                return given(format!("it had not ended after {} s", LIMIT.as_secs()));
            }
            let line = match said.recv_timeout(CHECK_STOP) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(Stop::Gone),
            };
            match serde_json::from_slice(&line) {
                Ok(Said::Print(text)) => told.print(&text),
                Ok(Said::End(end)) => return Ok(end),
                Ok(Said::Ask(_)) if calls == CALLS => {
                    return given(format!(
                        "it made {CALLS} calls, the most a program may: does its loop end?"
                    ));
                }
                Ok(Said::Ask(ask)) => {
                    calls += 1;
                    self.asked(ask);
                    while workers < AT_ONCE.min(self.wanted()) && work() {
                        workers += 1;
                    }
                    if workers == 0 {
                        return given("no thread could be started for its calls".into());
                    }
                }
                // The words of what could not start it, or of the engine as it broke.
                Err(_) => {
                    let words = String::from_utf8_lossy(&line);
                    return given(format!("its engine did not run: {}", words.trim()));
                }
            }
        }
    }

    /// `ask` put with the calls to make, and behind them those the program is seen to come to next.
    fn asked(&self, ask: Ask) {
        let alone = self.open.fetch_add(1, Ordering::AcqRel) == 0;
        let noted = self.noted(&ask.what, alone);
        self.todo.add(Job::Asked(ask, noted));
        self.further();
    }

    /// The calls due ahead of the program now, put with those to make.
    fn further(&self) {
        let due = crate::lock(&self.mcp.ahead).due();
        due.into_iter()
            .for_each(|(read, slot)| self.todo.add(Job::Ahead(read, slot)));
    }

    /// How many there are to make the calls there are now.
    fn wanted(&self) -> usize {
        self.open.load(Ordering::Acquire) + crate::lock(&self.mcp.ahead).waiting()
    }

    /// The calls made one after another, as they come, until there will be none.
    fn work(&self, pipe: &Pipe) {
        while let Some(job) = self.todo.next() {
            let (Ask { id, what }, noted) = match job {
                Job::Asked(ask, noted) => (ask, noted),
                Job::Ahead(read, slot) => {
                    self.ahead(&read, &slot);
                    continue;
                }
            };
            // A call that panics is a bug and that call's failure, never the program's silence (W8).
            let answer = catch_unwind(AssertUnwindSafe(|| self.answer(what, noted.as_ref())));
            let answer = answer.unwrap_or_else(|_| Err("rig could not make this call".into()));
            // Before the program has it: what it asks for next, it asks for alone.
            self.open.fetch_sub(1, Ordering::AcqRel);
            let line = match answer {
                Ok(gave) => json!({"id": id, "gave": gave}),
                Err(why) => json!({"id": id, "failed": why}),
            };
            if pipe.hand(format!("{line}\n").into_bytes()).is_err() {
                return;
            }
        }
    }
}

/// What is left of a program's time.
struct Time {
    left: Duration,
    looked: Instant,
}

impl Time {
    /// Whether it is out by `now`: it does not run while the person is `asked` something.
    fn out(&mut self, now: Instant, asked: bool) -> bool {
        let passed = now.saturating_duration_since(self.looked);
        self.looked = now;
        if !asked {
            self.left = self.left.saturating_sub(passed);
        }
        self.left.is_zero()
    }
}

/// Why a program is followed no further, though it did not end.
enum Stop {
    /// Stopped here, and why.
    Given(String),
    /// Its engine is gone with no word of why.
    Gone,
}

/// Each line the engine writes, handed on until there is none, or one no program writes.
fn lines(stdout: ChildStdout, to: &SyncSender<Vec<u8>>) {
    let mut stdout = BufReader::new(stdout);
    loop {
        let mut line = vec![];
        let read = stdout.by_ref().take(LINE).read_until(b'\n', &mut line);
        if read.is_err() || line.last() != Some(&b'\n') || to.send(line).is_err() {
            return;
        }
    }
}

#[cfg(test)]
#[path = "program_tests.rs"]
mod tests;
