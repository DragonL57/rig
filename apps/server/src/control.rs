//! The state machine of a task, its progress and the policy that enforces its arrows (the control
//! loop of the five-part design). The model suggests a call and the table decides: a move with no
//! arrow is refused in code before any hook or tool runs. The tool list stays the same so the
//! prompt cache holds (C4): state limits execution, not the prompt. Tool names are classified
//! here in the app, never in `packages/agent` (L5, C1).

use std::sync::Mutex;

use contracts::chat::ToolCall;
use contracts::history::{Event, EventKind};
use contracts::hooks::{Hooks, Outcome};
use contracts::tool::ToolError;
use serde_json::Value;

mod progress;
mod table;

use progress::{Progress, Stagnation};
use table::admit;

use crate::sync::lock;

/// Where the task is in its policy. Only the arrows in [`table`] are allowed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum State {
    /// Finding what the job needs; reads are allowed, changes move to `Act`.
    #[default]
    Plan,
    /// Carrying out changes; a check moves to `Check`.
    Act,
    /// Checking the work; a change moves back to `Act`, a stall to `Plan` or `AwaitPerson`.
    Check,
    /// Two rounds stalled: ask the person and run nothing until they answer.
    AwaitPerson,
}

impl State {
    /// The name written in an event, so a resumed process can rebuild the state.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Plan => "Plan",
            Self::Act => "Act",
            Self::Check => "Check",
            Self::AwaitPerson => "AwaitPerson",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        match name {
            "Plan" => Some(Self::Plan),
            "Act" => Some(Self::Act),
            "Check" => Some(Self::Check),
            "AwaitPerson" => Some(Self::AwaitPerson),
            _ => None,
        }
    }
}

/// What a tool call asks to do, classified in the app by its name and general properties (C7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Read,
    Change,
    Check,
    /// A helper or a question: it does not move the state.
    Other,
}

impl Action {
    /// Which action `call` asks for, with `is_check` naming the app's check commands (C2).
    pub(crate) fn of(call: &ToolCall, is_check: &dyn Fn(&ToolCall) -> bool) -> Self {
        match call.name.as_str() {
            // `network: true` leaves the OS sandbox for network access; it does not make the
            // command an exit arrow (Codex's model: the boundary is the OS, not a state).
            "bash" if is_check(call) => Self::Check,
            "bash" | "apply_patch" => Self::Change,
            "web_search" | "web_fetch" | "find_similar" => Self::Read,
            "agents" | "jobs" | "mcp" | "ask" => Self::Other,
            _ => Self::Other,
        }
    }
}

/// Whether `call` runs a check: `RIG_CHECK` names the check command, else common test runners
/// (C2, C7: no task-specific wording, and no decision in the model's prompt or tools).
pub(crate) fn is_check(call: &ToolCall) -> bool {
    let Some(command) = call.arguments.get("command").and_then(Value::as_str) else {
        return false;
    };
    if progress::number(command).is_some() {
        return true;
    }
    if let Ok(named) = std::env::var("RIG_CHECK") {
        let named = named.trim();
        if !named.is_empty() && command.contains(named) {
            return true;
        }
    }
    [
        "cargo test",
        "go test",
        "pytest",
        "npm test",
        "make test",
        "just test",
        "scripts/check",
        "rig spec validate",
    ]
    .iter()
    .any(|stem| command.contains(stem))
}

/// The policy's state, progress and notes to deliver to the model.
#[derive(Default)]
struct Guard {
    state: State,
    progress: Progress,
    stagnation: Option<Stagnation>,
    notes: Vec<String>,
    events: Vec<Event>,
}

/// One task's control policy, shared by the hook that guards each call.
pub(crate) struct Control {
    guard: Mutex<Guard>,
    is_check: Box<dyn Fn(&ToolCall) -> bool + Send + Sync>,
}

impl Control {
    /// A policy whose `is_check` says which calls are checks (C2); no environment or IO.
    pub(crate) fn new(is_check: impl Fn(&ToolCall) -> bool + Send + Sync + 'static) -> Self {
        Self {
            guard: Mutex::new(Guard::default()),
            is_check: Box::new(is_check),
        }
    }

    /// Where the task is now.
    pub(crate) fn state(&self) -> State {
        lock(&self.guard).state
    }

    /// Whether the task is waiting for a person, with nothing allowed to run.
    pub(crate) fn awaiting(&self) -> bool {
        self.state() == State::AwaitPerson
    }

