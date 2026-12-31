//! `agents`: the main session starts other agents and works with them. An agent is a session of
//! its own with a parent, run on a thread of its own: `spawn` returns at once, and its answer
//! reaches the main agent at its next step, or through `wait`. Its conversation is the main one
//! (a fork, `fork.rs`) or opens with the same context; it works with tools of its own (neither
//! `agents`, `ask` nor `jobs`: one level, and nobody to answer it) behind the same gate, and it
//! stops with the task or with `x` on its row. Its tasks are recorded in its own session, which
//! names its parent. A task does not end while its agents work, and what they spend is the task's.
//!
//! `split` is the same for the pieces of the work itself: each is done by a fork of its own, all at
//! the same time, and the call returns once all are done (`split.rs`, `part.rs`).

pub(crate) mod asked;
mod brief;
mod child;
mod failing;
pub(crate) mod fork;
pub(crate) mod inbox;
pub(crate) mod kit;
mod look;
mod part;
mod report;
pub(crate) mod spec;
mod split;
mod tool;
mod wait;
pub(crate) mod watch;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use agent::conversation::Conversation;
use contracts::chat::Spend;
use contracts::history::Session;
use queue::Queue;

use self::inbox::Letters;
pub(crate) use self::tool::AgentsTool;
use crate::output::Output;
use crate::sync::lock;
use protocol::Event;

/// Agents open at once: each keeps its conversation.
const MAX_OPEN: usize = 6;
/// Agents thinking at once, closed ones that have not stopped yet among them.
const MAX_WORKING: usize = 8;
/// How often a wait looks whether the task was stopped or the person wrote.
const POLL: Duration = Duration::from_millis(200);

/// What the tool and the agents' threads share.
pub(crate) struct Registry {
    state: Mutex<State>,
    /// The lane's queue: an agent's answer is posted there.
    queue: Arc<Queue>,
    /// An agent ended a task.
    changed: Condvar,
    /// The main agent's waiting line last said in its task: it is not said again until it changes.
    said: Mutex<String>,
    /// The main agent split the work of its task: it is not asked whether to.
    split: AtomicBool,
}

#[derive(Default)]
struct State {
    /// The session the agents belong to.
    parent: String,
    children: Vec<Child>,
    /// The interface lists agents of it, let go or not.
    listed: bool,
    spent: Spend,
}

/// A part of a split, given to an agent.
#[derive(Clone)]
struct Assigned {
    part: asked::Part,
    /// Its check had still to pass as the agent ended.
    owes: bool,
    /// The split it is of is over: the agent is let go as it ends.
    leaves: bool,
}

struct Child {
    session: Session,
    /// What it is told before its first task, until then: who it answers to, and how.
    brief: Option<String>,
    /// The part of a split it is there for.
    part: Option<Assigned>,
    /// Away while it works.
    conversation: Option<Conversation>,
    /// How its last task ended.
    status: String,
    open: bool,
    working: bool,
    stop: Arc<AtomicBool>,
    /// Its stop, known to the interface's keys while it is listed.
    _known: crate::interrupt::Known,
    /// What the main agent sends it while it works.
    letters: Arc<Letters>,
}

impl Registry {
    fn lock(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// How many agents work now.
    fn working(&self) -> usize {
        self.lock().children.iter().filter(|c| c.working).count()
    }

    /// Stop every agent: the session ends.
    pub(crate) fn stop_all(&self) {
        for child in &self.lock().children {
            child.stop.store(true, Ordering::SeqCst);
        }
    }

    /// The agents of the lane whose queue is `queue`.
    pub(crate) fn new(queue: Arc<Queue>) -> Self {
        Self {
            state: Mutex::default(),
            queue,
            changed: Condvar::new(),
            said: Mutex::default(),
            split: AtomicBool::new(false),
        }
    }

    /// Wait up to `timeout` for an agent to end a task.
    fn wait_change(&self, timeout: Duration) {
        let state = self.lock();
        let _ = self.changed.wait_timeout(state, timeout);
    }

    /// Wait up to `timeout`, or until `over` says so of the agents: asked again as each ends a task.
    fn wait_until(&self, timeout: Duration, over: impl Fn(&State) -> bool) {
        // Asked and waited under one lock: an agent that ends in between is not missed (R7).
        let state = self.lock();
        let _ = (self.changed).wait_timeout_while(state, timeout, |state| !over(state));
    }

    /// Work for session `parent` from now on: the agents of another one are let go.
    pub(crate) fn adopt(&self, parent: &str, output: &Output) {
        let mut state = self.lock();
        if state.parent == parent {
            return;
        }
        state.parent = parent.to_string();
        drop(state);
        self.forget(output);
    }

    /// The conversation went back (`/rewind`): its agents are let go.
    pub(crate) fn forget(&self, output: &Output) {
        let had = {
            let mut state = self.lock();
            let had = std::mem::take(&mut state.listed);
            for child in &state.children {
                child.stop.store(true, Ordering::SeqCst);
            }
            state.children.clear();
            had
        };
        // The state is let go before the queue and the interface are touched (R6).
        (self.queue).forget(|entry| entry.tag == crate::arrivals::AGENT_RESULT);
        if had && let Some(ui) = output.ui() {
            ui.send(Event::AgentsCleared);
        }
    }

    /// The task ends: stop the agents still working and wait for them to end. The next task
    /// says its waiting line afresh (an answer that came after its last step goes with the task,
    /// by its kind).
    pub(crate) fn settle(&self) {
        let state = self.lock();
        for child in state.children.iter().filter(|c| c.working) {
            child.stop.store(true, Ordering::SeqCst);
        }
        // Looked at and waited on under one lock: an agent that ends in between is not missed
        // (R7). Each ends by its stop, and says so on `changed`.
        let working = |state: &mut State| state.children.iter().any(|c| c.working);
        let state =
            (self.changed.wait_while(state, working)).unwrap_or_else(PoisonError::into_inner);
        drop(state);
        lock(&self.said).clear();
        self.split.store(false, Ordering::SeqCst);
    }

    /// What the agents spent since this was last asked.
    pub(crate) fn take_spent(&self) -> Spend {
        std::mem::take(&mut self.lock().spent)
    }
}

/// `wanted`, or `agent-N`, made unique among `children` with a number after it.
fn unique(wanted: Option<String>, children: &[Child]) -> String {
    let taken = |name: &str| children.iter().any(|child| child.session.name == name);
    let base = wanted.unwrap_or_else(|| format!("agent-{}", children.len() + 1));
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|name| !taken(name))
        .unwrap_or(base)
}

#[cfg(test)]
#[path = "agents_tests.rs"]
mod tests;
