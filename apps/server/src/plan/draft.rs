//! Fresh-context plan drafting and validation (C8, F1).

use agent::agent::{Agent, Rules, Status};
use agent::context::Context;
use agent::history::{Limits, Report, Strategy, Teller};
use agent::observer::Observer;
use contracts::catalog::Price;
use contracts::chat::Chat;

use super::{Plan, Problem, parse, prompt, validate};

/// The bound on model calls: one draft and at most one repair (C8).
const MAX_CALLS: usize = 2;

/// A fresh-context planner of one goal, with no tools and no run history.
pub(crate) struct Draft<'a> {
    pub(crate) chat: &'a dyn Chat,
}

/// The plan that passed validation, or the problems that kept it from passing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) plan: Option<Plan>,
    /// The last plan text the model wrote, for the working file.
    pub(crate) text: String,
    pub(crate) problems: Vec<Problem>,
    pub(crate) calls: usize,
}

impl Draft<'_> {
    /// Draft a plan for `goal` using only tools in `offered`, repairing once if validation finds
    /// problems. An unreachable model ends with no plan so the caller can use the normal loop.
    pub(crate) fn run(&self, goal: &str, offered: &[String]) -> Outcome {
        let Some(first) = self.ask(&prompt::build(goal, offered)) else {
            return Outcome {
                plan: None,
                text: String::new(),
                problems: vec![],
                calls: 0,
            };
        };
        match check(&first, offered) {
            Ok(plan) => Outcome {
                plan: Some(plan),
                text: first,
                problems: vec![],
                calls: 1,
            },
            Err(problems) => {
                let repair = self.ask(&prompt::repair(goal, offered, &first, &problems));
                let Some(text) = repair else {
                    return Outcome {
                        plan: None,
                        text: first,
                        problems,
                        calls: 1,
                    };
                };
                match check(&text, offered) {
                    Ok(plan) => Outcome {
                        plan: Some(plan),
                        text,
                        problems: vec![],
                        calls: MAX_CALLS,
                    },
                    Err(problems) => Outcome {
                        plan: None,
                        text,
                        problems,
                        calls: MAX_CALLS,
                    },
                }
            }
        }
    }

    /// One turn in a new conversation, with no tools and nothing from the run that asked.
    fn ask(&self, goal: &str) -> Option<String> {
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
        let run = agent.run(None, goal, &[]);
        match run.status {
            Status::Error(_) => None,
            Status::Done | Status::Exhausted => Some(run.answer),
        }
    }
}

/// Parse and validate one answer, reporting a parse error as one whole-plan problem.
fn check(text: &str, offered: &[String]) -> Result<Plan, Vec<Problem>> {
    match parse(text) {
        Ok(plan) => {
            let problems = validate(&plan, offered);
            match problems.is_empty() {
                true => Ok(plan),
                false => Err(problems),
            }
        }
        Err(why) => Err(vec![Problem {
            step: String::new(),
            why,
        }]),
    }
}

/// A draft shows nothing to the interface: only its result goes to the caller.
struct Quiet;

impl Observer for Quiet {}

/// A draft is at most two short turns, so the conversation never needs shortening (C10).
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
#[path = "draft_tests.rs"]
mod tests;
