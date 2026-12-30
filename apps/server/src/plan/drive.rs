//! Pure state of a plan as it drives a task: the current milestone, the steps ready now, the
//! done conditions confirmed by the model, and the rewrites asked for by stagnation (F1, K8, K9).
//! No IO, no chat and no tools: the app writes the events and the working file around it.

use contracts::history::{Event, EventKind};

use super::{Milestone, Plan, Problem, Step, Trigger, detail, parse, ready, replan, validate};

/// The prefix of an append-only `plan` event's detail (K8).
const PLAN: &str = "plan:";
/// The prefix of a `done` event's detail, listing the ids confirmed in one wave.
const DONE: &str = "done:";
/// The prefix of a `milestone` event's detail.
const MILESTONE: &str = "milestone:";
/// The prefix of a `replan` event's detail, holding how many rewrites have happened.
const REPLANS: &str = "replan:";
/// The prefix of a `trigger` event's detail.
const TRIGGER: &str = "trigger:";
/// How many times one task may rewrite what is left of a plan (F5).
const MAX_REPLANS: usize = 2;

/// What progress measured across consecutive checks, as `control::progress` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stagnation {
    None,
    /// Three checks held the same number: go back to planning.
    Replan(u64),
    /// Two rounds stalled: ask the person and wait.
    AwaitPerson(u64),
}

/// The plan's state across waves and across a resumed process, rebuilt only from append-only
/// `EventKind::State` events whose `step` is `"plan"` (K8, K9).
#[derive(Debug, Default)]
pub(crate) struct Driver {
    text: String,
    plan: Option<Plan>,
    done: Vec<String>,
    milestone: String,
    replans: usize,
    trigger: Option<Trigger>,
}

impl Driver {
    /// Rebuild the plan, done ids, active milestone, replan count and trigger from `events`, in
    /// their recorded order (K8). Old events are never changed.
    pub(crate) fn resume(&mut self, events: &[Event]) {
        for event in events {
            if event.kind != EventKind::State || event.step != "plan" {
                continue;
            }
            let detail = event.detail.trim();
            if let Some(text) = detail.strip_prefix(PLAN) {
                self.accept(text);
            } else if let Some(ids) = detail.strip_prefix(DONE) {
                self.add_done(&parse_ids(ids));
            } else if let Some(id) = detail.strip_prefix(MILESTONE) {
                let id = id.trim();
                if self.has_milestone(id) {
                    self.milestone = id.to_string();
                }
            } else if let Some(n) = detail
                .strip_prefix(REPLANS)
                .and_then(|n| n.trim().parse().ok())
            {
                self.replans = n;
            } else if let Some(trigger) = detail.strip_prefix(TRIGGER).and_then(parse_trigger) {
                self.trigger = Some(trigger);
            }
        }
    }

    /// Parse and validate `text` against the offered tools, then adopt it as the active plan with
    /// its first milestone and no done steps. On failure, return every problem and keep the old
    /// state (C8, F1).
    pub(crate) fn set_plan(&mut self, text: &str, offered: &[String]) -> Result<(), Vec<Problem>> {
        match parse(text) {
            Err(why) => Err(vec![Problem {
                step: String::new(),
                why,
            }]),
            Ok(plan) => {
                let problems = validate(&plan, offered);
                if !problems.is_empty() {
                    return Err(problems);
                }
                self.accept(text);
                Ok(())
            }
        }
    }

    /// The unfinished steps of the active milestone whose dependencies are all in `done`: the
    /// wave that can be carried out now (K9).
    pub(crate) fn wave(&self) -> Vec<Step> {
        let Some(plan) = &self.plan else {
            return vec![];
        };
        let only = Plan {
            milestones: vec![Milestone {
                id: self.milestone.clone(),
                goal: String::new(),
                steps: detail(plan, &self.milestone),
            }],
        };
        ready(&only, &self.done)
    }

    /// Take every `DONE:` id from `answer` that belongs to the current wave, append the new ones
    /// to `done` once each, and advance the milestone when all of its steps are done.
    pub(crate) fn confirm(&mut self, answer: &str) -> Vec<String> {
        let ready = self.wave();
        let wave: Vec<&str> = ready.iter().map(|step| step.id.as_str()).collect();
        let mut gained = vec![];
        for line in answer.lines() {
            let line = line.trim();
            let Some(rest) = line
                .get(..5)
                .filter(|prefix| prefix.eq_ignore_ascii_case("DONE:"))
                .and_then(|_| line.get(5..))
            else {
                continue;
            };
            for id in parse_ids(rest) {
                if wave.contains(&id.as_str()) && !self.done.contains(&id) && !gained.contains(&id)
                {
                    gained.push(id);
                }
            }
        }
        self.add_done(&gained);
        self.advance();
        gained
    }

