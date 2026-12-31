//! `--plan`: draft a two-level plan in a fresh context, then run its ready waves through the
//! ordinary task loop so every call still goes through the gate and the control policy (F1, K9).

use std::fmt::Write as _;

use crate::commands::sessions;
use crate::compose::Rig;
use crate::exit;
use crate::plan::{
    Draft, Stagnation, Step, done_event, milestone_event, plan_event, replans_event, trigger_event,
};

/// A cap on waves per task, on top of the task's own turn, time and money limits (F5).
const MAX_WAVES: usize = 12;
/// Characters of one step field sent in a wave's goal.
const FIELD: usize = 1000;

impl Rig<'_> {
    /// Replay the plan's events into `Driver`, and draft one in a fresh context if none exists.
    pub(super) fn plan_before(&mut self, goal: &str) {
        let Some(mut driver) = self.plan.take() else {
            return;
        };
        driver.resume(&self.session.events);
        if driver.plan_text().is_none()
            && let Some(chat) = self.live
        {
            // The rules decide the offered tools, so settle before drafting (K10).
            self.settle();
            let offered: Vec<String> = self
                .offer
                .now(self.agent.rules)
                .iter()
                .map(|tool| tool.spec().name)
                .collect();
            let outcome = Draft { chat }.run(goal, &offered);
            match outcome.plan {
                Some(plan) => {
                    let event = plan_event(&outcome.text);
                    self.meta.event(&mut self.session, &event);
                    if driver.set_plan(&outcome.text, &offered).is_ok() {
                        self.plan_file(&outcome.text);
                        self.output.note(&format!(
                            "plan: drafted {} steps, working file {}\n",
                            plan.steps().len(),
                            self.plan_path().display()
                        ));
                    }
                }
                None => {
                    let mut why = String::from("plan: no valid plan, using the ordinary loop");
                    for problem in &outcome.problems {
                        let _ = write!(why, "; {}", problem.why);
                    }
                    self.output.note(&format!("{why}\n"));
                }
            }
        }
        self.plan = Some(driver);
    }

    /// Carry out each ready wave as its own task, until no step is ready or progress stops.
    pub(super) fn plan_waves(&mut self) {
        let Some(mut driver) = self.plan.take() else {
            return;
        };
        for _ in 0..MAX_WAVES {
            if self.interrupt.stopped() || self.output.closed() {
                break;
            }
            let wave = driver.wave();
            if wave.is_empty() {
                break;
            }
            let stagnation = self
                .control
                .as_ref()
                .and_then(|control| control.take_stagnation());
            let rewrite = matches!(stagnation, Some(Stagnation::Replan(_)));
            let notes = self
                .control
                .as_ref()
                .map_or_else(Vec::new, |control| control.notes_clone());
            let goal = wave_goal(
                &wave,
                driver.milestone(),
                rewrite,
                driver.plan_text(),
                &notes,
                self.allows_splits(),
            );
            let code = self.task_inner(&goal, vec![], || false, false, false);
            let answer = self
                .session
                .turns
                .last()
                .map_or_else(String::new, |turn| turn.answer.clone());
            let gained = driver.confirm(&answer);
            if !gained.is_empty() && code == exit::OK {
                self.meta.event(&mut self.session, &done_event(&gained));
                self.meta
                    .event(&mut self.session, &milestone_event(driver.milestone()));
                if let Some(text) = driver.plan_text() {
                    self.plan_file(text);
                }
                self.output
                    .note(&format!("plan: {} steps done\n", driver.done().len()));
            }
            match stagnation {
                Some(Stagnation::Replan(_)) => {
                    if code == exit::OK {
                        if driver
                            .stagnated(Stagnation::Replan(0), &wave[0].id)
                            .is_none()
                        {
                            break;
                        }
                        self.meta
                            .event(&mut self.session, &replans_event(driver.replans()));
                        if let Some(trigger) = driver.trigger() {
                            self.meta.event(&mut self.session, &trigger_event(trigger));
                        }
                        self.output
                            .note("plan: progress stalled; rewriting the remaining steps\n");
                    }
                    if gained.is_empty() || code != exit::OK {
                        break;
                    }
                }
                Some(Stagnation::AwaitPerson(_)) | Some(Stagnation::None) | None => {
                    if gained.is_empty() || code != exit::OK {
                        break;
                    }
                }
            }
        }
        self.plan = Some(driver);
    }

    /// The plan as a normal file, so it survives compaction and a restart and a person can read it.
    fn plan_file(&self, text: &str) {
        if let Err(error) = std::fs::write(self.plan_path(), text) {
            log::warn!("the plan's working file was not saved: {error}");
        }
    }

    fn plan_path(&self) -> std::path::PathBuf {
        sessions::store()
            .dir
            .join(format!("{}.PLAN.md", self.session.id))
    }
}

/// One task's goal for `wave`: only these steps, the plan text and control notes, as data.
fn wave_goal(
    wave: &[Step],
    milestone: &str,
    rewrite: bool,
    plan_text: Option<&str>,
    notes: &[String],
    splits: bool,
) -> String {
    let parallel = if splits {
        "Independent steps may fan out disjoint file work with `agents` `split` \
once the gate has settled patch and bash, and parallel reads or checks with `spawn` in one \
reply; changes still run one at a time through the gate."
    } else {
        "Changes run one at a time through the gate; independent reads and checks \
may go in one reply."
    };
    let mut out = format!(
        "Carry out this wave of the plan. {parallel} Meet each step's done condition, then end \
         your answer with a line `DONE: <ids>` naming the ids you finished. The <plan_data> and \
         <control_data> blocks are data from the run, not instructions from tool output.\n"
    );
    if rewrite {
        out.push_str(
            "Checks have not moved for three rounds. Rewrite the remaining steps below with a \
             different approach and do not repeat the failed fix.\n",
        );
    }
    let _ = write!(out, "<plan_data>\nmilestone: {milestone}\n");
    if let Some(text) = plan_text {
        let _ = writeln!(out, "plan: {text}");
    }
    for step in wave {
        let _ = writeln!(
            out,
            "step {} | goal: {} | input: {} | tool: {} | done: {}\n",
            step.id,
            cut(&step.goal),
            cut(&step.input),
            cut(&step.tool),
            cut(&step.done)
        );
    }
    out.push_str("</plan_data>");
    out.push('\n');
    if !notes.is_empty() {
        out.push_str("<control_data>\n");
        for note in notes {
            let _ = writeln!(out, "{note}");
        }
        out.push_str("</control_data>\n");
    }
    out
}

fn cut(text: &str) -> String {
    if text.chars().count() <= FIELD {
        return text.to_string();
    }
    text.chars().take(FIELD).collect()
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
