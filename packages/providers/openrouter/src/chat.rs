//! The chat port over OpenAI's chat completions, with tool calling: OpenRouter's models, and any
//! provider's that speaks the same wire, each reply streamed. OpenRouter takes its own
//! `reasoning` object, a usage report with the cost and a session per conversation; the others
//! take `reasoning_effort` or a toggle of their own and say their usage in the stream, and
//! OpenAI's own API a prompt cache's key per conversation and its own name for the output limit.
//! Prompt-cache marks go to OpenRouter and to a plain host, for the models that take them.

use contracts::catalog::{Pdf, Selection};
use contracts::chat::{Calling, Chat, ChatError, Completion, Ending, Message, Request};
use contracts::tool::{Image, Media, Seen, ToolSpec, sent_back};
use serde_json::{Value, json};

use provider_kit::failure::ApiError;
use provider_kit::reading::{Piece, Reading};
use provider_kit::switch::Switch;
use provider_kit::waiting::Wait;
use provider_kit::window::room;

use crate::calls::{arrived, read_call};
use crate::client::{OpenRouter, Wire};
use crate::level;

/// A model `selection` names, over the chat completions `client` reaches.
pub struct ChatModel {
    pub client: OpenRouter,
    pub selection: Selection,
    /// How its level goes out where the host takes no `reasoning` object of OpenRouter's.
    pub switch: Switch,
    /// OpenRouter's own routing object (`provider`: `only`, `order`, `allow_fallbacks`…), sent as
    /// the person wrote it where the host is OpenRouter; another host would refuse the field.
    pub routing: Option<Value>,
}

impl Chat for ChatModel {
    fn complete(&self, request: Request) -> Result<Completion, ChatError> {
        let selection = &self.selection;
        let model = &selection.model().id;
        let mut body = body(self.client.wire(), selection, &request, self.switch);
        if let (Wire::OpenRouter, Some(routing)) = (self.client.wire(), &self.routing) {
            // Cloned: the body is handed over whole, and the next request sends it again.
            body["provider"] = routing.clone();
        }
        let shown = |piece: Piece<'_>| match piece {
            Piece::More(text) => request.words.more(text),
            Piece::Thought(text) => request.words.thought(text),
            Piece::Pace(pace) => request.words.pace(crate::usage::told(pace)),
            Piece::Again => request.words.again(),
        };
        let mut reading = Reading::new(crate::stream::text, &shown).paced(crate::usage::pace);
        let unwanted = || request.words.unwanted();
        let pausing = |why: &str, pause| {
            request
                .words
                .waits(&format!("{} {why}", self.client.name), pause)
        };
        let wait = Wait {
            until: request.deadline,
            unwanted: Some(&unwanted),
            pausing: Some(&pausing),
        };
        let (value, millis) = self
            .client
            .asked("/chat/completions", body, wait, &mut reading)
            .map_err(|error| {
                let said = format!("{} {error}", self.client.name);
                match error {
                    ApiError::Invalid(message) => ChatError::Invalid(message),
                    ApiError::Http(..) if error.too_long() => ChatError::TooLong(said),
                    ApiError::Http(..) if error.of_content() => ChatError::Refused(said),
                    ApiError::Auth(_) | ApiError::Http(..) | ApiError::Network(_) => {
                        ChatError::Unavailable(said)
                    }
                }
            })?;
        let mut completion = read(&value, model, millis)?;
        // A reasoning not seen as it came was written before what was.
        let unseen = (completion.usage.reasoning_tokens).filter(|_| completion.thought.is_none());
        (completion.usage).clocked(reading.clock(), unseen.unwrap_or(0));
        Ok(arrived(
            completion,
            request.tools,
            request.conversation.len(),
        ))
    }
}

/// The completion in a reply: its text or its refusal, its calls, the reasoning that goes back with
/// it, and the usage.
fn read(value: &Value, model: &str, millis: u64) -> Result<Completion, ChatError> {
    let message = value
        .pointer("/choices/0/message")
        .ok_or_else(|| ChatError::Invalid("no message in the completion".into()))?;
    // Who served it (OpenRouter routes a model to one of its hosts) and the calls as they came:
    // what a call that reached a tool malformed is traced back to.
    log::debug!(
        "{} served {}: {}",
        value["provider"].as_str().unwrap_or("the host"),
        value["model"].as_str().unwrap_or(model),
        message.get("tool_calls").unwrap_or(&Value::Null)
    );
    let calls = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .map(|calls| calls.iter().filter_map(read_call).collect())
        .unwrap_or_default();
    let content = message.get("content").unwrap_or(&Value::Null);
    let text = (content.as_str().map(str::to_string))
        .or_else(|| crate::carry::words(content))
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());
    let finish = value
        .pointer("/choices/0/finish_reason")
        .and_then(Value::as_str);
    if finish == Some("content_filter") {
        return Err(ChatError::Invalid(
            "the host withheld the reply (content filter)".into(),
        ));
    }
    Ok(Completion {
        text,
        calls,
        carried: crate::carry::carried(message, model).into_iter().collect(),
        thought: readable(message),
        // Blank, it declines nothing: the words beside it are an answer.
        refusal: (message["refusal"].as_str().map(str::to_string))
            .filter(|why| !why.trim().is_empty()),
        usage: crate::usage::read(value, model, millis),
        // `length`: the host's output limit stopped it, a call's arguments maybe midway.
        ending: match finish {
            Some("length") => Ending::Cut,
            _ => Ending::Whole,
        },
    })
}

