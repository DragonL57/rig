use std::fmt::Write as _;

use serde_json::json;

use super::*;

/// `events` as a host streams them: each a `data:` line, then `[DONE]`.
fn streamed(events: &[Value]) -> String {
    let mut body = String::from(": OPENROUTER PROCESSING\n\n");
    for event in events {
        let _ = write!(body, "data: {event}\n\n");
    }
    body.push_str("data: [DONE]\n\n");
    body
}

/// The reply `body` makes, whole.
fn whole(body: &str) -> Value {
    match assembled(body) {
        Some(Streamed::Whole(reply)) => reply,
        other => panic!("{other:?}"),
    }
}

fn delta(delta: &Value) -> Value {
    json!({"model": "lab/model", "provider": "Lab", "choices": [{"index": 0, "delta": delta}]})
}

#[test]
fn a_streamed_reply_is_put_back_together_as_the_one_sent_whole() {
    let body = streamed(&[
        delta(&json!({"role": "assistant", "reasoning": "Count ",
            "reasoning_details": [{"type": "reasoning.text", "text": "Count ", "format": "f",
                "index": 0}]})),
        delta(&json!({"reasoning": "them.",
            "reasoning_details": [{"type": "reasoning.text", "text": "them.", "format": "f",
                "index": 0}]})),
        delta(
            &json!({"reasoning_details": [{"type": "reasoning.text", "signature": "sig",
            "format": "f", "index": 0}]}),
        ),
        delta(&json!({"content": "Reading "})),
        delta(
            &json!({"content": "it.", "tool_calls": [{"index": 0, "id": "t1", "type": "function",
            "function": {"name": "bash", "arguments": ""}}]}),
        ),
        delta(&json!({"tool_calls": [{"index": 0, "function": {"arguments": "{\"command\":"}}]})),
        delta(&json!({"tool_calls": [{"index": 0, "function": {"arguments": "\"ls\"}"}}]})),
        json!({"model": "lab/model", "choices": [{"index": 0, "delta": {"content": ""},
            "finish_reason": "tool_calls"}],
            "usage": {"prompt_tokens": 10, "completion_tokens": 4, "cost": 0.5}}),
    ]);
    let whole = whole(&body);
    assert_eq!(whole["provider"], "Lab");
    assert_eq!(whole["usage"]["cost"], 0.5);
    let choice = &whole["choices"][0];
    assert_eq!(choice["finish_reason"], "tool_calls");
    let message = &choice["message"];
    assert_eq!(message["content"], "Reading it.");
    assert_eq!(message["reasoning"], "Count them.");
    assert_eq!(
        message["reasoning_details"],
        json!([{"type": "reasoning.text", "text": "Count them.", "format": "f", "index": 0,
            "signature": "sig"}]),
        "the parts of one detail are one detail again, its signature kept"
    );
    assert_eq!(
        message["tool_calls"],
        json!([{"id": "t1", "type": "function",
            "function": {"name": "bash", "arguments": "{\"command\":\"ls\"}"}}])
    );
}

#[test]
fn a_reply_cut_at_the_limit_keeps_what_its_last_call_wrote() {
    // Sent whole, a call the limit cut off comes back with `{}`: what it wrote is lost.
    let body = streamed(&[
        delta(
            &json!({"tool_calls": [{"index": 0, "id": "t1", "type": "function",
            "function": {"name": "apply_patch", "arguments": "{\"input\": \"*** Begin"}}]}),
        ),
        json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "length"}]}),
    ]);
    let whole = whole(&body);
    assert_eq!(whole["choices"][0]["finish_reason"], "length");
    assert_eq!(
        whole["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"],
        "{\"input\": \"*** Begin"
    );
}

#[test]
fn an_error_midway_through_a_stream_is_the_answer() {
    let body = streamed(&[
        delta(&json!({"content": "Half"})),
        json!({"error": {"code": 502, "message": "upstream died"},
            "choices": [{"index": 0, "delta": {}, "finish_reason": "error"}]}),
    ]);
    // "Half" was written before it, and billed: said, so it is not asked for without end.
    let before = streamed(&[json!({"error": {"code": 502, "message": "upstream died"}})]);
    for (body, written) in [(body, true), (before, false)] {
        let error = json!({"code": 502, "message": "upstream died"});
        assert_eq!(assembled(&body), Some(Streamed::Failed { error, written }));
    }
}

