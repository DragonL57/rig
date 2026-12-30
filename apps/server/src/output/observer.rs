//! [`Output`] as the agent's [`Observer`]: each call, its result, the model's turns, what it said.
//! The interface is told each as an event; so is the trace, which the interface's code draws.

use agent::observer::Observer;
use contracts::chat::{Ending, ToolCall, Usage, Words};
use contracts::pace::Pace;
use contracts::tool::{ToolError, ToolOutput, ToolSpec};
use std::fmt::Write as _;
use std::time::Duration;

use super::{Output, Written, human, json, logged, told};
use crate::printable;
use crate::server::label::{doing, label, works_on};
use crate::server::wire;
use crate::sync::lock;
use protocol::Event;

impl Observer for Output {
    fn words(&self) -> &dyn Words {
        self
    }

    fn offered(&self, system: &str, context: &str, tools: &[ToolSpec]) {
        self.recorded_offered("", system, context, tools);
    }

    fn told(&self, text: &str) {
        self.recorded_told("", text);
    }

    fn ended(&self, ending: Ending) {
        self.recorded_ended("", ending);
    }

    fn call(&self, call: &ToolCall) {
        logged::call(&self.who(), call);
        self.recorded_call("", call);
        let label = label(&call.name, &call.arguments);
        let step = contracts::history::Step {
            what: call.name.clone(),
            detail: printable::cut(&doing(&label), 120),
            at_ms: self.millis(),
            ..Default::default()
        };
        lock(&self.done).push((call.id.clone(), step));
        let event = Event::Call {
            call: call.id.clone(),
            name: call.name.clone(),
            label,
            on: works_on(&call.name, &call.arguments),
        };
        if let Some(ui) = &self.ui {
            return ui.send(event);
        }
        if self.json {
            self.event(&json::call(call, self.millis()));
        }
        self.draw(&event);
    }

    fn result(&self, call: &ToolCall, outcome: &Result<ToolOutput, ToolError>) {
        logged::result(&self.who(), call, outcome);
        self.recorded_result("", call, outcome);
        let now = self.millis();
        let mut done = lock(&self.done);
        if let Some((_, step)) = done.iter_mut().rev().find(|(id, _)| *id == call.id) {
            step.ms = now.saturating_sub(step.at_ms);
            step.failed = outcome.is_err();
        }
        drop(done);
        let event = Event::Result {
            call: call.id.clone(),
            name: call.name.clone(),
            label: label(&call.name, &call.arguments),
            outcome: wire::outcome(outcome),
        };
        if let Some(ui) = &self.ui {
            return ui.send(event);
        }
        if self.json {
            self.event(&json::result(call, outcome, self.millis()));
        }
        self.draw(&event);
    }

    // `--json` has no event for it: the events are a contract, changed only with the schema.
    fn said(&self, text: &str) {
        logged::said(&self.who(), text);
        self.recorded_said("", text);
        let said = Event::Answer(text.to_string());
        if let Some(ui) = &self.ui {
            return ui.send(said);
        }
        self.draw(&said);
    }

    fn thought(&self, text: &str) {
        self.recorded_thought("", text);
    }

    fn summing_up(&self) {
        match &self.ui {
            Some(ui) => self.written.summing_up(|event| ui.send(event)),
            None => self.note("✻ Summing up the conversation so far\n"),
        }
    }

    fn fitted(&self, report: &agent::history::Report) {
        // A summary that never came leaves its reply open.
        if let Some(ui) = &self.ui {
            self.written.over(|event| ui.send(event));
        }
        if self.json && report.before > 0 {
            self.event(&json::compacted(report, self.millis()));
        }
        let note = self.fitted_by("", report);
        self.note(&note);
    }

    fn turn(&self, usage: &Usage) {
        logged::turn(&self.who(), usage);
        if let Some(ui) = &self.ui {
            self.written.over(|event| ui.send(event));
        }
        if let Some(miss) = self.turn_by("", usage) {
            self.note(&miss);
        }
        // A lane's tokens: its agents' turns count in their own lane.
        if let Some(ui) = &self.ui {
            ui.send(Event::Spent(usage.input_tokens + usage.output_tokens));
        }
        if self.json {
            self.event(&json::turn(usage, self.millis()));
        }
        // With `-v`, in a session too: the line itself reaches the interface as a note.
        if self.verbose {
            let line = Event::Note(human::turn(usage));
            match &self.ui {
                Some(ui) => ui.send(line),
                None => self.draw(&line),
            }
        }
    }
}

/// The words reach the interface alone: the trace, stdout and `--json` keep the answer whole.
impl Words for Output {
    fn more(&self, text: &str) {
        if let Some(ui) = &self.ui {
            self.written.more(text, |event| ui.send(event));
        }
    }

    fn thought(&self, text: &str) {
        if let Some(ui) = &self.ui {
            self.written.thought(text, |event| ui.send(event));
        }
    }

    fn pace(&self, pace: Pace) {
        if let Some(ui) = &self.ui {
            self.written.pace(pace, |event| ui.send(event));
        }
    }

    fn again(&self) {
        if let Some(ui) = &self.ui {
            self.written.again(|event| ui.send(event));
        }
    }

    fn waits(&self, why: &str, pause: Duration) {
        logged::waits(&self.who(), why, pause);
        match &self.ui {
            Some(ui) => Written::waits(why, pause, |event| ui.send(event)),
            None => self.note(&format!(
                "rig: {why}; asked again in {:.0?}\n",
                pause.max(Duration::from_secs(1))
            )),
        }
    }
}

