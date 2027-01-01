use contracts::catalog::Effort;
use contracts::chat::ToolCall;

use super::*;
use contracts::tool::Input;

use provider_kit::switch::Switch;

/// The completion a streamed `body` makes.
fn put_together(body: &str) -> Value {
    match crate::stream::assembled(body) {
        Some(provider_kit::asking::Streamed::Whole(completion)) => completion,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_conversation_goes_out_in_the_wire_format_with_cache_marks() {
    let call = ToolCall {
        id: "c1".into(),
        name: "bash".into(),
        arguments: json!({"command": "ls"}),
    };
    let messages = cached(
        [
            Message::System("rules".into()),
            Message::User("goal".into()),
            Message::Assistant {
                text: None,
                calls: vec![call],
                carried: vec![],
            },
            Message::ToolResult {
                id: "c1".into(),
                content: "a.rs".into(),
                seen: vec![],
                failed: false,
            },
        ]
        .iter()
        .map(|message| wire(message, "m", &[]))
        .collect(),
    );
    assert_eq!(
        messages[0]["content"][0]["cache_control"]["type"],
        "ephemeral"
    );
    assert_eq!(
        messages[1]["content"][0]["cache_control"]["type"], "ephemeral",
        "the context after the system prompt is marked"
    );
    assert_eq!(
        messages[2]["tool_calls"][0]["function"]["arguments"],
        r#"{"command":"ls"}"#
    );
    assert_eq!(messages[3]["tool_call_id"], "c1");
    assert_eq!(messages[3]["content"][0]["text"], "a.rs");
}

#[test]
fn a_tool_call_with_unreadable_arguments_arrives_as_their_text() {
    // A reply cut short leaves `{"command": "cargo te` behind: it must not become an empty call
    // that fails as "missing field command".
    let cut = "{\"command\": \"cargo te";
    let call = read_call(&json!({"id": "c2", "function": {"name": "bash", "arguments": cut}}));
    assert_eq!(call.map(|c| c.arguments), Some(json!(cut)));
}

#[test]
fn a_picture_goes_out_as_a_user_message_with_an_image_part_and_the_mark() {
    let image = Image {
        media_type: "image/jpeg".into(),
        data: "/9j/AA==".into(),
        width: 2,
        height: 1,
    };
    let messages = cached(
        [
            Message::System("rules".into()),
            Message::Image {
                caption: "The screenshot".into(),
                image,
            },
        ]
        .iter()
        .map(|message| wire(message, "m", &[]))
        .collect(),
    );
    let picture = &messages[1];
    assert_eq!(picture["role"], "user");
    assert_eq!(picture["content"][0]["text"], "The screenshot");
    assert_eq!(picture["content"][1]["type"], "image_url");
    assert_eq!(
        picture["content"][1]["image_url"]["url"],
        "data:image/jpeg;base64,/9j/AA=="
    );
    assert_eq!(
        picture["content"][1]["cache_control"]["type"], "ephemeral",
        "the newest message keeps its cache mark"
    );
}

#[test]
fn what_calls_gave_to_see_comes_after_all_of_their_turns_answers_said_to_be_theirs() {
    let call = |id: &str| ToolCall {
        id: id.into(),
        name: "bash".into(),
        arguments: json!({"command": "cat a.png"}),
    };
    let answer = |id: &str, seen| Message::ToolResult {
        id: id.into(),
        content: format!("of {id}"),
        seen,
        failed: false,
    };
    let named = |name: &str, media| Seen {
        name: name.into(),
        media,
    };
    let picture = named(
        "Picture 1",
        Media::Picture(Image {
            media_type: "image/png".into(),
            data: "AAAA".into(),
            width: 1,
            height: 1,
        }),
    );
    let pdf = named("PDF 2", Media::Pdf("JVBERi0=".into()));
    let conversation = [
        Message::System("rules".into()),
        Message::User("look".into()),
        Message::Assistant {
            text: None,
            calls: vec![call("a"), call("b")],
            carried: vec![],
        },
        answer("a", vec![picture, pdf]),
        answer("b", vec![]),
        Message::User("and then".into()),
    ];
    let entry = contracts::catalog::ModelEntry {
        sight: Some(contracts::catalog::Sight {
            side: 1_000,
            area: 1_000_000,
            pdf: Pdf::Taken,
        }),
        ..selection(vec![], Effort::Off).model().clone()
    };
    let selection = Selection::new(entry);
    let sent = |host| messages(host, &selection, &Request::of(&conversation));
    let all = sent(Wire::OpenRouter);
    let roles: Vec<_> = all.iter().map(|it| it["role"].as_str().unwrap()).collect();
    let (tool, user) = ("tool", "user");
    assert_eq!(roles, ["system", user, "assistant", tool, tool, user, user]);
    let parts = all[5]["content"].as_array().unwrap();
    assert!(
        parts[0]["text"]
            .as_str()
            .unwrap()
            .contains("not the person")
    );
    assert_eq!(parts[1]["text"], "Picture 1:");
    assert_eq!(parts[2]["image_url"]["url"], "data:image/png;base64,AAAA");
    let file = &parts[4]["file"]["file_data"];
    assert_eq!(file, "data:application/pdf;base64,JVBERi0=");
    // Any other host's chat completions take no PDF: the call's own answer says so.
    let all = sent(Wire::Plain);
    assert_eq!(all[5]["content"].as_array().unwrap().len(), 3);
    let told = all[3]["content"].as_str().unwrap();
    assert!(
        told.starts_with("of a\n(Not shown") && told.contains("PDF 2"),
        "{told}"
    );
}

#[test]
fn off_turns_thinking_off_and_a_level_is_asked_by_name() {
    assert_eq!(level::reasoning(Effort::Off), json!({"enabled": false}));
    assert_eq!(level::reasoning(Effort::XHigh), json!({"effort": "xhigh"}));
}

fn selection(efforts: Vec<Effort>, effort: Effort) -> Selection {
    selection_of("lab/model", efforts, effort)
}

fn selection_of(id: &str, efforts: Vec<Effort>, effort: Effort) -> Selection {
    let model = contracts::catalog::ModelEntry {
        id: id.into(),
        name: "Model".into(),
        default: efforts.first().copied().unwrap_or(Effort::Off),
        efforts,
        context: 100_000,
        output: 0,
        marks: id.starts_with("marked/"),
        sight: None,
        price: contracts::catalog::Price::Even,
    };
    Selection::new(model).with_effort(effort).unwrap()
}

fn request_body(wire: Wire, selection: &Selection, calling: Calling) -> Value {
    body_with(wire, selection, calling, Switch::Named)
}

fn selection_with_output(efforts: Vec<Effort>, effort: Effort, output: u64) -> Selection {
    let model = contracts::catalog::ModelEntry {
        id: "lab/model".into(),
        name: "Model".into(),
        default: efforts[0],
        efforts,
        context: 100_000,
        output,
        marks: false,
        sight: None,
        price: contracts::catalog::Price::Even,
    };
    Selection::new(model).with_effort(effort).unwrap()
}

fn body_with(wire: Wire, selection: &Selection, calling: Calling, switch: Switch) -> Value {
    let conversation = [
        Message::System("rules".into()),
        Message::User("context".into()),
        Message::User("goal".into()),
    ];
    let tools = [ToolSpec {
        name: "read".into(),
        description: "Read.".into(),
        input: Input::Json(json!({"type": "object"})),
    }];
    let request = Request {
        tools: &tools,
        calling,
        ..Request::of(&conversation)
    };
    body(wire, selection, &request, switch)
}

#[test]
fn openrouter_is_sent_its_reasoning_object_the_usage_report_and_cache_marks() {
    let levels = vec![Effort::Off, Effort::Low, Effort::High];
    let sent = request_body(
        Wire::OpenRouter,
        &selection_of("marked/claude-x", levels.clone(), Effort::High),
        Calling::Any,
    );
    assert_eq!(sent["reasoning"], json!({"effort": "high"}));
    assert_eq!(sent["usage"], json!({"include": true}));
    assert_eq!(
        sent["messages"][0]["content"][0]["cache_control"]["type"],
        "ephemeral"
    );
    assert!(sent.get("reasoning_effort").is_none());
    assert_eq!(sent["tool_choice"], "auto");
    assert_eq!(sent["parallel_tool_calls"], true);
    let off = request_body(
        Wire::OpenRouter,
        &selection(levels.clone(), Effort::Off),
        Calling::Nothing,
    );
    assert_eq!(off["reasoning"], json!({"enabled": false}));
    assert_eq!(off["tool_choice"], "none", "an answer is asked for");
    // A call asked for by name goes out as `auto` over chat completions: hosts refuse a named
    // choice while their model thinks (DeepSeek, Qwen), take only `auto` (Z.ai), or refuse one
    // for their newest models (Claude); the agent asks for the call in words, and `result` is
    // offered with every request. OpenAI's own API forces it.
    for host in [Wire::OpenRouter, Wire::Plain] {
        let only = request_body(
            host,
            &selection(levels.clone(), Effort::Off),
            Calling::Only("result"),
        );
        assert_eq!(only["tool_choice"], "auto");
    }
    let openai = request_body(
        Wire::OpenAi,
        &selection(vec![], Effort::Off),
        Calling::Only("result"),
    );
    assert_eq!(
        openai["tool_choice"],
        json!({"type": "function", "function": {"name": "result"}})
    );
}

#[test]
fn a_host_with_a_toggle_of_its_own_is_sent_it_for_off() {
    use provider_kit::switch::Toggle;
    let levels = || vec![Effort::Off, Effort::Medium];
    let sent = |switch, effort| {
        body_with(
            Wire::Plain,
            &selection(levels(), effort),
            Calling::Any,
            switch,
        )
    };
    let toggled = Switch::Toggled(Toggle::Thinking);
    let off = sent(toggled, Effort::Off);
    assert_eq!(off["thinking"], json!({"type": "disabled"}));
    assert!(off.get("reasoning_effort").is_none());
    assert_eq!(
        sent(toggled, Effort::Medium)["thinking"],
        json!({"type": "enabled"})
    );
    let qwen = Switch::NamedOrOff(Toggle::EnableThinking);
    assert_eq!(sent(qwen, Effort::Off)["enable_thinking"], false);
    let on = sent(qwen, Effort::Medium);
    assert_eq!(on["reasoning_effort"], "medium");
    assert!(on.get("enable_thinking").is_none());
    assert_eq!(sent(Switch::Named, Effort::Off)["reasoning_effort"], "none");
}

#[test]
fn the_deepest_levels_may_write_64000_tokens() {
    // OpenRouter sizes a budgeted model's thinking from the output limit (95% at xhigh and max):
    // at 32,000 a reply had a few thousand tokens left for its calls.
    let sent = |effort| {
        let levels = vec![Effort::High, Effort::XHigh];
        let selection = selection_with_output(levels, effort, 128_000);
        request_body(Wire::OpenRouter, &selection, Calling::Any)["max_tokens"].clone()
    };
    assert_eq!(sent(Effort::High), 32_000);
    assert_eq!(sent(Effort::XHigh), 64_000);
}

#[test]
fn a_model_with_no_levels_is_sent_no_reasoning_field_on_openrouter_either() {
    let sent = request_body(
        Wire::OpenRouter,
        &selection(vec![], Effort::Off),
        Calling::Any,
    );
    assert!(sent.get("reasoning").is_none(), "{sent}");
    let generic = request_body(Wire::Plain, &selection(vec![], Effort::Off), Calling::Any);
    assert!(generic.get("reasoning_effort").is_none());
}

#[test]
fn another_host_is_sent_reasoning_effort_by_name_and_no_openrouter_fields() {
    let levels = vec![Effort::Off, Effort::Low, Effort::High];
    let sent = request_body(
        Wire::Plain,
        &selection(levels.clone(), Effort::Low),
        Calling::Any,
    );
    assert_eq!(sent["reasoning_effort"], "low");
    assert!(sent.get("reasoning").is_none() && sent.get("usage").is_none());
    assert_eq!(sent["messages"][0]["content"], "rules", "no cache marks");
    let off = request_body(Wire::Plain, &selection(levels, Effort::Off), Calling::Any);
    assert_eq!(off["reasoning_effort"], "none");
}

/// The field `name` of the body `wire` is sent for a session, for its later request, for another
/// session with another goal, place and tools, and for one with other rules.
fn named(wire: Wire, name: &str) -> [Value; 4] {
    let selection = selection_of("lab/model", vec![], Effort::Off);
    let tool = |name: &str| ToolSpec {
        name: name.into(),
        description: "A tool".into(),
        input: Input::Json(json!({"type": "object"})),
    };
    let read = [tool("read")];
    let field = |rules: &str, goal: &str, more: Option<&str>, tools: &[ToolSpec]| {
        let mut conversation = vec![
            Message::System(rules.into()),
            Message::User(format!("where to {goal}")),
            Message::User(goal.into()),
        ];
        conversation.extend(more.map(|more| Message::User(more.into())));
        let request = Request {
            tools,
            ..Request::of(&conversation)
        };
        body(wire, &selection, &request, Switch::Named)[name].clone()
    };
    [
        field("rules", "fix the parser", None, &read),
        field("rules", "fix the parser", Some("and the tests"), &read),
        field("rules", "write the docs", None, &[tool("write")]),
        field("other rules", "fix the parser", None, &read),
    ]
}

#[test]
fn a_host_that_keeps_its_cache_by_a_name_gets_one_for_all_sessions() {
    // A name a session would have each pay for the same rules and tools anew: with one of its own
    // a new session read none of them on DeepSeek's host, and with one for all 90 %; one with other
    // tools at the end of its list read what stands before them (2026-12-25).
    for (wire, field) in [
        (Wire::OpenRouter, "session_id"),
        (Wire::OpenAi, "prompt_cache_key"),
    ] {
        let [first, later, another, other_rules] = named(wire, field);
        let fits = |name: &str| !name.is_empty() && name.len() <= 256;
        assert!(first.as_str().is_some_and(fits), "{first}");
        assert_eq!(later, first, "a follow-up's");
        assert_eq!(another, first, "another session's, with other tools");
        assert_ne!(other_rules, first, "nothing to share");
    }
    // A host that may refuse a field it does not know is sent none.
    for (wire, field) in [
        (Wire::Plain, "session_id"),
        (Wire::Plain, "prompt_cache_key"),
        (Wire::OpenRouter, "prompt_cache_key"),
    ] {
        assert_eq!(named(wire, field)[0], Value::Null, "{field}");
    }
}

#[test]
fn the_models_reasoning_goes_back_to_it_with_the_next_request() {
    // A model that thinks between its tool calls needs its reasoning back, whole: OpenRouter's
    // `reasoning_details` (signed or sealed parts), else the text in the field it came in.
    let details = json!([{"type": "reasoning.encrypted", "data": "sealed", "id": "r1",
        "format": "anthropic-claude-v1", "index": 0}]);
    let reply = json!({"model": "m", "choices": [{"message": {"content": null,
        "reasoning": "thinking", "reasoning_details": details,
        "tool_calls": [{"id": "c1", "type": "function",
            "function": {"name": "read", "arguments": "{}"}}]}}]});
    let completion = read(&reply, "m", 0).unwrap();
    let sent = wire(&completion.message(), "m", &[]);
    assert_eq!(sent["reasoning_details"], details);
    assert!(
        sent.get("reasoning").is_none(),
        "the details stand for the text"
    );
    assert_eq!(sent["tool_calls"][0]["id"], "c1");

    // A host that says it in `reasoning_content` (DeepSeek's own API) is answered in it.
    let reply = json!({"model": "m", "choices": [{"message": {"content": "Done.",
        "reasoning_content": "step by step"}}]});
    let sent = wire(&read(&reply, "m", 0).unwrap().message(), "m", &[]);
    assert_eq!(sent["reasoning_content"], "step by step");

    // Another model (after /model) is sent none of it.
    let other = wire(&completion.message(), "other", &[]);
    assert!(other.get("reasoning_details").is_none() && other.get("reasoning").is_none());
}

#[test]
fn a_calls_thought_signature_goes_back_on_the_call_as_gemini_requires() {
    let signed = json!({"google": {"thought_signature": "sig=="}});
    let reply = json!({"model": "g", "choices": [{"message": {"content": null,
        "tool_calls": [{"id": "c1", "type": "function", "extra_content": signed,
            "function": {"name": "read", "arguments": "{}"}},
            {"id": "c2", "type": "function", "function": {"name": "read", "arguments": "{}"}}]}}]});
    let completion = read(&reply, "g", 0).unwrap();
    let sent = wire(&completion.message(), "g", &[]);
    assert_eq!(sent["tool_calls"][0]["extra_content"], signed);
    assert!(sent["tool_calls"][1].get("extra_content").is_none());
    assert!(
        wire(&completion.message(), "other", &[])["tool_calls"][0]
            .get("extra_content")
            .is_none()
    );
}

#[test]
fn an_answer_in_chunks_is_read_as_its_text_and_goes_back_whole() {
    // Mistral's reasoning models answer in chunks, their thinking among them.
    let chunks = json!([{"type": "thinking", "thinking": [{"type": "text", "text": "hmm"}]},
        {"type": "text", "text": "Done."}]);
    let reply = json!({"model": "m", "choices": [{"message": {"content": chunks}}]});
    let completion = read(&reply, "m", 0).unwrap();
    assert_eq!(completion.text.as_deref(), Some("Done."));
    assert_eq!(wire(&completion.message(), "m", &[])["content"], chunks);
}

#[test]
fn a_withheld_reply_is_an_error_and_a_hosts_own_cache_count_is_read() {
    let filtered = json!({"model": "m", "choices": [{"finish_reason": "content_filter",
        "message": {"content": ""}}]});
    assert!(read(&filtered, "m", 0).is_err());
    // Together's: at the top of the usage.
    let reply = json!({"model": "m", "choices": [{"message": {"content": "ok"}}],
        "usage": {"prompt_tokens": 100, "cached_tokens": 60, "completion_tokens": 1}});
    assert_eq!(read(&reply, "m", 0).unwrap().usage.cached_tokens, 60);
}

#[test]
fn a_refusal_is_read_apart_from_the_text_streamed_or_whole() {
    let reply = put_together(
        "data: {\"choices\":[{\"delta\":{\"content\":null,\"refusal\":\"I can't \"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{\"refusal\":\"help.\"},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n",
    );
    let whole = json!({"choices": [{"finish_reason": "stop",
        "message": {"content": null, "refusal": "I can't help."}}]});
    for reply in [reply, whole] {
        let completion = read(&reply, "m", 0).unwrap();
        assert_eq!(completion.text, None);
        assert_eq!(completion.refusal.as_deref(), Some("I can't help."));
    }
    // What most replies hold in that field, and what a host with nothing to say there may.
    for none in [json!(null), json!("")] {
        let reply = json!({"choices": [{"message": {"content": "ok", "refusal": none}}]});
        assert_eq!(read(&reply, "m", 0).unwrap().refusal, None);
    }
}

#[test]
fn what_the_cache_read_and_wrote_is_taken_from_wherever_a_host_says_it() {
    let usage = |usage: Value| {
        let reply = json!({"choices": [{"message": {"content": "ok"}}], "usage": usage});
        read(&reply, "m", 0).unwrap().usage
    };
    // DeepSeek's own API.
    let deepseek = usage(json!({"prompt_tokens": 100, "prompt_cache_hit_tokens": 70,
        "prompt_cache_miss_tokens": 30, "completion_tokens": 1}));
    assert_eq!(deepseek.cached_tokens, 70);
    // A relay that passes on Anthropic's own counts.
    let relayed = usage(json!({"prompt_tokens": 100, "cache_read_input_tokens": 80,
        "cache_creation_input_tokens": 15, "completion_tokens": 1}));
    assert_eq!((relayed.cached_tokens, relayed.written_tokens), (80, 15));
    // A zero in the usual place hides no count said elsewhere.
    let twice = usage(json!({"prompt_tokens": 100, "prompt_cache_hit_tokens": 70,
        "prompt_tokens_details": {"cached_tokens": 0, "cache_write_tokens": 0},
        "cache_creation_input_tokens": 9}));
    assert_eq!((twice.cached_tokens, twice.written_tokens), (70, 9));
}

#[test]
fn cache_marks_go_only_to_the_models_that_take_explicit_breakpoints() {
    let marked = |id: &str| {
        let sent = request_body(
            Wire::OpenRouter,
            &selection_of(id, vec![], Effort::Off),
            Calling::Any,
        );
        sent.to_string().contains("cache_control")
    };
    // The catalog says which models are marked (`ModelEntry::marks`), not the id.
    assert!(marked("marked/model"));
    assert!(!marked("anthropic/by-name-only"));
    let sent = request_body(
        Wire::OpenRouter,
        &selection_of("lab/plain", vec![], Effort::Off),
        Calling::Any,
    );
    assert_eq!(
        sent["messages"][0]["content"], "rules",
        "the content stays a plain string"
    );
}

/// A tool of free text, as `apply_patch` is.
fn patch() -> ToolSpec {
    ToolSpec {
        name: "apply_patch".into(),
        description: "Change files.".into(),
        input: Input::Text("start: /.+/".into()),
    }
}

#[test]
fn a_patch_is_offered_as_a_function_with_one_string_argument() {
    let conversation = [Message::User("goal".into())];
    let tools = [patch()];
    let request = Request {
        tools: &tools,
        ..Request::of(&conversation)
    };
    let body = body(
        Wire::OpenRouter,
        &selection(vec![], Effort::Off),
        &request,
        Switch::Named,
    );
    let function = &body["tools"][0]["function"];
    assert_eq!(function["name"], "apply_patch");
    assert_eq!(function["parameters"]["required"], json!(["input"]));
    assert_eq!(
        function["parameters"]["properties"]["input"]["type"],
        "string"
    );
}

#[test]
fn a_patch_call_is_its_text_coming_in_and_its_one_argument_going_back() {
    let wired = json!({"id": "c1", "function": {"name": "apply_patch",
        "arguments": "{\"input\":\"*** Begin Patch\"}"}});
    let tools = [patch()];
    let call = taken(&json!([wired])).remove(0);
    assert_eq!(call.arguments, json!("*** Begin Patch"));

    let sent = wire(
        &Message::Assistant {
            text: None,
            calls: vec![call],
            carried: vec![],
        },
        "m",
        &tools,
    );
    let arguments = sent["tool_calls"][0]["function"]["arguments"]
        .as_str()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(arguments).unwrap(),
        json!({"input": "*** Begin Patch"})
    );
}

#[test]
fn a_reply_cut_at_the_output_limit_says_so() {
    let reply = |reason: &str| {
        json!({"model": "m", "choices": [{"finish_reason": reason,
            "message": {"content": "The fix is"}}]})
    };
    let cut = read(&reply("length"), "m", 0).unwrap();
    assert_eq!(cut.ending, Ending::Cut);
    assert_eq!(cut.text.as_deref(), Some("The fix is"));
    assert_eq!(read(&reply("stop"), "m", 0).unwrap().ending, Ending::Whole);
}

#[test]
fn a_reply_cut_off_while_the_model_thought_gives_its_thought_as_text() {
    // As OpenRouter streams a reply its output limit cut in the middle of the reasoning.
    let event = |delta: Value, finish: Value| json!({"model": "m", "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]});
    let part = |text: &str| json!([{"type": "reasoning.text", "text": text, "index": 0}]);
    let body: String = [
        event(
            json!({"role": "assistant", "reasoning": "Plan: read a.rs, ",
                "reasoning_details": part("Plan: read a.rs, ")}),
            Value::Null,
        ),
        event(
            json!({"reasoning": "then patch it.", "reasoning_details": part("then patch it.")}),
            Value::Null,
        ),
        event(json!({}), json!("length")),
    ]
    .iter()
    .map(|event| format!("data: {event}\n\n"))
    .chain(["data: [DONE]\n\n".to_string()])
    .collect();
    let cut = read(&put_together(&body), "m", 0).unwrap();
    assert_eq!(cut.ending, Ending::Cut);
    assert!(cut.text.is_none() && cut.calls.is_empty(), "{cut:?}");
    assert_eq!(
        cut.thought.as_deref(),
        Some("Plan: read a.rs, then patch it.")
    );

    // A reasoning only sealed has no text to give.
    let sealed = json!({"model": "m", "choices": [{"finish_reason": "length", "message": {
        "content": null, "reasoning_details": [{"type": "reasoning.encrypted", "data": "x"}]}}]});
    assert_eq!(read(&sealed, "m", 0).unwrap().thought, None);
}

#[test]
fn a_reply_is_held_to_32000_tokens_or_the_models_own_smaller_limit() {
    // OpenRouter sizes a budgeted model's thinking from it (Anthropic: a share of max_tokens):
    // with none, a medium level thought its way through the model's whole limit.
    let unknown = request_body(
        Wire::OpenRouter,
        &selection(vec![], Effort::Off),
        Calling::Any,
    );
    assert_eq!(unknown["max_tokens"], json!(32_000));
    let mut small = selection(vec![], Effort::Off).model().clone();
    small.output = 8_192;
    let sent = request_body(Wire::Plain, &Selection::new(small), Calling::Any);
    assert_eq!(sent["max_tokens"], json!(8_192));
}

#[test]
fn openai_itself_is_held_to_the_limit_by_the_field_its_reasoning_models_take() {
    // OpenAI's reasoning models refuse `max_tokens`: every chat model of its takes the other.
    let sent = request_body(
        Wire::OpenAi,
        &selection(vec![Effort::Low], Effort::Low),
        Calling::Any,
    );
    assert_eq!(sent["max_completion_tokens"], json!(32_000));
    assert_eq!(sent.get("max_tokens"), None);
}

#[test]
fn every_host_is_asked_to_stream_and_all_but_openrouter_for_its_usage_with_it() {
    // Streamed, a reply the output limit cut keeps what its last call wrote (B7), and a long one
    // is waited for while it keeps arriving, however long it is. OpenRouter reports the usage as
    // its own field asks; any other host says it only in a stream asked for it.
    let sent = |wire| {
        let selection = selection(vec![Effort::Low], Effort::Low);
        request_body(wire, &selection, Calling::Any)
    };
    for wire in [Wire::OpenRouter, Wire::OpenAi, Wire::Plain, Wire::Local] {
        assert_eq!(sent(wire)["stream"], json!(true), "{wire:?}");
    }
    assert_eq!(sent(Wire::OpenRouter).get("stream_options"), None);
    for wire in [Wire::OpenAi, Wire::Plain, Wire::Local] {
        let options = sent(wire)["stream_options"].clone();
        assert_eq!(options, json!({"include_usage": true}), "{wire:?}");
    }
}

#[test]
fn a_cut_patch_call_keeps_the_text_it_wrote_and_another_cut_call_its_raw_arguments() {
    let reply = |name: &str, arguments: &str| {
        json!({"model": "m", "choices": [{"finish_reason": "length", "message": {"content": null,
            "tool_calls": [{"id": "c1", "function": {"name": name, "arguments": arguments}}]}}]})
    };
    let bash = ToolSpec {
        name: "bash".into(),
        description: "Run.".into(),
        input: Input::Json(json!({"type": "object"})),
    };
    let tools = [patch(), bash];
    let cut = arrived(
        read(
            &reply("apply_patch", r#"{"input": "*** Begin Patch\n*** Add"#),
            "m",
            0,
        )
        .unwrap(),
        &tools,
        1,
    );
    assert_eq!(cut.calls[0].arguments, json!("*** Begin Patch\n*** Add"));
    // A command cut off midway is not made to look whole.
    let raw = r#"{"command": "rm -r build/ca"#;
    let cut = arrived(read(&reply("bash", raw), "m", 0).unwrap(), &tools, 1);
    assert_eq!(cut.calls[0].arguments, json!(raw));
}

#[test]
fn a_reply_on_the_persons_own_provider_key_costs_what_the_provider_charged_too() {
    let reply = json!({"model": "m", "choices": [{"message": {"content": "ok"}}],
        "usage": {"prompt_tokens": 10, "completion_tokens": 1, "cost": 0.0001, "is_byok": true,
            "cost_details": {"upstream_inference_cost": 0.002}}});
    let cost = read(&reply, "m", 0).unwrap().usage.cost;
    assert!((cost - 0.0021).abs() < 1e-9, "{cost}");
}

#[test]
fn a_local_host_is_asked_to_stream_with_its_usage_and_no_other_hosts_field() {
    let model = contracts::catalog::ModelEntry {
        id: "gemma-4-12b".into(),
        name: "gemma-4-12b".into(),
        efforts: vec![],
        default: Effort::Off,
        context: 16_384,
        output: 4_096,
        marks: false,
        sight: None,
        price: contracts::catalog::Price::Even,
    };
    let sent = request_body(Wire::Local, &Selection::new(model), Calling::Any);
    // Streamed: a reply the limit cuts keeps its last call's text (B7), and the usage comes only
    // when the stream is asked for it.
    assert_eq!(sent["stream"], json!(true));
    assert_eq!(sent["stream_options"], json!({"include_usage": true}));
    assert_eq!(sent["max_tokens"], json!(4_096), "the host's own limit");
    // It says how far it is with the prompt, and how fast it goes, as it works.
    assert_eq!(sent["return_progress"], json!(true));
    assert_eq!(sent["timings_per_token"], json!(true));
    for other in ["usage", "session_id", "reasoning", "prompt_cache_key"] {
        assert_eq!(sent.get(other), None, "{other}");
    }
    assert_eq!(sent["messages"][0]["content"], "rules", "no cache mark");
    assert_eq!(sent["tools"][0]["function"]["name"], "read");
}

#[test]
fn a_local_hosts_stream_is_read_with_its_usage_and_what_it_took_from_its_cache() {
    // As llama.cpp's server streams it: the deltas, the finish with its timings, then the usage
    // alone in an event with no choice.
    let stream = concat!(
        "data: {\"choices\":[{\"finish_reason\":null,\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":null}}],\"model\":\"gemma-4-12b\"}\n\n",
        "data: {\"choices\":[{\"finish_reason\":null,\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"type\":\"function\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\"}}]}}]}\n\n",
        "data: {\"choices\":[{\"finish_reason\":null,\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"command\\\":\\\"ls\\\"}\"}}]}}]}\n\n",
        "data: {\"choices\":[{\"finish_reason\":\"tool_calls\",\"index\":0,\"delta\":{}}],\"timings\":{\"cache_n\":3900,\"prompt_n\":90,\"predicted_n\":30}}\n\n",
        "data: {\"choices\":[],\"usage\":{\"completion_tokens\":30,\"prompt_tokens\":3990,\"total_tokens\":4020}}\n\n",
        "data: [DONE]\n\n",
    );
    let whole = put_together(stream);
    let completion = read(&whole, "gemma-4-12b", 5).unwrap();
    assert_eq!(completion.calls[0].arguments, json!({"command": "ls"}));
    assert_eq!(completion.usage.input_tokens, 3_990);
    assert_eq!(completion.usage.output_tokens, 30);
    assert_eq!(completion.usage.cached_tokens, 3_900);
    assert_eq!(completion.ending, Ending::Whole);
}

#[test]
fn a_host_whose_settings_say_its_output_keeps_the_levels_bound() {
    // A benchmark's proxy names the model's longest reply (here most of its window): a reply
    // that long would outlast the request's time, and thinking that runs away is paid whole.
    let model = |output| contracts::catalog::ModelEntry {
        id: "org/Model-1.0:prov".into(),
        name: "org/Model-1.0:prov".into(),
        efforts: Effort::ALL.to_vec(),
        default: Effort::Off,
        context: 123_457,
        output,
        marks: false,
        sight: None,
        price: contracts::catalog::Price::Even,
    };
    let at = |output| {
        Selection::new(model(output))
            .with_effort(Effort::High)
            .unwrap()
    };
    let long = limited(Wire::Plain, &at(76_543));
    assert_eq!(long["max_tokens"], json!(32_000));
    assert_eq!(long["reasoning_effort"], json!("high"));
    // A limit under the bound is the model's own, sent as said.
    assert_eq!(limited(Wire::Plain, &at(8_192))["max_tokens"], json!(8_192));
}

fn limited(wire: Wire, selection: &Selection) -> Value {
    let conversation = [Message::User("goal".into())];
    let request = Request::of(&conversation);
    body(wire, selection, &request, Switch::Named)
}

#[test]
fn the_reasoning_a_reply_counts_apart_and_who_served_it_are_read() {
    let reply = json!({"model": "m", "provider": "DeepInfra",
        "choices": [{"message": {"content": "ok"}}],
        "usage": {"prompt_tokens": 100, "completion_tokens": 40,
                  "completion_tokens_details": {"reasoning_tokens": 25}}});
    let usage = read(&reply, "m", 0).unwrap().usage;
    assert_eq!(
        (usage.reasoning_tokens, usage.provider.as_str()),
        (Some(25), "DeepInfra")
    );
    // A host that does not count it apart says nothing of it, rather than zero.
    let plain = json!({"choices": [{"message": {"content": "ok"}}],
        "usage": {"prompt_tokens": 100, "completion_tokens": 40}});
    let usage = read(&plain, "m", 0).unwrap().usage;
    assert_eq!(
        (usage.reasoning_tokens, usage.provider.as_str()),
        (None, "")
    );
}

/// `reply`'s calls as the agent takes them, in a conversation of two messages.
fn taken(calls: &Value) -> Vec<ToolCall> {
    let bash = ToolSpec {
        name: "bash".into(),
        description: "Run.".into(),
        input: Input::Json(json!({"type": "object"})),
    };
    let reply = json!({"choices": [{"finish_reason": "tool_calls",
        "message": {"content": null, "tool_calls": calls}}]});
    arrived(read(&reply, "m", 0).unwrap(), &[patch(), bash], 2).calls
}

#[test]
fn a_call_with_no_id_or_anothers_is_given_one_of_its_own() {
    // Dropped, the reply would read as an answer with no call, and end the task.
    let call = |id: Value| json!({"id": id, "function": {"name": "bash", "arguments": "{}"}});
    let calls = taken(&json!([
        call(json!(null)),
        call(json!("a")),
        call(json!("a"))
    ]));
    let ids: Vec<&str> = calls.iter().map(|call| call.id.as_str()).collect();
    assert_eq!(ids, ["call_2_0", "a", "call_2_2"]);
}

#[test]
fn a_tool_called_by_a_name_that_can_mean_no_other_is_that_tool() {
    let call = |name: &str| json!([{"id": "a", "function": {"name": name, "arguments": "{}"}}]);
    for name in ["Bash", "functions.bash", "bash"] {
        assert_eq!(taken(&call(name))[0].name, "bash", "{name}");
    }
    assert_eq!(taken(&call("shell"))[0].name, "shell", "not guessed at");
}

#[test]
fn a_replys_limit_fits_in_what_the_prompt_leaves_of_the_window() {
    // A strict host refuses a request whose prompt and limit together pass the window.
    let model = contracts::catalog::ModelEntry {
        id: "lab/model".into(),
        name: "Model".into(),
        efforts: vec![],
        default: Effort::Off,
        context: 131_072,
        output: 131_072,
        marks: false,
        sight: None,
        price: contracts::catalog::Price::Even,
    };
    let limit = |chars: usize| {
        let conversation = [Message::User("x".repeat(chars))];
        let request = Request::of(&conversation);
        let selection = Selection::new(model.clone());
        body(Wire::Plain, &selection, &request, Switch::Named)["max_tokens"].as_u64()
    };
    assert_eq!(limit(1_000), Some(32_000));
    let near = limit(330_000).unwrap();
    assert!((16_384..24_000).contains(&near), "{near}");
}

#[test]
fn the_end_of_the_request_before_is_marked_too_so_a_long_turn_still_reads_the_cache() {
    // A cache is looked for a bounded way back from each mark (20 blocks on Anthropic's models):
    // a turn of many calls would put the last request's end out of reach of the newest mark.
    let message = |role: &str| json!({"role": role, "content": "x"});
    let mut roles = vec!["system", "user", "user", "assistant", "tool", "assistant"];
    roles.extend(["tool"; 25]);
    let marked: Vec<usize> = (cached(roles.iter().map(|role| message(role)).collect()).iter())
        .enumerate()
        .filter(|(_, message)| message["content"][0]["cache_control"].is_object())
        .map(|(at, _)| at)
        .collect();
    assert_eq!(
        marked,
        [0, 1, 4, 30],
        "four marks, as many as a request may hold"
    );
}

#[test]
fn an_appended_question_keeps_every_mark_of_the_preceding_request_on_the_same_messages() {
    let conversation = [
        Message::System("rules".into()),
        Message::User("<context>".into()),
        Message::User("fix it".into()),
        Message::Assistant {
            text: Some("Looking.".into()),
            calls: vec![ToolCall {
                id: "c1".into(),
                name: "bash".into(),
                arguments: json!({"command": "ls"}),
            }],
            carried: vec![],
        },
        Message::ToolResult {
            id: "c1".into(),
            content: "a.rs".into(),
            seen: vec![],
            failed: false,
        },
    ];
    let selection = selection_of("marked/claude-x", vec![], Effort::Off);
    let prior = body(
        Wire::OpenRouter,
        &selection,
        &Request::of(&conversation),
        Switch::Named,
    );
    let mut asked = conversation.to_vec();
    asked.push(Message::User("Summarize the conversation so far.".into()));
    let asked = body(
        Wire::OpenRouter,
        &selection,
        &Request {
            preserve_prefix: Some(conversation.len()),
            ..Request::of(&asked)
        },
        Switch::Named,
    );
    let prior_messages = prior["messages"].as_array().unwrap();
    assert_eq!(
        &asked["messages"].as_array().unwrap()[..prior_messages.len()],
        prior_messages.as_slice(),
        "the whole prefix, including every cache_control mark, is byte-identical"
    );
    assert_eq!(asked["model"], prior["model"]);
    assert_eq!(asked["tools"], prior["tools"]);
    assert_eq!(
        asked["messages"].as_array().unwrap().len(),
        prior_messages.len() + 1
    );
    assert!(
        asked["messages"][prior_messages.len()]["content"][0]["cache_control"].is_null(),
        "only the appended question is new and carries no mark: {asked}"
    );
    assert_eq!(
        asked.to_string().matches("cache_control").count(),
        4,
        "the same four marks, not five: {asked}"
    );
}
