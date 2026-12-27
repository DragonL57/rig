//! A streamed chat completion (`stream: true`), put back together as the completion a host sends
//! whole: every event's deltas, in order. Streamed, a reply the output limit cut off keeps what
//! its last call wrote; sent whole, that call comes back with `{}` and its text is lost (B7).

use provider_kit::asking::Streamed;
use provider_kit::reading::Said;
use serde_json::{Map, Value, json};

use crate::chat::THOUGHT;

/// The completion `body`'s events make, as one sent whole; `None` when it holds no event (it is
/// not a stream). One that stops with neither a reason to finish nor `[DONE]` is a connection that
/// closed on the way, and one that finished with `error` a reply its host gave up: neither is an
/// answer.
pub(crate) fn assembled(body: &str) -> Option<Streamed> {
    let mut events = provider_kit::sse::events(body).peekable();
    events.peek()?;
    let mut whole = Whole::default();
    for mut event in events {
        // A `null` one is none: a compatible host may send it beside the deltas.
        if let Some(error) = event.get_mut("error").filter(|error| !error.is_null()) {
            return Some(Streamed::Failed {
                error: error.take(),
                written: whole.written(),
            });
        }
        whole.take(&event);
    }
    let gave_up = whole.finish.as_ref().is_some_and(|why| why == "error");
    if gave_up || (whole.finish.is_none() && !body.lines().any(done)) {
        return Some(Streamed::Cut);
    }
    Some(Streamed::Whole(whole.completion()))
}

/// Whether `line` is the event that ends a stream.
fn done(line: &str) -> bool {
    (line.strip_prefix("data:")).is_some_and(|data| data.trim() == "[DONE]")
}

/// The text an event of the stream carries, as it arrives: its content's delta, the answer's
/// words, or its reasoning's, from the first field the host writes it in; a call's is not read.
pub(crate) fn text(event: &Value) -> Option<Said<'_>> {
    let delta = event.pointer("/choices/0/delta")?;
    let words = delta["content"].as_str().filter(|text| !text.is_empty());
    let thought = || {
        THOUGHT
            .iter()
            .find_map(|field| delta[*field].as_str().filter(|text| !text.is_empty()))
    };
    let called = || delta["tool_calls"].is_array().then_some(Said::Unread);
    words
        .map(Said::Words)
        .or_else(|| thought().map(Said::Thought))
        .or_else(called)
}

/// What the events said so far.
#[derive(Default)]
struct Whole {
    model: Option<Value>,
    provider: Option<Value>,
    content: String,
    /// Why the model would not answer, where it said so in the field of its own.
    refusal: String,
    /// Each reasoning field's text, by field, in the order they came.
    thought: Vec<(&'static str, String)>,
    /// The reasoning's parts, each whole again (`reasoning_details`).
    details: Vec<Value>,
    calls: Vec<Call>,
    finish: Option<Value>,
    usage: Option<Value>,
    /// llama.cpp's own count of the reply: what of the prompt it took from its cache, and how fast
    /// it read the rest and wrote.
    timings: Option<Value>,
}

/// One call as its deltas built it.
#[derive(Default)]
struct Call {
    index: Option<u64>,
    id: String,
    name: String,
    arguments: String,
    /// What the host has sent back with it as it came (`carry`: Gemini's thought signature).
    extra: Option<Value>,
}

impl Whole {
    /// Whether the model wrote anything yet: words, reasoning or a call.
    fn written(&self) -> bool {
        !self.content.is_empty()
            || !self.refusal.is_empty()
            || self.thought.iter().any(|(_, text)| !text.is_empty())
            || !self.details.is_empty()
            || !self.calls.is_empty()
    }

    /// What one event adds: who served it, the usage, its choice's finish and deltas.
    fn take(&mut self, event: &Value) {
        for (field, kept) in [("model", &mut self.model), ("provider", &mut self.provider)] {
            if kept.is_none()
                && let Some(value) = event.get(field).filter(|value| value.is_string())
            {
                *kept = Some(value.clone());
            }
        }
        if let Some(usage) = event.get("usage").filter(|usage| usage.is_object()) {
            self.usage = Some(usage.clone());
        }
        if let Some(timings) = event.get("timings").filter(|timings| timings.is_object()) {
            self.timings = Some(timings.clone());
        }
        let Some(choice) = event.pointer("/choices/0") else {
            return;
        };
        if let Some(finish) = choice.get("finish_reason").filter(|f| f.is_string()) {
            self.finish = Some(finish.clone());
        }
        let delta = &choice["delta"];
        self.content
            .push_str(delta["content"].as_str().unwrap_or(""));
        self.refusal
            .push_str(delta["refusal"].as_str().unwrap_or(""));
        for field in THOUGHT {
            if let Some(text) = delta[field].as_str().filter(|text| !text.is_empty()) {
                self.thought(field).push_str(text);
            }
        }
        for part in delta["reasoning_details"].as_array().into_iter().flatten() {
            self.detail(part);
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            self.call(call);
        }
    }