#[test]
fn a_body_that_is_not_a_stream_is_none() {
    assert_eq!(assembled("not a stream"), None);
    assert_eq!(assembled(""), None);
}

#[test]
fn reasoning_parts_with_no_index_are_kept_apart() {
    // Two signed parts (Gemini's, one a call): joined, their data would be one corrupt value.
    let part = |data: &str| json!({"type": "reasoning.encrypted", "data": data, "format": "g"});
    let body = streamed(&[
        delta(&json!({"reasoning_details": [part("one")]})),
        delta(&json!({"reasoning_details": [part("two")]})),
    ]);
    let message = whole(&body)["choices"][0]["message"].clone();
    assert_eq!(
        message["reasoning_details"],
        json!([part("one"), part("two")])
    );
}

/// The calls of the message `deltas` make: each one's id, name and arguments.
fn calls(deltas: &[Value]) -> Vec<(String, String, String)> {
    let body = streamed(&deltas.iter().map(delta).collect::<Vec<_>>());
    let whole = whole(&body);
    let calls = whole["choices"][0]["message"]["tool_calls"].as_array();
    let text = |value: &Value| value.as_str().unwrap_or("none").to_string();
    (calls.into_iter().flatten())
        .map(|call| {
            let function = &call["function"];
            (
                text(&call["id"]),
                text(&function["name"]),
                text(&function["arguments"]),
            )
        })
        .collect()
}

#[test]
fn two_calls_sent_under_one_index_are_two_calls() {
    // Gemini's compatible endpoint gives every call of a reply the index 0: joined, their
    // arguments would be one text that is no JSON.
    let call = |id: &str, arguments: &str| {
        json!({"tool_calls": [{"index": 0, "id": id, "type": "function",
            "function": {"name": "bash", "arguments": arguments}}]})
    };
    let made = calls(&[
        call("a", "{\"command\":\"ls\"}"),
        call("b", "{\"command\":\"pwd\"}"),
    ]);
    let bash = |id: &str, arguments: &str| (id.into(), "bash".into(), arguments.into());
    assert_eq!(
        made,
        [
            bash("a", "{\"command\":\"ls\"}"),
            bash("b", "{\"command\":\"pwd\"}")
        ]
    );
}

#[test]
fn a_call_whose_every_piece_repeats_its_id_and_name_is_one_call() {
    let piece = |arguments: &str| {
        json!({"tool_calls": [{"index": 1, "id": "a", "type": "function",
            "function": {"name": "bash", "arguments": arguments}}]})
    };
    let made = calls(&[piece("{\"command\":"), piece("\"ls\"}")]);
    assert_eq!(
        made,
        [("a".into(), "bash".into(), "{\"command\":\"ls\"}".into())],
        "and an index that starts at one leaves no empty call before it"
    );
}

#[test]
fn a_calls_own_extra_stays_on_it() {
    // Gemini signs the first of a reply's parallel calls in `extra_content`, and refuses the next
    // request with a 400 when the signature is gone.
    let signed = json!({"google": {"thought_signature": "sig=="}});
    let body = streamed(&[
        delta(
            &json!({"tool_calls": [{"index": 0, "id": "a", "type": "function",
            "extra_content": signed, "function": {"name": "bash", "arguments": "{}"}}]}),
        ),
        delta(
            &json!({"tool_calls": [{"index": 0, "id": "b", "type": "function",
            "function": {"name": "bash", "arguments": "{}"}}]}),
        ),
    ]);
    let message = whole(&body)["choices"][0]["message"].clone();
    // As the next request sends the turn: the calls without it, and what was kept put back.
    let mut sent = json!({"tool_calls": [{"id": "a"}, {"id": "b"}]});
    let kept: Vec<Value> = crate::carry::carried(&message, "g").into_iter().collect();
    crate::carry::restore(&mut sent, &kept, "g");
    assert_eq!(sent["tool_calls"][0]["extra_content"], signed);
    assert!(
        sent["tool_calls"][1].get("extra_content").is_none(),
        "{sent}"
    );
}

#[test]
fn a_reply_that_finished_with_an_error_is_no_answer() {
    let mut last = delta(&json!({"content": ""}));
    last["choices"][0]["finish_reason"] = json!("error");
    let body = streamed(&[delta(&json!({"content": "Half"})), last]);
    assert_eq!(assembled(&body), Some(Streamed::Cut));
}
