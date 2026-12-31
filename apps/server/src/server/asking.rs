//! The `ask` tool's person, answered in the interface: a question with its options and a line
//! for the person's own words. A stop closes the question open.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use contracts::person::{Person, Question, Reply};

use super::Ui;

pub(crate) struct UiPerson<'a> {
    pub ui: Ui,
    pub stopped: &'a (dyn Fn() -> bool + Sync),
    /// Told how long the person took, so it does not count toward the time limit.
    pub waited: &'a (dyn Fn(Duration) + Sync),
    /// The person this interface is: one question at a time (`gate::one_question`).
    pub asking: &'a Mutex<()>,
}

impl Person for UiPerson<'_> {
    /// Each question in turn, unless the task is stopped or nobody is to be asked; the time the
    /// person took is told to `waited`. A question skipped is an empty answer.
    fn ask(&self, questions: &[Question]) -> Reply {
        if (self.stopped)() {
            return Reply::Stopped;
        }
        let asked = Instant::now();
        let _asking = crate::gate::one_question(self.asking);
        let mut answers = Vec::with_capacity(questions.len());
        for at in 0..questions.len() {
            if (self.stopped)() {
                break;
            }
            let answer = self.ui.question(questions, at, self.stopped);
            answers.push(answer.unwrap_or_default());
        }
        (self.waited)(asked.elapsed());
        match (self.stopped)() {
            true => Reply::Stopped,
            false => Reply::Answers(answers),
        }
    }
}

#[cfg(test)]
#[path = "asking_tests.rs"]
mod tests;
