use std::collections::HashSet;

use contracts::catalog::Effort;
use contracts::chat::{Calling, Message, Request, ToolCall};
use contracts::tool::{Image, Input, ToolSpec};
use serde_json::{Value, json};

use super::*;
use crate::testing::selection;

fn tools() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "bash".into(),
            description: "Run a command.".into(),
            input: Input::Json(
                json!({"type": "object", "properties": {"command": {"type": "string"}}}),
            ),
        },
        ToolSpec {
            name: "apply_patch".into(),
            description: "Change files.".into(),
            input: Input::Text("start: patch".into()),
        },
    ]
}

fn call(id: &str, name: &str, arguments: Value) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: name.into(),
        arguments,
    }
}

/// A session two turns in: the system prompt, the context, the goal, a turn of two calls (one a
/// patch) with its thinking, their results and a picture, another turn, its result.
fn conversation() -> Vec<Message> {
    let thought = json!({"type": "thinking", "thinking": "", "signature": "sig-1"});
    vec![
        Message::System("rules".into()),
        Message::User("<context>".into()),
        Message::User("fix it".into()),
        Message::Assistant {
            text: Some("Looking.".into()),
            calls: vec![
                call("c1", "bash", json!({"command": "ls"})),
                call("c2", "apply_patch", json!("*** Begin Patch\n*** End Patch")),
            ],
            carried: vec![
                json!({"model": "claude-x", BLOCKS: [thought, {"type": "text", "text": "Looking."},
                    {"type": "tool_use", "id": "c1"}, {"type": "tool_use", "id": "c2"}]}),
                json!({"model": "gpt", "fields": {"reasoning": "theirs"}}),
            ],
        },
        Message::ToolResult {
            id: "c1".into(),
            content: "a.rs".into(),
            seen: vec![],
            failed: false,
        },
        Message::ToolResult {
            id: "c2".into(),
            content: "no such file".into(),
            seen: vec![],
            failed: true,
        },
        Message::Image {
            caption: "shot.png".into(),
            image: Image {
                media_type: "image/png".into(),
                data: "AAAA".into(),
                width: 1,
                height: 1,
            },
        },
        Message::Assistant {
            text: None,
            calls: vec![call("c3", "bash", json!({"command": "cat a.rs"}))],
            carried: vec![],
        },
        Message::ToolResult {
            id: "c3".into(),
            content: String::new(),
            seen: vec![],
            failed: false,
        },
    ]
}

fn sent(messages: &[Message], tools: &[ToolSpec], effort: Effort, forgotten: &[&str]) -> Value {
    let selection = selection("claude-x", vec![Effort::Low, Effort::High], effort);
    let request = Request {
        tools,
        ..Request::of(messages)
    };
    let forgotten: HashSet<String> = forgotten.iter().map(|s| (*s).to_string()).collect();
    body(&selection, Some(Thinking::Adaptive), &request, &forgotten)
}

