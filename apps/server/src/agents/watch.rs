//! What an agent's run shows, and how its approvals read. Its calls go to its own view in the
//! interface (the person switches to it) and, as one line each, under the call running in the
//! main session; its turns count in the trace and in `--json` as the task's. Its approvals name
//! it, so the person knows which agent asks.

use std::sync::atomic::{AtomicUsize, Ordering};

use agent::observer::Observer;
use contracts::chat::{Ending, ToolCall, Usage, Words};
use contracts::gate::{Effect, Gate, Verdict};
use contracts::pace::Pace;
use contracts::tool::{ToolError, ToolOutput, ToolSpec};

use super::kit::PATCH;
use crate::output::{Output, Written, logged};
use crate::server::label::{label, works_on};
use protocol::Event;

/// Watches one agent's run.
pub(crate) struct Watch<'a> {
    pub output: &'a Output,
    /// Its session id: where the interface shows it.
    pub id: &'a str,
    pub name: &'a str,
    /// The words of its reply being written, sent to its view.
    pub written: Written,
    /// How many patches it has made.
    pub patches: AtomicUsize,
}

impl Watch<'_> {
    /// Send `event` to the agent's view.
    pub(crate) fn show(&self, event: Event) {
        if let Some(ui) = self.output.ui() {
            ui.for_lane(self.id).send(event);
        }
    }
}

impl Words for Watch<'_> {
    fn more(&self, text: &str) {
        self.written.more(text, |event| self.show(event));
    }

    fn thought(&self, text: &str) {
        self.written.thought(text, |event| self.show(event));
    }

    fn pace(&self, pace: Pace) {
        self.written.pace(pace, |event| self.show(event));
    }

    fn again(&self) {
        self.written.again(|event| self.show(event));
    }

    fn waits(&self, why: &str, pause: std::time::Duration) {
        logged::waits(self.id, why, pause);
        Written::waits(why, pause, |event| self.show(event));
    }
}

impl Observer for Watch<'_> {
    fn words(&self) -> &dyn Words {
        self
    }

    fn call(&self, call: &ToolCall) {
        logged::call(self.id, call);
        self.output.recorded_call(self.name, call);
        self.show(Event::Call {
            call: call.id.clone(),
            name: call.name.clone(),
            label: label(&call.name, &call.arguments),
            on: works_on(&call.name, &call.arguments),
        });
    }

    fn result(&self, call: &ToolCall, outcome: &Result<ToolOutput, ToolError>) {
        if call.name == PATCH && outcome.is_ok() {
            self.patches.fetch_add(1, Ordering::SeqCst);
        }
        logged::result(self.id, call, outcome);
        self.output.recorded_result(self.name, call, outcome);
        let label = label(&call.name, &call.arguments);
        // Said once it is done, as it reads (`scout: Ran cargo test`): not while it runs still.
        let what = format!("{} {}", label.done, label.subject);
        self.output
            .substep(format!("{}: {}", self.name, what.trim()));
        self.show(Event::Result {
            call: call.id.clone(),
            name: call.name.clone(),
            label,
            outcome: crate::server::wire::outcome(outcome),
        });
    }

    fn said(&self, text: &str) {
        logged::said(self.id, text);
        self.output.recorded_said(self.name, text);
        self.show(Event::Answer(text.to_string()));
    }

    fn thought(&self, text: &str) {
        self.output.recorded_thought(self.name, text);
    }

    fn offered(&self, system: &str, context: &str, tools: &[ToolSpec]) {
        self.output
            .recorded_offered(self.name, system, context, tools);
    }

    fn told(&self, text: &str) {
        self.output.recorded_told(self.name, text);
    }

    fn ended(&self, ending: Ending) {
        self.output.recorded_ended(self.name, ending);
    }

    fn turn(&self, usage: &Usage) {
        logged::turn(self.id, usage);
        self.written.over(|event| self.show(event));
        self.show(Event::Spent(usage.input_tokens + usage.output_tokens));
        if let Some(miss) = self.output.turn_by(self.name, usage) {
            self.show(Event::Note(miss));
        }
    }

    fn summing_up(&self) {
        self.written.summing_up(|event| self.show(event));
    }

    fn fitted(&self, report: &agent::history::Report) {
        self.written.over(|event| self.show(event));
        let note = self.output.fitted_by(self.name, report);
        self.show(Event::Note(note));
    }
}

/// The gate as an agent asks it: each effect's summary starts with the agent's name.
pub(crate) struct Labeled<'a> {
    pub inner: &'a dyn Gate,
    pub label: String,
}

impl Gate for Labeled<'_> {
    fn check(&self, effect: Effect) -> Verdict {
        let summary = format!("[agent {}] {}", self.label, effect.summary);
        self.inner.check(Effect {
            summary: &summary,
            ..effect
        })
    }
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
