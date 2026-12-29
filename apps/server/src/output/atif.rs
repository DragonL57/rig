//! `--atif FILE`: writes the run's trajectory in ATIF-v1.6 JSON (Agent Trajectory Interchange
//! Format) after every step, atomically (temp file + rename), so a run stopped on timeout still
//! leaves a readable `trajectory.json`. Everything the model was given and told is in it: the
//! system prompt and the tools, each message the run added between turns, each reply's reasoning
//! (its tokens apart where the provider counts them), calls, results, why it ended and who served
//! it; subagents under `subagent_trajectories`, linked from the call that started them; and how
//! the run ended. Nothing is left out of the record, so an elision of the model's context is
//! marked as one (`context_management`), never as history not recorded.

mod schema;
mod track;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use contracts::chat::{Ending, ToolCall, Usage};
use contracts::tool::{Input, ToolError, ToolOutput, ToolSpec};
use serde_json::{Value, json};

use self::schema::{Call, Metrics, Observation, Observed, Source};
use self::track::State;
use super::{Start, Summary, told};
use crate::sync::lock;

/// Stateful ATIF-v1.6 writer owned by [`super::Output`].
pub(super) struct Atif {
    path: PathBuf,
    state: Mutex<State>,
}

impl Atif {
    pub(super) fn new(path: PathBuf) -> Self {
        Self {
            path,
            state: Mutex::default(),
        }
    }

    pub(super) fn started(&self, start: &Start) {
        self.update(|state| {
            state.session = start.session.to_string();
            state.root.model = start.model.to_string();
            state.root.push(Source::User, start.goal);
        });
    }

    /// What the main agent is given before its goal: kept once (a session's later tasks get the
    /// same), the context the app says as the step before the goal.
    pub(super) fn offered(&self, agent: &str, system: &str, context: &str, tools: &[ToolSpec]) {
        if !agent.is_empty() {
            return;
        }
        self.update(|state| {
            if !state.system.is_empty() {
                return;
            }
            state.system = system.to_string();
            state.tools = tools.iter().map(definition).collect();
            if !context.is_empty() {
                let at = state.root.steps.len().saturating_sub(1);
                let step = state
                    .root
                    .push(Source::System, &format!("<context>\n{context}\n</context>"));
                step.extra.insert("origin".into(), json!("context"));
                // Before the goal, as the model reads them.
                let steps = &mut state.root.steps;
                let context = steps.remove(steps.len() - 1);
                steps.insert(at, context);
                for (i, step) in steps.iter_mut().enumerate() {
                    step.step_id = i + 1;
                }
            }
        });
    }

    /// A message the run added between the model's turns.
    pub(super) fn told(&self, agent: &str, text: &str) {
        self.update(|state| {
            let step = state.track(agent).push(Source::System, text);
            step.extra.insert("origin".into(), json!("harness"));
        });
    }

    pub(super) fn thought(&self, agent: &str, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        let mut state = lock(&self.state);
        state.track(agent).pending_thought = Some(text.to_string());
    }

    /// A turn's step, written with how its reply ended: [`ended`](Self::ended) always follows.
    pub(super) fn turn(&self, agent: &str, usage: &Usage) {
        let mut state = lock(&self.state);
        let track = state.track(agent);
        if track.model.is_empty() {
            track.model.clone_from(&usage.model);
        }
        let reasoning = track.pending_thought.take();
        let step = track.push(Source::Agent, "");
        step.model_name = Some(usage.model.clone());
        step.reasoning_content = reasoning;
        step.llm_call_count = Some(1);
        step.metrics = Some(Metrics {
            prompt_tokens: usage.input_tokens,
            completion_tokens: usage.output_tokens,
            cached_tokens: usage.cached_tokens,
            cost_usd: (usage.cost > 0.0).then_some(usage.cost),
            extra: (usage.reasoning_tokens).map(|tokens| json!({"reasoning_tokens": tokens})),
        });
        if !usage.provider.is_empty() {
            step.extra.insert("provider".into(), json!(usage.provider));
        }
    }

    /// How the last turn's reply ended: `length` when the output limit cut it, else `stop`
    /// (`tool_calls` once its calls come).
    pub(super) fn ended(&self, agent: &str, ending: Ending) {
        let reason = match ending {
            Ending::Cut => "length",
            Ending::Whole => "stop",
        };
        self.update(|state| {
            if let Some(step) = state.track(agent).last_agent() {
                step.extra.insert("stop_reason".into(), json!(reason));
            }
        });
    }

    pub(super) fn said(&self, agent: &str, text: &str) {
        if text.is_empty() {
            return;
        }
        self.update(|state| {
            let step = state.track(agent).agent_step();
            if !step.message.is_empty() {
                step.message.push('\n');
            }
            step.message.push_str(text);
        });
    }

    pub(super) fn call(&self, agent: &str, call: &ToolCall) {
        self.update(|state| {
            state.track(agent).call(Call {
                tool_call_id: call.id.clone(),
                function_name: call.name.clone(),
                arguments: object_args(&call.arguments),
            });
        });
    }