#[test]
fn the_conversation_goes_as_alternating_turns_with_each_calls_results_right_after_it() {
    let body = sent(&conversation(), &tools(), Effort::High, &[]);
    assert_eq!(body["system"][0]["text"], "rules");
    let turns = body["messages"].as_array().unwrap();
    let roles: Vec<&str> = turns.iter().map(|t| t["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["user", "assistant", "user", "assistant", "user"]);
    // The context and the goal: one turn of two blocks.
    assert_eq!(turns[0]["content"][1]["text"], "fix it");
    // The thinking first, signed as it came; another provider's reasoning left out.
    let said = turns[1]["content"].as_array().unwrap();
    assert_eq!(said[0]["signature"], "sig-1");
    assert_eq!(said[1]["text"], "Looking.");
    assert_eq!(said[2]["input"], json!({"command": "ls"}));
    // The patch goes back in the one argument it was offered with.
    assert_eq!(said[3]["input"]["input"], "*** Begin Patch\n*** End Patch");
    assert_eq!(said.len(), 4, "{said:?}");
    // Both results, then the picture, in the one user turn after the calls.
    let results = turns[2]["content"].as_array().unwrap();
    assert_eq!(results[0]["tool_use_id"], "c1");
    assert_eq!(results[1]["is_error"], true);
    assert_eq!(results[3]["source"]["media_type"], "image/png");
    // A result with no output still says so: the API refuses empty text.
    assert_eq!(turns[4]["content"][0]["content"], "(no output)");
}

#[test]
fn the_prompt_cache_is_marked_at_the_system_the_context_the_last_turn_and_the_one_before() {
    let body = sent(&conversation(), &tools(), Effort::High, &[]);
    let marks = body.to_string().matches("cache_control").count();
    assert_eq!(marks, 4, "the API takes four at most: {body}");
    let turns = &body["messages"];
    assert!(body["system"][0]["cache_control"].is_object());
    assert!(
        turns[0]["content"][0]["cache_control"].is_object(),
        "the context"
    );
    assert!(
        turns[0]["content"][1]["cache_control"].is_null(),
        "not the goal"
    );
    // Where the previous request ended (its last turn): read back whole now.
    assert!(turns[2]["content"][3]["cache_control"].is_object());
    assert!(turns[4]["content"][0]["cache_control"].is_object());
}

#[test]
fn an_appended_question_keeps_every_mark_of_the_preceding_request_on_the_same_blocks() {
    let prior = conversation();
    let prior_body = sent(&prior, &tools(), Effort::High, &[]);
    let mut asked = prior.clone();
    asked.push(Message::User("Summarize the conversation so far.".into()));
    let selection = selection("claude-x", vec![Effort::Low, Effort::High], Effort::High);
    let offered = tools();
    let request = Request {
        conversation: &asked,
        tools: &offered,
        preserve_prefix: Some(prior.len()),
        ..Request::of(&asked)
    };
    let asked_body = body(
        &selection,
        Some(Thinking::Adaptive),
        &request,
        &HashSet::new(),
    );
    let turns = asked_body["messages"].as_array().unwrap();
    let prior_turns = prior_body["messages"].as_array().unwrap();
    assert_eq!(
        turns.len(),
        prior_turns.len(),
        "the question joins the last user turn, as consecutive user turns do"
    );
    for (at, (before, after)) in prior_turns.iter().zip(turns).enumerate() {
        assert_eq!(before["role"], after["role"]);
        let prior = before["content"].as_array().unwrap();
        let now = after["content"].as_array().unwrap();
        assert_eq!(
            &now[..prior.len()],
            prior.as_slice(),
            "turn {at} keeps its blocks and every cache_control mark"
        );
    }
    let prior_last = prior_turns.last().unwrap()["content"].as_array().unwrap();
    let last = turns.last().unwrap()["content"].as_array().unwrap();
    assert_eq!(
        last.len(),
        prior_last.len() + 1,
        "only the summary question is added"
    );
    assert!(
        last[prior_last.len()]["cache_control"].is_null(),
        "only the appended question is new and carries no mark: {asked_body}"
    );
    assert_eq!(asked_body["system"], prior_body["system"]);
    assert_eq!(asked_body["tools"], prior_body["tools"]);
    assert_eq!(
        asked_body.to_string().matches("cache_control").count(),
        4,
        "the same four marks, not five: {asked_body}"
    );
}

#[test]
fn thinking_refused_as_bound_to_another_history_is_left_out() {
    let body = sent(&conversation(), &tools(), Effort::High, &["sig-1"]);
    let said = body["messages"][1]["content"].as_array().unwrap();
    assert_eq!(said[0]["text"], "Looking.");
    assert!(!body.to_string().contains("sig-1"));
}

#[test]
fn a_turn_goes_back_in_the_order_the_model_wrote_it_with_its_calls_as_they_are_now() {
    let think = |sig: &str| json!({"type": "thinking", "thinking": "", "signature": sig});
    let messages = [
        Message::User("go".into()),
        Message::Assistant {
            text: None,
            calls: vec![
                call("c1", "bash", json!({"command": "ls"})),
                // Elided since: what the conversation holds now goes back.
                call("c2", "bash", json!({"command": "[elided]"})),
            ],
            carried: vec![json!({"model": "claude-x", BLOCKS: [
                think("a"), {"type": "tool_use", "id": "c1"},
                think("b"), {"type": "tool_use", "id": "c2"}]})],
        },
        Message::ToolResult {
            id: "c1".into(),
            content: "x".into(),
            seen: vec![],
            failed: false,
        },
        Message::ToolResult {
            id: "c2".into(),
            content: "y".into(),
            seen: vec![],
            failed: false,
        },
    ];
    let body = sent(&messages, &tools(), Effort::High, &[]);
    let said = &body["messages"][1]["content"];
    let kinds: Vec<&str> = (said.as_array().unwrap().iter())
        .map(|block| block["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["thinking", "tool_use", "thinking", "tool_use"]);
    assert_eq!(said[3]["input"]["command"], "[elided]");
    // A block refused once is not sent again; the rest stay in their places.
    let body = sent(&messages, &tools(), Effort::High, &["a"]);
    let said = &body["messages"][1]["content"];
    assert_eq!(said[0]["type"], "tool_use");
    assert_eq!(said[1]["signature"], "b");
    assert_eq!(signatures(&body), ["b"]);
}

#[test]
fn every_level_gets_room_for_its_thinking_and_the_files_after_it() {
    let messages = [Message::User("hi".into())];
    for effort in [Effort::Low, Effort::High] {
        assert_eq!(sent(&messages, &[], effort, &[])["max_tokens"], 64_000);
    }
    let deep = selection("m", vec![Effort::High, Effort::Max], Effort::Max);
    let request = Request::of(&messages);
    let thinking = body(&deep, Some(Thinking::Adaptive), &request, &HashSet::new());
    assert_eq!(thinking["max_tokens"], 64_000);
    assert!(
        body(&deep, None, &request, &HashSet::new())
            .get("thinking")
            .is_none(),
        "asked with no thinking"
    );
}

#[test]
fn the_level_is_the_effort_a_current_model_thinks_at_and_a_budget_for_an_older_one() {
    let messages = [Message::User("hi".into())];
    let adaptive = sent(&messages, &[], Effort::High, &[]);
    // Summarized: the person reads what it thinks while it does.
    assert_eq!(
        adaptive["thinking"],
        json!({"type": "adaptive", "display": "summarized"})
    );
    assert_eq!(adaptive["output_config"], json!({"effort": "high"}));
    assert!(adaptive.get("tools").is_none());
    let off = selection("m", vec![Effort::Off, Effort::Low], Effort::Off);
    let request = Request::of(&messages);
    let body_off = body(&off, Some(Thinking::Adaptive), &request, &HashSet::new());
    assert_eq!(body_off["thinking"], json!({"type": "disabled"}));
    let older = selection("m", vec![Effort::Low, Effort::Medium], Effort::Medium);
    let budget = body(&older, Some(Thinking::Budget), &request, &HashSet::new());
    assert_eq!(
        budget["thinking"],
        json!({"type": "enabled", "budget_tokens": 8192})
    );
    assert!(budget.get("output_config").is_none());
    let plain = selection("m", vec![], Effort::Off);
    assert!(
        body(&plain, Some(Thinking::Adaptive), &request, &HashSet::new())
            .get("thinking")
            .is_none()
    );
}

#[test]
fn a_call_asked_for_alone_is_left_to_the_model_as_the_current_models_refuse_a_forced_one() {
    let messages = [Message::User("now the data".into())];
    let tools = tools();
    let selection = selection("claude-x", vec![], Effort::Off);
    let ask = |calling| {
        let request = Request {
            tools: &tools,
            calling,
            ..Request::of(&messages)
        };
        body(
            &selection,
            Some(Thinking::Adaptive),
            &request,
            &HashSet::new(),
        )["tool_choice"]
            .clone()
    };
    assert_eq!(ask(Calling::Only("result")), json!({"type": "auto"}));
    assert_eq!(ask(Calling::Nothing), json!({"type": "none"}));
    let request = Request {
        tools: &tools,
        ..Request::of(&messages)
    };
    let offered = body(
        &selection,
        Some(Thinking::Adaptive),
        &request,
        &HashSet::new(),
    );
    assert_eq!(
        offered["tools"][1]["input_schema"]["required"],
        json!(["input"])
    );
    assert_eq!(offered["stream"], true);
}

#[test]
fn each_tools_input_is_streamed_as_it_is_written_so_a_cut_call_keeps_what_it_wrote() {
    let offered = sent(&[Message::User("go".into())], &tools(), Effort::Low, &[]);
    for tool in offered["tools"].as_array().unwrap() {
        assert_eq!(tool["eager_input_streaming"], true, "{tool}");
    }
}

#[test]
fn what_a_call_gave_to_see_is_in_its_answer_and_an_error_with_some_says_that_it_is_one() {
    let picture = Media::Picture(Image {
        media_type: "image/png".into(),
        data: "AAAA".into(),
        width: 1,
        height: 1,
    });
    let named = |name: &str, media| Seen {
        name: name.into(),
        media,
    };
    let seen = vec![
        named("Picture 1", picture),
        named("PDF 2", Media::Pdf("JVBERi0=".into())),
    ];
    let answer = |sight| {
        let entry = ModelEntry {
            sight,
            ..selection("claude-x", vec![], Effort::Off).model().clone()
        };
        let messages = [Message::ToolResult {
            id: "c1".into(),
            content: "it broke".into(),
            seen: seen.clone(),
            failed: true,
        }];
        let request = Request::of(&messages);
        let body = body(&Selection::new(entry), None, &request, &HashSet::new());
        body["messages"][0]["content"][0].clone()
    };
    let sight = contracts::catalog::Sight {
        side: 2_000,
        area: 3_700_000,
        pdf: Pdf::Taken,
    };
    let answered = answer(Some(sight));
    let parts = answered["content"].as_array().unwrap();
    let kinds: Vec<_> = parts
        .iter()
        .map(|it| it["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["text", "text", "image", "text", "document"]);
    assert_eq!(parts[0]["text"], "Error: it broke");
    assert_eq!(parts[1]["text"], "Picture 1:");
    assert_eq!(parts[4]["source"]["data"], "JVBERi0=");
    // The API takes an error's answer with nothing but words in it.
    assert_eq!(answered["is_error"], false);
    let read = answer(None);
    assert_eq!(read["is_error"], true);
    let told = read["content"].as_str().unwrap();
    assert!(
        told.contains("Not shown") && told.contains("PDF 2"),
        "{told}"
    );
}
