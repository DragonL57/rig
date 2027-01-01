//! Where the prompt cache is marked in the chat-completions wire format (C4).

use serde_json::{Value, json};

/// The given messages with prompt-cache breakpoints on the system prompt, the context after it,
/// the message the request before ended with (where its prompt was written, found however many
/// calls the turn since made) and the newest one, so each turn re-reads only what was added since.
pub(super) fn cached(mut messages: Vec<Value>) -> Vec<Value> {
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