    pub(super) fn result(
        &self,
        agent: &str,
        call: &ToolCall,
        outcome: &Result<ToolOutput, ToolError>,
    ) {
        self.update(|state| {
            let mut entry = Observed {
                source_call_id: call.id.clone(),
                content: told(outcome).to_string(),
                subagent_trajectory_ref: vec![],
                extra: outcome.is_err().then(|| json!({"is_error": true})),
            };
            if call.name == crate::agents::spec::NAME && outcome.is_ok() {
                state.link(&mut entry);
            }
            let track = state.track(agent);
            let index = (track.steps.iter())
                .rposition(|s| s.tool_calls.iter().any(|c| c.tool_call_id == call.id))
                .or_else(|| track.steps.iter().rposition(|s| s.source == Source::Agent));
            if let Some(step) = index.and_then(|i| track.steps.get_mut(i)) {
                step.observation
                    .get_or_insert_with(|| Observation { results: vec![] })
                    .results
                    .push(entry);
            }
        });
    }

    /// The conversation came to its size and was made less for its next request: every step stays in
    /// the record, so this is a context management step, not a gap.
    pub(super) fn fitted(&self, agent: &str, stages: &str) {
        self.update(|state| {
            let note = format!("Context elided for the model's next request: {stages}");
            let step = state.track(agent).push(Source::System, &note);
            let managed = json!({"type": "compaction", "stages": stages, "recorded": "whole"});
            step.extra.insert("context_management".into(), managed);
        });
    }

    pub(super) fn completed(&self, summary: &Summary) {
        self.update(|state| {
            if !summary.answer.trim().is_empty()
                && let Some(step) = state.root.last_agent()
                && step.message.is_empty()
            {
                step.message = summary.answer.to_string();
            }
            let mut end = json!({"status": summary.status, "exit_code": summary.code});
            if let Some(error) = summary.error {
                end["status"] = json!("error");
                end["error_type"] = json!(format!("rig.{}", summary.status));
                end["message"] = json!(error);
            }
            state.end = Some(end);
        });
    }

    fn update(&self, mutate: impl FnOnce(&mut State)) {
        let mut state = lock(&self.state);
        mutate(&mut state);
        state.written += 1;
        let (serialized, written) = (state.serialize(), state.written);
        drop(state);
        match serialized {
            Ok(text) => flush(&self.path, written, &text),
            Err(error) => log::warn!("--atif: step {written} not written: {error}"),
        }
    }
}

/// A tool as the model is offered it: a function and its parameters, or a tool of free text.
fn definition(spec: &ToolSpec) -> Value {
    let (name, description) = (&spec.name, &spec.description);
    match &spec.input {
        Input::Json(parameters) => json!({"type": "function",
            "function": {"name": name, "description": description, "parameters": parameters}}),
        Input::Text(_) => json!({"type": "custom", "name": name, "description": description}),
    }
}

/// ATIF requires `tool_calls[].arguments` to be a JSON object; wrap plain-text tool inputs
/// (such as `apply_patch`) cleanly.
fn object_args(value: &Value) -> Value {
    match value {
        Value::Object(_) => value.clone(),
        other @ (Value::Null
        | Value::Bool(_)
        | Value::Number(_)
        | Value::String(_)
        | Value::Array(_)) => json!({"input": other}),
    }
}

/// Whether a trajectory can be kept at `path`: no folder itself, its folder made, and a file beside
/// it written and taken away again. Asked before the run, which would otherwise be paid for and
/// leave no record; why not, as the person reads it.
pub(crate) fn writable(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        return Err(format!(
            "{} cannot be written: it is a folder",
            path.display()
        ));
    }
    let probe = beside(path, "probe");
    let made = within(path)
        .and_then(|()| std::fs::write(&probe, ""))
        .and_then(|()| std::fs::remove_file(&probe));
    made.map_err(|error| format!("{} cannot be written: {error}", path.display()))
}

/// The folder `path` is in, made when it is missing.
fn within(path: &Path) -> std::io::Result<()> {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => std::fs::create_dir_all(parent),
        Some(_) | None => Ok(()),
    }
}

/// A file of this process beside `path`, named for what it is.
fn beside(path: &Path, what: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.{what}.tmp", std::process::id()));
    PathBuf::from(name)
}

/// Write `text` atomically to `path` via a sibling temp file of its own (snapshot `written`). A
/// write that fails never fails the task (as `record.rs`): the log says it, with the cause.
fn flush(path: &Path, written: u64, text: &str) {
    let tmp = beside(path, &written.to_string());
    let moved = within(path)
        .and_then(|()| std::fs::write(&tmp, format!("{text}\n")))
        .and_then(|()| std::fs::rename(&tmp, path));
    if let Err(error) = moved {
        log::warn!(
            "--atif {}: step {written} not written: {error}",
            path.display()
        );
        // Best effort: the temporary file may not exist.
        let _ = std::fs::remove_file(&tmp);
    }
}

#[cfg(test)]
#[path = "atif_tests.rs"]
mod tests;