    fn thought(&mut self, field: &'static str) -> &mut String {
        let at = match self.thought.iter().position(|(name, _)| *name == field) {
            Some(at) => at,
            None => {
                self.thought.push((field, String::new()));
                self.thought.len() - 1
            }
        };
        &mut self.thought[at].1
    }

    /// A part of the reasoning: the text of one with its index (and kind) goes on that one's,
    /// its other fields (the signature that comes last) are set on it.
    fn detail(&mut self, part: &Value) {
        let Some(fields) = part.as_object() else {
            return;
        };
        // Parts are one only by their index: two with none (signed parts of parallel calls) are
        // two, and joined their data would be one corrupt value.
        let same = |kept: &&mut Value| {
            !part["index"].is_null()
                && kept["index"] == part["index"]
                && kept["type"] == part["type"]
        };
        let Some(kept) = self
            .details
            .iter_mut()
            .find(same)
            .and_then(Value::as_object_mut)
        else {
            self.details.push(part.clone());
            return;
        };
        for (name, value) in fields {
            match (kept.get_mut(name), value) {
                (Some(Value::String(text)), Value::String(more))
                    if matches!(name.as_str(), "text" | "summary" | "data") =>
                {
                    text.push_str(more);
                }
                _ => {
                    kept.insert(name.clone(), value.clone());
                }
            }
        }
    }

    /// A piece of a call: more of the last one with its index and its id, where it says them, or
    /// the start of another. The index alone does not tell two calls apart (Gemini's endpoint
    /// gives each the same), nor does an id begin a call by being there (some hosts repeat it, and
    /// the name, with every piece).
    fn call(&mut self, delta: &Value) {
        let index = delta["index"].as_u64();
        let id = delta["id"].as_str().filter(|id| !id.is_empty());
        let same = |call: &Call| {
            (index.is_none() || call.index == index)
                && id.is_none_or(|id| call.id.is_empty() || call.id == id)
        };
        let at = self.calls.iter().rposition(same).unwrap_or_else(|| {
            self.calls.push(Call {
                index,
                ..Call::default()
            });
            self.calls.len() - 1
        });
        let call = &mut self.calls[at];
        if let Some(id) = id {
            call.id = id.to_string();
        }
        let function = &delta["function"];
        if let Some(name) = function["name"].as_str().filter(|name| *name != call.name) {
            call.name.push_str(name);
        }
        call.arguments
            .push_str(function["arguments"].as_str().unwrap_or(""));
        if let Some(extra) = delta.get("extra_content").filter(|extra| !extra.is_null()) {
            call.extra = Some(extra.clone());
        }
    }

    fn completion(self) -> Value {
        let mut message = Map::new();
        message.insert("role".into(), json!("assistant"));
        let content = Some(self.content).filter(|content| !content.is_empty());
        message.insert("content".into(), json!(content));
        if !self.refusal.is_empty() {
            message.insert("refusal".into(), json!(self.refusal));
        }
        for (field, text) in self.thought {
            message.insert(field.into(), json!(text));
        }
        if !self.details.is_empty() {
            message.insert("reasoning_details".into(), json!(self.details));
        }
        if !self.calls.is_empty() {
            let calls: Vec<Value> = (self.calls.into_iter())
                .map(|call| {
                    let mut whole = json!({"id": call.id, "type": "function",
                        "function": {"name": call.name, "arguments": call.arguments}});
                    if let Some(extra) = call.extra {
                        whole["extra_content"] = extra;
                    }
                    whole
                })
                .collect();
            message.insert("tool_calls".into(), json!(calls));
        }
        let mut whole = json!({"choices": [{"index": 0, "message": message,
            "finish_reason": self.finish}]});
        for (field, value) in [
            ("model", self.model),
            ("provider", self.provider),
            ("usage", self.usage),
            ("timings", self.timings),
        ] {
            if let Some(value) = value {
                whole[field] = value;
            }
        }
        whole
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