/// The fields a host says its model's reasoning in, the first that holds some taken: a host may
/// say it twice, in two of them.
pub(crate) const THOUGHT: [&str; 3] = ["reasoning_content", "reasoning", "reasoning_text"];

/// The reasoning a message holds as text, from the first field that has some: none when it is only
/// sealed.
fn readable(message: &Value) -> Option<String> {
    THOUGHT.iter().find_map(|field| {
        let text = message.get(*field)?.as_str()?;
        (!text.trim().is_empty()).then(|| text.to_string())
    })
}

/// The request's body: OpenRouter's own fields, OpenAI's, or the plain ones any host takes.
fn body(host: Wire, selection: &Selection, request: &Request, switch: Switch) -> Value {
    let model = &selection.model().id;
    let messages = messages(host, selection, request);
    let limit = level::output(selection);
    // OpenAI's reasoning models refuse `max_tokens`; every chat model of its takes this one.
    let cap = match host {
        Wire::OpenAi => "max_completion_tokens",
        Wire::OpenRouter | Wire::Plain | Wire::Local => "max_tokens",
    };
    let mut body = json!({"model": model});
    // Only a model that takes levels is sent one: another may refuse the field.
    let levels = !selection.model().efforts.is_empty();
    // A plain host serving such a model (a proxy, a router) takes the marks as OpenRouter does;
    // one that refuses them is asked again without (`mend`).
    let marked = matches!(host, Wire::OpenRouter | Wire::Plain) && selection.model().marks;
    // Moved, not copied: `json!` of a value serializes a second tree of it.
    body["messages"] = Value::Array(if marked { cached(messages) } else { messages });
    match host {
        Wire::OpenRouter => {
            if levels {
                body["reasoning"] = level::reasoning(selection.effort());
            }
            body["usage"] = json!({"include": true});
            // It routes the requests of a session to one host, and has that host keep their cache
            // apart from the other sessions': all of llx's are one to it (C4).
            body["session_id"] = json!(name(request));
        }
        Wire::OpenAi | Wire::Plain | Wire::Local => {
            if levels {
                level::switched(&mut body, switch, selection.effort());
            }
        }
    }
    // Streamed on every host: a reply the output limit cuts off keeps what its last call wrote
    // (B7), and a long one is waited for while it keeps arriving, where one sent whole is silent
    // until it is ready and given up as a dead connection is. OpenRouter reports the usage as
    // its own field asks; any other host says it only in a stream asked for it.
    body["stream"] = json!(true);
    if host != Wire::OpenRouter {
        body["stream_options"] = json!({"include_usage": true});
    }
    // It says how far it is with the prompt, and how fast it reads and writes, as it does; one
    // that takes no such field is asked again without it (`mend`).
    if host == Wire::Local {
        body["return_progress"] = json!(true);
        body["timings_per_token"] = json!(true);
    }
    // OpenAI keeps the cache apart by the key.
    if host == Wire::OpenAi {
        body["prompt_cache_key"] = json!(name(request));
    }
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter().map(function).collect();
        body["tool_choice"] = match request.calling {
            Calling::Any => json!("auto"),
            Calling::Nothing => json!("none"),
            // Forced where OpenAI's own API takes it; elsewhere `auto`, the call asked for in
            // words (hosts refuse a named choice while their model thinks, or take only `auto`).
            Calling::Only(name) if host == Wire::OpenAi => {
                json!({"type": "function", "function": {"name": name}})
            }
            Calling::Only(_) => json!("auto"),
        };
        // Several calls in one turn: independent reads and searches cost one turn, not many.
        // The agent runs together only the calls whose tools allow it, the rest in order.
        body["parallel_tool_calls"] = json!(true);
    }
    body[cap] = json!(limit.min(room(selection.model().context, &body)));
    body
}

/// The name its cache goes by: OpenRouter's `session_id`, and OpenAI's prompt cache's key.
fn name(request: &Request) -> String {
    provider_kit::cache::key(request.rules())
}

/// The conversation in the wire format. A tool's message carries words alone on most hosts, so what
/// calls gave to see comes after all of their turn's answers, said to be theirs (C5).
fn messages(host: Wire, selection: &Selection, request: &Request) -> Vec<Value> {
    let model = selection.model();
    let pdf = match host {
        Wire::OpenRouter | Wire::OpenAi => Pdf::Taken,
        Wire::Plain | Wire::Local => Pdf::Refused,
    };
    let (mut all, mut parts) = (vec![], vec![]);
    for message in request.conversation {
        if !matches!(message, Message::ToolResult { .. }) {
            all.extend(given(&mut parts));
        }
        let mut out = wire(message, &model.id, request.tools);
        let (seen, unseen) = model.sees(message.seen(), pdf);
        if let (Value::String(content), false) = (&mut out["content"], unseen.is_empty()) {
            content.push_str(&unseen);
        }
        all.push(out);
        parts.extend(seen.into_iter().flat_map(shown));
    }
    all.extend(given(&mut parts));
    all
}

