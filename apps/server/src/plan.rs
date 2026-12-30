//! A plan as data: milestones, steps with done conditions, and their dependencies.

mod draft;
mod drive;
mod parse;
mod prompt;
mod replan;
mod validate;

pub(crate) use draft::Draft;
pub(crate) use drive::{
    Driver, Stagnation, done_event, milestone_event, plan_event, replans_event, trigger_event,
};
pub(crate) use parse::parse;
pub(crate) use replan::{Trigger, replan};
pub(crate) use validate::{Problem, detail, ready, validate};

/// A plan in two levels: milestones for the whole job, and detailed steps for the active one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    pub milestones: Vec<Milestone>,
}

/// One milestone of the job, holding the steps that belong to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Milestone {
    pub id: String,
    pub goal: String,
    pub steps: Vec<Step>,
}

/// One step with its goal, input, tool, done condition and the steps it needs first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    pub id: String,
    pub milestone: String,
    pub goal: String,
    pub input: String,
    pub tool: String,
    pub done: String,
    pub needs: Vec<String>,
}

impl Plan {
    /// Every step in plan order.
    pub(crate) fn steps(&self) -> Vec<&Step> {
        self.milestones
            .iter()
            .flat_map(|milestone| milestone.steps.iter())
            .collect()
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
