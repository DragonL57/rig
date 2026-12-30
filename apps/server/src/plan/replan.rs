//! Rewriting only what is left of a plan after a trigger from control (K9, C8).

use std::collections::{HashSet, VecDeque};

use super::{Plan, Step};

/// Why the remainder of a plan is rewritten; finished steps are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Trigger {
    /// The same step failed twice.
    FailedTwice { step: String },
    /// A result contradicted what the plan assumed at `step`.
    Contradicted { step: String },
    /// The person changed the goal.
    GoalChanged,
}

/// The steps to rewrite, in plan order: never one already in `done`.
pub(crate) fn replan(plan: &Plan, done: &[String], trigger: &Trigger) -> Vec<Step> {
    let done: HashSet<&str> = done.iter().map(String::as_str).collect();
    let all = plan.steps();
    let affected: Option<HashSet<String>> = match trigger {
        Trigger::GoalChanged => None,
        Trigger::FailedTwice { step } | Trigger::Contradicted { step } => {
            if done.contains(step.as_str()) {
                // An assumption behind a finished step is wrong: nothing built on it stands.
                None
            } else {
                Some(dependents(plan, step))
            }
        }
    };
    all.into_iter()
        .filter(|step| !done.contains(step.id.as_str()))
        .filter(|step| affected.as_ref().is_none_or(|ids| ids.contains(&step.id)))
        .cloned()
        .collect()
}

/// `root` and every remaining step that depends on it, directly or through another.
fn dependents(plan: &Plan, root: &str) -> HashSet<String> {
    let mut ids = HashSet::from([root.to_string()]);
    let mut queue = VecDeque::from([root.to_string()]);
    while let Some(need) = queue.pop_front() {
        for step in plan.steps() {
            if step.needs.contains(&need) && ids.insert(step.id.clone()) {
                queue.push_back(step.id.clone());
            }
        }
    }
    ids
}