    /// Rewrite what is left after a stagnation episode, up to two times per task. Finished steps
    /// are kept, and `AwaitPerson` ends planning so the run asks a person instead (F5, K9).
    pub(crate) fn stagnated(&mut self, progress: Stagnation, step: &str) -> Option<Vec<Step>> {
        match progress {
            Stagnation::None | Stagnation::AwaitPerson(_) => None,
            Stagnation::Replan(_) => {
                if self.replans >= MAX_REPLANS {
                    return None;
                }
                let trigger = Trigger::FailedTwice {
                    step: step.to_string(),
                };
                let left = replan(self.plan.as_ref()?, &self.done, &trigger);
                self.replans += 1;
                self.trigger = Some(trigger);
                Some(left)
            }
        }
    }

    /// The raw plan text, so the caller can write the working file and append a `plan:` event.
    pub(crate) fn plan_text(&self) -> Option<&str> {
        self.plan.as_ref().map(|_| self.text.as_str())
    }

    /// The ids of all steps confirmed done so far.
    pub(crate) fn done(&self) -> &[String] {
        &self.done
    }

    /// The active milestone's id.
    pub(crate) fn milestone(&self) -> &str {
        &self.milestone
    }

    /// How many rewrites of the remaining steps have happened.
    pub(crate) fn replans(&self) -> usize {
        self.replans
    }

    /// The trigger of the latest rewrite, if any.
    pub(crate) fn trigger(&self) -> Option<&Trigger> {
        self.trigger.as_ref()
    }

    /// Adopt an already validated plan from a `plan:` event, without knowing the offered tools.
    fn accept(&mut self, text: &str) {
        let Ok(plan) = parse(text.trim()) else {
            return;
        };
        self.text = text.trim().to_string();
        self.milestone = plan
            .milestones
            .first()
            .map_or_else(String::new, |m| m.id.clone());
        self.plan = Some(plan);
        self.done.clear();
        self.replans = 0;
        self.trigger = None;
    }

    fn add_done(&mut self, ids: &[String]) {
        for id in ids {
            if !self.done.contains(id) {
                self.done.push(id.clone());
            }
        }
    }

    fn has_milestone(&self, id: &str) -> bool {
        self.plan
            .as_ref()
            .is_some_and(|plan| plan.milestones.iter().any(|m| m.id == id))
    }

    /// Move to the next milestone that still has unfinished steps.
    fn advance(&mut self) {
        let Some(plan) = &self.plan else {
            return;
        };
        let current_done = plan
            .milestones
            .iter()
            .find(|m| m.id == self.milestone)
            .is_some_and(|m| m.steps.iter().all(|step| self.done.contains(&step.id)));
        if !current_done {
            return;
        }
        let next = plan
            .milestones
            .iter()
            .skip_while(|m| m.id != self.milestone)
            .skip(1)
            .find(|m| m.steps.iter().any(|step| !self.done.contains(&step.id)));
        if let Some(next) = next {
            self.milestone = next.id.clone();
        }
    }
}

/// An append-only event naming the plan's text (K8).
pub(crate) fn plan_event(text: &str) -> Event {
    state_event(format!("{PLAN} {}", text.trim()))
}

/// An append-only event naming the ids confirmed done in one wave (K8).
pub(crate) fn done_event(ids: &[String]) -> Event {
    state_event(format!("{DONE}{}", ids.join(",")))
}

/// An append-only event naming the active milestone (K8).
pub(crate) fn milestone_event(id: &str) -> Event {
    state_event(format!("{MILESTONE}{id}"))
}

/// An append-only event naming how many rewrites have happened (K8).
pub(crate) fn replans_event(n: usize) -> Event {
    state_event(format!("{REPLANS}{n}"))
}

/// An append-only event naming the trigger of a rewrite (K8).
pub(crate) fn trigger_event(trigger: &Trigger) -> Event {
    let detail = match trigger {
        Trigger::FailedTwice { step } => format!("{TRIGGER}failed_twice:{step}"),
        Trigger::Contradicted { step } => format!("{TRIGGER}contradicted:{step}"),
        Trigger::GoalChanged => format!("{TRIGGER}goal_changed"),
    };
    state_event(detail)
}

fn state_event(detail: String) -> Event {
    Event {
        kind: EventKind::State,
        step: "plan".into(),
        detail,
        at: crate::clock::now(),
    }
}

/// Ids separated by commas or whitespace, trimmed.
fn parse_ids(text: &str) -> Vec<String> {
    text.split(|c: char| c == ',' || c.is_whitespace())
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

/// The trigger named by a `trigger:` event's rest.
fn parse_trigger(text: &str) -> Option<Trigger> {
    match text.trim() {
        "goal_changed" => Some(Trigger::GoalChanged),
        rest => match rest.split_once(':') {
            Some(("failed_twice", step)) if !step.trim().is_empty() => Some(Trigger::FailedTwice {
                step: step.trim().to_string(),
            }),
            Some(("contradicted", step)) if !step.trim().is_empty() => {
                Some(Trigger::Contradicted {
                    step: step.trim().to_string(),
                })
            }
            _ => None,
        },
    }
}

#[cfg(test)]
#[path = "drive_tests.rs"]
mod tests;
