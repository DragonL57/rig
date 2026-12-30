//! Checking a plan before anything runs, and computing what is ready now (C8, K9).

use std::collections::{HashMap, HashSet};

use super::{Plan, Step};

/// One problem with a plan, naming the step it belongs to (empty for the whole plan).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Problem {
    pub step: String,
    pub why: String,
}

/// Every problem found in `plan` against the tools `offered`: a broken plan costs one model call
/// to fix, and the model should hear all of them at once.
pub(crate) fn validate(plan: &Plan, offered: &[String]) -> Vec<Problem> {
    let mut problems = vec![];
    let mut seen_milestones: HashSet<&str> = HashSet::new();
    for milestone in &plan.milestones {
        if milestone.id.trim().is_empty() {
            problems.push(Problem {
                step: String::new(),
                why: "a milestone needs an id".into(),
            });
        } else if !seen_milestones.insert(milestone.id.as_str()) {
            problems.push(Problem {
                step: String::new(),
                why: format!("milestone `{}` is used twice", milestone.id),
            });
        }
    }
    let steps = plan.steps();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (index, step) in steps.iter().enumerate() {
        let id = step.id.as_str();
        if at.insert(id, index).is_some() {
            problems.push(problem(step, format!("the id `{id}` is used twice")));
        }
    }
    for (index, step) in steps.iter().enumerate() {
        if step.goal.is_empty() {
            problems.push(problem(step, "needs a goal".into()));
        }
        if step.tool.is_empty() {
            problems.push(problem(step, "needs a tool".into()));
        } else if !offered.iter().any(|name| name == &step.tool) {
            problems.push(problem(
                step,
                format!("tool `{}` is not offered", step.tool),
            ));
        }
        if step.done.is_empty() {
            problems.push(problem(step, "needs a done condition".into()));
        }
        for need in &step.needs {
            match at.get(need.as_str()) {
                None => problems.push(problem(step, format!("depends on unknown step `{need}`"))),
                Some(&place) if place >= index => {
                    problems.push(problem(step, format!("waits on later step `{need}`")))
                }
                Some(_) => {}
            }
        }
    }
    cycles(plan, &at, &mut problems);
    problems
}

/// Steps that take part in a cycle, named once each.
fn cycles(plan: &Plan, at: &HashMap<&str, usize>, problems: &mut Vec<Problem>) {
    let steps = plan.steps();
    let mut named: HashSet<String> = HashSet::new();
    for step in &steps {
        let mut seen = HashSet::new();
        if reaches(&step.id, &step.id, plan, at, &mut seen) {
            named.insert(step.id.clone());
        }
    }
    for step in &steps {
        if named.contains(&step.id)
            && !problems
                .iter()
                .any(|p| p.step == step.id && p.why.contains("cycle"))
        {
            problems.push(problem(step, "is in a cycle".into()));
        }
    }
}

/// Whether `goal` can be reached again from `from` by following `needs`.
fn reaches(
    from: &str,
    goal: &str,
    plan: &Plan,
    at: &HashMap<&str, usize>,
    seen: &mut HashSet<String>,
) -> bool {
    if !seen.insert(from.to_string()) {
        return false;
    }
    at.get(from).is_some_and(|&index| {
        plan.steps()[index]
            .needs
            .iter()
            .any(|need| need == goal || reaches(need, goal, plan, at, seen))
    })
}

/// The unfinished steps whose dependencies are all in `done`, in plan order: these can run at
/// the same time (K9).
pub(crate) fn ready(plan: &Plan, done: &[String]) -> Vec<Step> {
    let done: HashSet<&str> = done.iter().map(String::as_str).collect();
    plan.steps()
        .into_iter()
        .filter(|step| {
            !done.contains(step.id.as_str())
                && step.needs.iter().all(|need| done.contains(need.as_str()))
        })
        .cloned()
        .collect()
}

/// The detailed steps of the active milestone alone: the other milestones stay at their goals.
pub(crate) fn detail(plan: &Plan, milestone: &str) -> Vec<Step> {
    plan.milestones
        .iter()
        .find(|m| m.id == milestone)
        .map_or_else(Vec::new, |m| m.steps.clone())
}

fn problem(step: &Step, why: String) -> Problem {
    Problem {
        step: step.id.clone(),
        why,
    }
}
