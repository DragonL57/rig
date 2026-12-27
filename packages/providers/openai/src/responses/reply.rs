//! A streamed reply read: the completion its finished items make, its usage, and a failure it
//! reports, asked again when a wait may mend it.

use contracts::chat::{ChatError, Completion, Ending, ToolCall, Usage};
use provider_kit::reading::Said;
use provider_kit::retry::Attempt;
use provider_kit::sse;
use serde_json::{Value, json};

use super::offer::custom_call;

/// The text an event of the stream carries, as it arrives: an output text's delta, the answer's
/// words, or a reasoning summary's, its parts a paragraph each.
pub(super) fn text(event: &Value) -> Option<Said<'_>> {
    match event["type"].as_str()? {
        "response.output_text.delta" => event["delta"].as_str().map(Said::Words),
        "response.reasoning_summary_text.delta" => event["delta"].as_str().map(Said::Thought),
        "response.reasoning_summary_part.added" if event["summary_index"].as_u64() > Some(0) => {
            Some(Said::Thought("\n\n"))
        }
        // A reasoning sealed, or a call, begins.
        "response.output_item.added" => Some(Said::Unread),
        _ => None,
    }
}

/// What a reply of `host` that did not come whole is worth: asked again when it reports a failure
/// a wait may mend (an overload or a rate limit of a moment, or a code not known), and fewer times
/// when some of it was written, and so billed, before that failure or before it just broke off.
/// `None`: it is read as it stands, a lasting failure said.
pub(super) fn broken(body: &str, host: &str) -> Option<Attempt<Completion, ChatError>> {
    const LASTING: &str = "context_length_exceeded insufficient_quota usage_not_included \
        invalid_prompt usage_limit_reached";
    let mut written = false;
    for event in sse::events(body) {
        match event["type"].as_str().unwrap_or("") {
            "response.failed" | "error" => {
                let error = event.pointer("/response/error").unwrap_or(&event);
                let code = error["code"].as_str().unwrap_or("");
                let message = error["message"].as_str().unwrap_or("no message");
                let failed = ChatError::Unavailable(format!("{host} failed: {message}"));
                return match (LASTING.split(' ').any(|lasting| lasting == code), written) {
                    (true, _) => None,
                    (false, false) => Some(Attempt::Again(failed)),
                    (false, true) => Some(Attempt::Unanswered(failed)),
                };
            }
            "response.completed" | "response.incomplete" => return None,
            kind => written |= kind.starts_with("response.output"),
        }
    }
    let cut = format!("{host}'s reply ended before it was complete");
    Some(Attempt::Unanswered(ChatError::Invalid(cut)))
}

/// The completion in a streamed reply of `host`: its finished output items and the usage it
/// ended with.
pub(super) fn read(body: &str, model: &str, host: &str) -> Result<Completion, ChatError> {
    let mut completion = Completion::default();
    let mut said: Vec<String> = vec![];
    let mut ended = false;
    // Each item moved, not copied, into what goes back: `json!` of a value serializes a second
    // tree of it, and a sealed reasoning is kilobytes.
    let carry = |item: Value| {
        let mut kept = json!({"model": model});
        kept["item"] = item;
        kept
    };
    for mut event in sse::events(body) {
        match event["type"].as_str().unwrap_or("") {
            "response.output_item.done" => {
                let mut item = event["item"].take();
                match item["type"].as_str() {
                    Some("message") => {
                        for part in item["content"].as_array().into_iter().flatten() {
                            let words = |field: &str| part[field].as_str().map(str::to_string);
                            match part["type"].as_str() {
                                Some("output_text") => said.extend(words("text")),
                                Some("refusal") => completion.refusal = words("refusal"),
                                _ => {}
                            }
                        }
                        // Its phase goes back with it: a note beside calls is not an answer.
                        // Without its id: nothing is stored at the backend to name.
                        if item["phase"].is_string() {
                            if let Some(fields) = item.as_object_mut() {
                                fields.remove("id");
                            }
                            completion.carried.push(carry(item));
                        }
                    }
                    Some("function_call") => completion.calls.extend(call(&item)),
                    // A tool of free text offered as a custom one: its input is the text whole.
                    Some("custom_tool_call") => completion.calls.extend(custom_call(&item)),
                    // Nothing is stored at the backend: only a sealed reasoning can go back, and
                    // only to the model that sealed it.
                    Some("reasoning") if item["encrypted_content"].is_string() => {
                        completion.carried.push(carry(item));
                    }
                    _ => {}
                }
            }
            "response.completed" => {
                completion.usage = usage(&event["response"], model);
                ended = true;
            }
            // Cut at the output limit, the reply so far stands and the agent goes on; refused by
            // the content filter, there is nothing to go on from.
            "response.incomplete" => {
                if event.pointer("/response/incomplete_details/reason")
                    == Some(&json!("content_filter"))
                {
                    return Err(ChatError::Invalid(format!(
                        "{host} withheld the reply (content filter)"
                    )));
                }
                completion.usage = usage(&event["response"], model);
                completion.ending = Ending::Cut;
                ended = true;
            }
            "response.failed" | "error" => {
                let error = event.pointer("/response/error").unwrap_or(&event);
                let message = error["message"].as_str().unwrap_or("no message");
                let failed = format!("{host} failed: {message}");
                return Err(match error["code"].as_str() {
                    Some("context_length_exceeded") => ChatError::TooLong(format!(
                        "{failed} (the conversation is past the model's window)"
                    )),
                    _ => ChatError::Unavailable(failed),
                });
            }
            _ => {}
        }
    }
    if !ended {
        return Err(ChatError::Invalid(
            "the reply ended before it was complete".into(),
        ));
    }
    let said = said.join("\n");
    completion.text = Some(said.trim().to_string()).filter(|text| !text.is_empty());
    Ok(completion)
}

fn call(item: &Value) -> Option<ToolCall> {
    let raw = item["arguments"].as_str().unwrap_or("{}");
    Some(ToolCall {
        id: item["call_id"].as_str()?.to_string(),
        name: item["name"].as_str()?.to_string(),
        // Arguments that are not JSON stay as their text: the agent tells the model they were
        // incomplete instead of running the tool with none.
        arguments: provider_kit::arguments::read(raw),
    })
}

/// What the reply took. A ChatGPT plan is paid by subscription: no cost per call.
fn usage(response: &Value, model: &str) -> Usage {
    let tokens = |pointer: &str| {
        response
            .pointer(pointer)
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    Usage {
        model: response["model"].as_str().unwrap_or(model).to_string(),
        cost: 0.0,
        millis: 0,
        pace: None,
        input_tokens: tokens("/usage/input_tokens"),
        cached_tokens: tokens("/usage/input_tokens_details/cached_tokens"),
        written_tokens: 0,
        output_tokens: tokens("/usage/output_tokens"),
        reasoning_tokens: (response.pointer("/usage/output_tokens_details/reasoning_tokens"))
            .and_then(Value::as_u64),
        provider: String::new(),
    }
}
