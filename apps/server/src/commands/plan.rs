//! `rig plan`: check a plan written as a file, or list the steps ready to run (C8, B1).

use std::path::Path;

use crate::cli::{PlanArgs, PlanCommand};
use crate::error::{self, Failure};
use crate::exit;
use crate::plan::{Problem, Trigger, detail, parse, ready, replan, validate};

/// The tools offered to the main agent; a plan names only those (C4, K9).
const TOOLS: &[&str] = &[
    "bash",
    "apply_patch",
    "agents",
    "jobs",
    "mcp",
    "ask",
    "web_search",
    "web_fetch",
    "find_similar",
];

/// Run the plan command, returning its exit code: 1 when a plan has problems.
pub(crate) fn run(args: &PlanArgs) -> Result<i32, Failure> {
    match &args.command {
        PlanCommand::Validate { file } => {
            let text = read(file)?;
            let plan =
                parse(&text).map_err(|why| Failure::Usage(format!("{}: {why}", file.display())))?;
            let offered: Vec<String> = TOOLS.iter().map(|name| (*name).to_string()).collect();
            let problems = validate(&plan, &offered);
            if problems.is_empty() {
                error::print(&format!("plan ok: {} steps\n", plan.steps().len()))?;
                Ok(exit::OK)
            } else {
                let mut out = String::new();
                for problem in &problems {
                    out.push_str(&describe(problem));
                }
                error::print(&out)?;
                Ok(exit::FAILED)
            }
        }
        PlanCommand::Ready { file, done } => {
            let plan = load(file)?;
            for step in ready(&plan, done) {
                error::print(&format!("{}\n", step.id))?;
            }
            Ok(exit::OK)
        }
        PlanCommand::Detail { file, milestone } => {
            let plan = load(file)?;
            for step in detail(&plan, milestone) {
                error::print(&format!("{}\n", step.id))?;
            }
            Ok(exit::OK)
        }
        PlanCommand::Replan {
            file,
            done,
            trigger,
        } => {
            let plan = load(file)?;
            let trigger = match trigger.split_once(':') {
                Some(("failed_twice", step)) if !step.trim().is_empty() => Trigger::FailedTwice {
                    step: step.to_string(),
                },
                Some(("contradicted", step)) if !step.trim().is_empty() => Trigger::Contradicted {
                    step: step.to_string(),
                },
                Some(("goal_changed", _)) | None => Trigger::GoalChanged,
                _ => return Err(Failure::Usage(format!("unknown trigger `{trigger}`"))),
            };
            for step in replan(&plan, done, &trigger) {
                error::print(&format!("{}\n", step.id))?;
            }
            Ok(exit::OK)
        }
    }
}

/// Load and parse a plan file.
fn load(file: &Path) -> Result<crate::plan::Plan, Failure> {
    let text = read(file)?;
    parse(&text).map_err(|why| Failure::Usage(format!("{}: {why}", file.display())))
}

/// One line for a validation problem, naming its step when it has one.
fn describe(problem: &Problem) -> String {
    match problem.step.is_empty() {
        true => format!("{}\n", problem.why),
        false => format!("{}: {}\n", problem.step, problem.why),
    }
}

/// The plan's text, or why it could not be read.
fn read(file: &Path) -> Result<String, Failure> {
    std::fs::read_to_string(file)
        .map_err(|error| Failure::Usage(format!("{}: {}", file.display(), error)))
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