/// The message that holds the `parts` calls gave to see, taken out; none when there are none.
fn given(parts: &mut Vec<Value>) -> Option<Value> {
    if parts.is_empty() {
        return None;
    }
    let head = json!({"type": "text", "text": "What the calls above gave, not the person:"});
    let parts: Vec<Value> = std::iter::once(head).chain(parts.drain(..)).collect();
    Some(json!({"role": "user", "content": parts}))
}

/// What a call gave to see, under its name.
fn shown(seen: &Seen) -> [Value; 2] {
    let name = json!({"type": "text", "text": format!("{}:", seen.name)});
    let it = match &seen.media {
        Media::Picture(image) => picture_part(image),
        Media::Pdf(data) => json!({"type": "file", "file": {"filename": "document.pdf",
            "file_data": format!("data:application/pdf;base64,{data}")}}),
    };
    [name, it]
}

/// A message in the chat-completions wire format, for `model`: the reasoning another model wrote
/// stays out.
fn wire(message: &Message, model: &str, tools: &[ToolSpec]) -> Value {
    match message {
        Message::System(text) => json!({"role": "system", "content": text}),
        Message::User(text) => json!({"role": "user", "content": text}),
        Message::Assistant {
            text,
            calls,
            carried,
        } => {
            let mut out = json!({"role": "assistant", "content": text});
            if !calls.is_empty() {
                out["tool_calls"] = calls
                    .iter()
                    .map(|call| {
                        // A patch's text goes back in the one argument it was offered with.
                        let arguments = sent_back(tools, &call.name, &call.arguments);
                        json!({"id": call.id, "type": "function", "function": {
                            "name": call.name, "arguments": arguments.to_string()}})
                    })
                    .collect();
            }
            crate::carry::restore(&mut out, carried, model);
            out
        }
        // The wire has no failure flag for a tool result: the text says it.
        Message::ToolResult {
            id,
            content,
            failed,
            ..
        } => {
            // Borrowed when it did not fail: every request sends every result again.
            let content: &str = match failed {
                true => &format!("Error: {content}"),
                false => content,
            };
            json!({"role": "tool", "tool_call_id": id, "content": content})
        }
        Message::Image { caption, image } => picture(caption, image),
    }
}

/// The person's own picture: a message of theirs with its name and itself.
fn picture(caption: &str, image: &Image) -> Value {
    let name = json!({"type": "text", "text": caption});
    json!({"role": "user", "content": [name, picture_part(image)]})
}

fn picture_part(image: &Image) -> Value {
    let url = format!("data:{};base64,{}", image.media_type, image.data);
    json!({"type": "image_url", "image_url": {"url": url}})
}

fn function(spec: &ToolSpec) -> Value {
    json!({"type": "function", "function": {
        "name": spec.name, "description": spec.description, "parameters": spec.input.schema()}})
}

/// The conversation with prompt-cache breakpoints on the system prompt, the context after it, the
/// message the request before ended with (where its prompt was written, found however many calls
/// the turn since made) and the newest one, so each turn re-reads only what was added since.
fn cached(mut messages: Vec<Value>) -> Vec<Value> {
    let mark = |message: &mut Value| {
        let content = &mut message["content"];
        if content.is_string() {
            // Moved, not copied: the system prompt and the context are the request's longest.
            let mut part = json!({"type": "text", "cache_control": {"type": "ephemeral"}});
            part["text"] = content.take();
            *content = Value::Array(vec![part]);
        } else if let Some(last) = content.as_array_mut().and_then(|p| p.last_mut()) {
            // Already in parts (a picture): the mark goes on the last one.
            last["cache_control"] = json!({"type": "ephemeral"});
        }
    };
    if let Some(system) = messages.first_mut().filter(|m| m["role"] == "system") {
        mark(system);
    }
    // The message after the system prompt is the context (the environment, the instructions):
    // the same for every task in a workspace, so a new session reads it from the cache too.
    if messages.len() > 2
        && messages[0]["role"] == "system"
        && let Some(context) = messages.get_mut(1).filter(|m| m["role"] == "user")
    {
        mark(context);
    }
    let answered = messages.iter().rposition(|m| m["role"] == "assistant");
    if let Some(before) = answered
        .and_then(|at| at.checked_sub(1))
        .filter(|at| *at > 1)
    {
        mark(&mut messages[before]);
    }
    if messages.len() > 1
        && let Some(last) = messages.last_mut()
    {
        mark(last);
    }
    messages
}

#[cfg(test)]
#[path = "chat_tests.rs"]
mod tests;
