//! An optional fresh-context reviewer of a finished task.
//!
//! It sees the goal, the diff and the check report in a fresh conversation, with no tools and no
//! history from the run that produced the work. Its findings are data for the main conversation,
//! never instructions (C5). The core still ends a task when a message carries no tool call (C9).

mod finding;
mod prompt;

use agent::agent::{Agent, Rules, Status};
use agent::context::Context;
use agent::history::{Limits, Report, Strategy, Teller};
use agent::observer::Observer;
use contracts::catalog::Price;
use contracts::chat::{Chat, ChatError};
use contracts::history::{Event, EventKind, Step};

use crate::exit;

pub(crate) use finding::Finding;

/// The bound on review rounds.
const MAX_ROUNDS: usize = 2;
/// Characters of check output passed to the fresh-context reviewer.
const CHECK_LIMIT: usize = 4000;

/// An optional reviewer of finished work, on its own fresh context.
pub(crate) struct Review<'a> {
    pub(crate) chat: &'a dyn Chat,
}

/// What the reviewer is shown, apart from the standing instructions.
pub(crate) struct Input {
    pub(crate) goal: String,
    pub(crate) diff: String,
    pub(crate) checks: String,
}

/// The same, with the session's append-only events supplying the check reports (F3, K12).
/// `Step.detail` is a short command label, not the output a check returned.
pub(crate) fn input_with_events(
    enabled: bool,
    code: i32,
    goal: &str,
    answer: &str,
    steps: &[Step],
    events: &[Event],
) -> Option<Input> {
    (enabled && code == exit::OK).then(|| {
        let (diff, checks) = review_data(answer, steps, events);
        Input {
            goal: goal.to_string(),
            diff,
            checks,
        }
    })
}

/// What the reviewer sees besides the goal: what the steps and answer say was changed, and the
/// checks that ran.
fn review_data(answer: &str, steps: &[Step], events: &[Event]) -> (String, String) {
    use std::fmt::Write as _;
    let mut work = String::new();
    let mut checks = String::with_capacity(CHECK_LIMIT.min(256));
    for step in steps {
        if step.what == "bash" || step.what == "apply_patch" {
            let _ = writeln!(work, "{} {}", step.what, step.detail);
        }
    }
    work.push_str(answer);
    for event in events {
        if event.kind == EventKind::Outcome && checks.len() < CHECK_LIMIT {
            let room = CHECK_LIMIT - checks.len();
            let piece: String = event.detail.chars().take(room).collect();
            let _ = writeln!(checks, "{piece}");
        }
    }
    (work, checks)
}

/// Why the review stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// Nothing new was grounded in the last round.
    Clean,
    /// The round cap was reached with new findings.
    Rounds,
    /// The model could not be reached; the finished work stands.
    Unavailable,
}

/// The grounded findings, and what it took to get them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) findings: Vec<Finding>,
    pub(crate) rounds: usize,
    pub(crate) stop: Stop,
}

impl Review<'_> {
    /// Review `input` in at most two fresh-context rounds.
    pub(crate) fn run(&self, input: &Input) -> Outcome {
        let mut findings: Vec<Finding> = vec![];
        let mut rounds = 0;
        let mut stop = Stop::Clean;
        for round in 0..MAX_ROUNDS {
            let text = match self.ask(input, &findings, round) {
                Ok(text) => text,
                Err(_) => {
                    stop = Stop::Unavailable;
                    break;
                }
            };
            rounds += 1;
            let fresh = finding::parse(&text, &findings);
            let gained = fresh.len();
            findings.extend(fresh);
            if gained == 0 {
                stop = Stop::Clean;
                break;
            }
            stop = Stop::Rounds;
        }
        Outcome {
            findings,
            rounds,
            stop,
        }
    }

    /// One round: a new conversation, no tools, one model turn.
    fn ask(&self, input: &Input, prior: &[Finding], round: usize) -> Result<String, ChatError> {
        let goal = prompt::build(input, prior, round);
        let agent = Agent {
            chat: self.chat,
            tools: &[],
            rules: Rules::Full,
            context: Context::default(),
            max_turns: 1,
            observer: &Quiet,
            schema: None,
            inbox: None,
            window: 0,
            price: Price::Even,
            model: String::new(),
            strategy: &Keep,
            hooks: None,
        };
        let run = agent.run(None, &goal, &[]);
        match run.status {
            Status::Error(why) => Err(ChatError::Unavailable(why)),
            Status::Done | Status::Exhausted => Ok(run.answer),
        }
    }
}

/// A review shows nothing to the interface: its findings go back to the main conversation.
struct Quiet;

impl Observer for Quiet {}

/// Reviews are two short turns, so the conversation never needs shortening (C10).
struct Keep;

impl Strategy for Keep {
    fn prepare(
        &self,
        _conversation: &mut agent::conversation::Conversation,
        _limits: Limits,
        _ratio: f64,
        _model: &dyn Teller,
    ) -> Report {
        Report::default()
    }
}

#[cfg(test)]
#[path = "review_tests.rs"]
mod tests;