    /// Notes the policy wants delivered between turns: a replan or a request for help.
    pub(crate) fn take_notes(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.guard).notes)
    }

    /// The pending notes without draining them, so a wave can carry them as data.
    pub(super) fn notes_clone(&self) -> Vec<String> {
        lock(&self.guard).notes.clone()
    }

    /// Append-only events of the transitions and checks observed, for the session's journal (K8).
    pub(crate) fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut lock(&self.guard).events)
    }

    /// Take the latest progress stagnation, so `--plan` can rewrite only what is left (K9, F5).
    pub(crate) fn take_stagnation(&self) -> Option<crate::plan::Stagnation> {
        let stagnation = lock(&self.guard).stagnation.take();
        stagnation.map(|value| match value {
            Stagnation::None => crate::plan::Stagnation::None,
            Stagnation::Replan(n) => crate::plan::Stagnation::Replan(n),
            Stagnation::AwaitPerson(n) => crate::plan::Stagnation::AwaitPerson(n),
        })
    }

    /// Rebuild the state and progress from a resumed session's events (K8, K9). A `Turn` event
    /// closes its task: a new task starts fresh, while a task interrupted before it ended is
    /// rebuilt from the events after the last `Turn`.
    pub(crate) fn resume(&self, events: &[Event]) {
        let mut guard = lock(&self.guard);
        *guard = Guard::default();
        let from = events
            .iter()
            .rposition(|event| event.kind == EventKind::Turn)
            .map_or(0, |at| at + 1);
        for event in &events[from..] {
            match event.kind {
                EventKind::State => {
                    if let Some(state) = event
                        .detail
                        .rsplit(" -> ")
                        .next()
                        .and_then(State::from_name)
                    {
                        guard.state = state;
                    }
                }
                EventKind::Outcome => match guard.progress.observe(&event.detail) {
                    Stagnation::None => {
                        guard.stagnation = None;
                    }
                    Stagnation::Replan(n) => {
                        guard.stagnation = Some(Stagnation::Replan(n));
                        guard.state = State::Plan;
                    }
                    Stagnation::AwaitPerson(n) => {
                        guard.stagnation = Some(Stagnation::AwaitPerson(n));
                        guard.state = State::AwaitPerson;
                    }
                },
                EventKind::Turn | EventKind::Approval | EventKind::Lesson => {}
            }
        }
    }

    /// The `Hooks` wrapper that refuses calls with no arrow in the table.
    pub(crate) fn policy<'a>(&'a self, inner: Option<&'a dyn Hooks>) -> Policy<'a> {
        Policy {
            control: self,
            inner,
        }
    }

    /// Check the arrow `call` asks for without committing it (R6).
    fn allow(&self, call: &ToolCall) -> Result<State, String> {
        let action = Action::of(call, &*self.is_check);
        admit(lock(&self.guard).state, action).map_err(str::to_string)
    }

    /// Commit the transition and its append-only event only after the call succeeded (K8, R6).
    fn commit(&self, call: &ToolCall, next: State) {
        let mut guard = lock(&self.guard);
        let before = guard.state.name();
        guard.events.push(Event {
            kind: EventKind::State,
            step: call.name.clone(),
            detail: format!("{} -> {}", before, next.name()),
            at: crate::clock::now(),
        });
        guard.state = next;
    }

    /// Record a check's result, and move to `Plan` or `AwaitPerson` when progress stalled.
    fn finish(&self, action: Action, outcome: &Outcome) {
        let Ok(done) = outcome else {
            return;
        };
        if action != Action::Check {
            return;
        }
        let mut guard = lock(&self.guard);
        match guard.progress.observe(&done.report) {
            Stagnation::None => guard.stagnation = None,
            Stagnation::Replan(n) => {
                guard.stagnation = Some(Stagnation::Replan(n));
                guard.state = State::Plan;
                guard.notes.push(format!(
                    "Three checks in a row measured the same progress ({n}). Go back to planning \
                     with what you learned; do not try the same kind of fix a fourth time."
                ));
            }
            Stagnation::AwaitPerson(n) => {
                guard.stagnation = Some(Stagnation::AwaitPerson(n));
                guard.state = State::AwaitPerson;
                guard.notes.push(format!(
                    "Two planning rounds stalled at the same progress ({n}). Ask the person for \
                     help: say what you tried, what you saw, and what you need. Wait for their \
                     answer without running anything."
                ));
            }
        }
        guard.events.push(Event {
            kind: EventKind::Outcome,
            step: "check".into(),
            // The measured number, not a cut of the report: a long report must measure the same
            // after a resume as it did live (K8, K9).
            detail: match progress::number(&done.report) {
                Some(n) => format!("progress {n}"),
                None => "progress none".into(),
            },
            at: crate::clock::now(),
        });
    }
}

/// `Hooks` that enforces the state table around an inner hooks implementation (G5).
pub(crate) struct Policy<'a> {
    control: &'a Control,
    inner: Option<&'a dyn Hooks>,
}

impl Hooks for Policy<'_> {
    fn call(&self, call: &ToolCall, run: &dyn Fn() -> Outcome) -> Outcome {
        let action = Action::of(call, &*self.control.is_check);
        let next = match self.control.allow(call) {
            Ok(next) => next,
            Err(why) => {
                return Err(ToolError::Failed(format!(
                    "the task's state does not allow this call: {why}"
                )));
            }
        };
        let outcome = match self.inner {
            Some(inner) => inner.call(call, run),
            None => run(),
        };
        if outcome.is_ok() {
            self.control.commit(call, next);
        }
        self.control.finish(action, &outcome);
        outcome
    }

    /// The core still ends on a message with no call (C9); the inner hooks decide any hold.
    fn stop(&self, continuing: bool) -> Vec<String> {
        self.inner
            .map_or_else(Vec::new, |inner| inner.stop(continuing))
    }
}

#[cfg(test)]
#[path = "control_tests.rs"]
mod tests;