impl Output {
    /// A model turn of `agent`'s (empty: the session's own), kept as a step of the task and
    /// counted in the session's spend; the note to show when it missed the prompt cache.
    pub(crate) fn turn_by(&self, agent: &str, usage: &Usage) -> Option<String> {
        let spent = contracts::history::Spent::from(usage);
        let at_ms = self.millis().saturating_sub(usage.millis);
        // The streams' clock is the wall's: a pause between tasks counts.
        let begun = crate::clock::now_ms().saturating_sub(usage.millis);
        let miss = lock(&self.streams).request(agent, &usage.model, (begun, usage.millis), &spent);
        let mut detail = format!("{} in · {} out", usage.input_tokens, usage.output_tokens);
        if let Some(miss) = &miss {
            let _ = write!(detail, " · cache missed: {}", miss.cause.words());
        }
        let step = contracts::history::Step {
            what: "model".into(),
            detail,
            agent: agent.to_string(),
            model: usage.model.clone(),
            at_ms,
            ms: usage.millis,
            failed: false,
            spent,
        };
        lock(&self.done).push((String::new(), step));
        self.record(agent, || {
            serde_json::json!({
                "kind": "turn",
                "model": usage.model,
                "input_tokens": usage.input_tokens,
                "cached_tokens": usage.cached_tokens,
                "written_tokens": usage.written_tokens,
                "output_tokens": usage.output_tokens,
                "cost": usage.cost,
                "ms": usage.millis,
            })
        });
        if let Some(atif) = &self.atif {
            atif.turn(agent, usage);
        }
        if agent.is_empty() {
            self.set_context_used(usage.input_tokens + usage.output_tokens);
        }
        self.spend(spent);
        // A new conversation's first request is no news.
        miss.filter(|miss| miss.cause != crate::spend::Cause::Cold)
            .map(|miss| crate::spend::noted(agent, &miss))
    }

    /// `agent`'s conversation was made less before its next request, as `report` says: kept as a
    /// step, so the miss that follows is told by its cause. The note to show.
    pub(crate) fn fitted_by(&self, agent: &str, report: &agent::history::Report) -> String {
        let sizes = match (report.before, report.after) {
            (0, _) => String::new(),
            (before, after) => {
                let said = crate::spend::short;
                format!(" ({} → {} tokens)", said(before), said(after))
            }
        };
        let said = format!("{report}{sizes}");
        lock(&self.streams).elided(agent);
        let step = contracts::history::Step {
            what: "elided".into(),
            detail: said.clone(),
            agent: agent.to_string(),
            at_ms: self.millis(),
            ..Default::default()
        };
        lock(&self.done).push((String::new(), step));
        self.record(
            agent,
            || serde_json::json!({"kind": "elided", "stages": said, "told": report.told}),
        );
        if let Some(atif) = &self.atif {
            atif.fitted(agent, &said);
        }
        let whose = match agent {
            "" => String::new(),
            agent => format!(" ({agent})"),
        };
        format!("✻ Made room in the conversation{whose}: {said}\n")
    }

    /// What `agent`'s model is given before its goal, for the ATIF trajectory.
    pub(crate) fn recorded_offered(
        &self,
        agent: &str,
        system: &str,
        context: &str,
        tools: &[ToolSpec],
    ) {
        if let Some(atif) = &self.atif {
            atif.offered(agent, system, context, tools);
        }
    }

    /// What the run told `agent`'s model between turns, for the ATIF trajectory.
    pub(crate) fn recorded_told(&self, agent: &str, text: &str) {
        if let Some(atif) = &self.atif {
            atif.told(agent, text);
        }
    }

    /// How `agent`'s last reply ended, for the ATIF trajectory.
    pub(crate) fn recorded_ended(&self, agent: &str, ending: Ending) {
        if let Some(atif) = &self.atif {
            atif.ended(agent, ending);
        }
    }

    /// Reasoning text of `agent`'s turn, for the ATIF trajectory.
    pub(crate) fn recorded_thought(&self, agent: &str, text: &str) {
        if let Some(atif) = &self.atif {
            atif.thought(agent, text);
        }
    }

    /// Words `agent` said in a turn, in the record and ATIF trajectory.
    pub(crate) fn recorded_said(&self, agent: &str, text: &str) {
        self.record(agent, || serde_json::json!({"kind": "said", "text": text}));
        if let Some(atif) = &self.atif {
            atif.said(agent, text);
        }
    }

    /// A call of `agent`'s in the record, its arguments as the model wrote them.
    pub(crate) fn recorded_call(&self, agent: &str, call: &ToolCall) {
        self.record(agent, || {
            serde_json::json!({
                "kind": "call", "id": call.id, "name": call.name, "arguments": call.arguments,
            })
        });
        if let Some(atif) = &self.atif {
            atif.call(agent, call);
        }
    }

    /// What a call of `agent`'s came to in the record, whole, as the model read it.
    pub(crate) fn recorded_result(
        &self,
        agent: &str,
        call: &ToolCall,
        outcome: &Result<ToolOutput, ToolError>,
    ) {
        self.record(agent, || {
            serde_json::json!({
                "kind": "result", "id": call.id, "name": call.name, "content": told(outcome),
                "failed": outcome.is_err(),
            })
        });
        if let Some(atif) = &self.atif {
            atif.result(agent, call, outcome);
        }
    }
}
