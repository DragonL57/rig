#[path = "support/http.rs"]
mod http;
#[path = "support/bodies_model.rs"]
mod bodies_model;

use serde_json::{json, Value};

use rig::config::Limits;
use rig::message::{
    ActionKind, AgentRequest, EnvOutput, GetSubagentResultRequest, Message, ObservationDetail,
    SteerSubagentRequest, SubagentObservation, ToolCall, ToolFunction, ToolSet, TOOL_AGENT, TOOL_BASH,
    TOOL_GET_RESULT, TOOL_STEER,
};
use rig::model::{format_observation_messages, parse_actions, Model, ModelConfig, OpenAiModel};
use bodies_model::*;
use http::*;

fn model_for(server: &FakeServer, limits: Limits, allowed: ToolSet) -> OpenAiModel {
    let config = ModelConfig {
        model: "test-model".to_string(),
        api_base: server.url(),
        api_key: "sk-secret-key-123".to_string(),
        limits,
        session_id: "test-session-id".to_string(),
    };
    OpenAiModel::new(config).expect("model").with_allowed_tools(allowed)
}

fn call(name: &str, arguments: Value, id: &str) -> ToolCall {
    ToolCall {
        id: id.to_string(),
        kind: "function".to_string(),
        function: ToolFunction {
            name: name.to_string(),
            arguments: arguments.to_string(),
        },
    }
}

fn summary_body(content: &str, finish_reason: &str, usage: (u64, u64)) -> String {
    json!({
        "id": "chatcmpl-summary",
        "object": "chat.completion",
        "model": "test-model",
        "choices": [{
            "index": 0,
            "finish_reason": finish_reason,
            "message": {"role": "assistant", "content": content}
        }],
        "usage": {"prompt_tokens": usage.0, "completion_tokens": usage.1}
    })
    .to_string()
}

fn summary_body_cached(
    content: &str,
    finish_reason: &str,
    prompt_tokens: u64,
    completion_tokens: u64,
    cached_tokens: u64,
) -> String {
    json!({
        "id": "chatcmpl-summary",
        "object": "chat.completion",
        "model": "test-model",
        "choices": [{
            "index": 0,
            "finish_reason": finish_reason,
            "message": {"role": "assistant", "content": content}
        }],
        "usage": {
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "prompt_tokens_details": {"cached_tokens": cached_tokens}
        }
    })
    .to_string()
}

#[test]
fn tool_spec_names_match_action_kind_tags() {
    let tags = [
        (TOOL_BASH, ActionKind::Bash { command: "echo hi".into() }),
        (
            TOOL_AGENT,
            ActionKind::Agent(AgentRequest {
                prompt: "p".into(),
                description: "d".into(),
                subagent_type: "implementer".into(),
                name: None,
                model: None,
                max_turns: None,
                run_in_background: true,
                resume: None,
                inherit_context: false,
            }),
        ),
        (
            TOOL_GET_RESULT,
            ActionKind::GetSubagentResult(GetSubagentResultRequest {
                agent_id: "implementer-1".into(),
                wait: false,
                verbose: false,
            }),
        ),
        (
            TOOL_STEER,
            ActionKind::SteerSubagent(SteerSubagentRequest {
                agent_id: "implementer-1".into(),
                message: "stop".into(),
            }),
        ),
    ];
    for (name, kind) in tags {
        let value = serde_json::to_value(&kind).expect("serialize kind");
        assert_eq!(value["tool"], name);
        let back: ActionKind = serde_json::from_value(value).expect("deserialize kind");
        assert_eq!(back, kind);
    }
}

#[test]
fn request_tools_follow_the_toolset() {
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body("echo hi", "c1")),
        Reply::ok(chat_tool_call_body("echo hi", "c2")),
    ]);
    let bash_only = model_for(&server, Limits::default(), ToolSet::bash_only());
    let messages = vec![Message::system("sys"), Message::user("task")];
    let _ = bash_only.query(&messages, None).expect("bash query");
    let all = model_for(&server, Limits::default(), ToolSet::all());
    let _ = all.query(&messages, None).expect("all query");
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].authorization.as_deref(), Some("Bearer sk-secret-key-123"));
    let bash_tools = requests[0].body["tools"].as_array().expect("tools");
    assert_eq!(bash_tools.len(), 1);
    assert_eq!(bash_tools[0]["function"]["name"], "bash");
    let all_tools = requests[1].body["tools"].as_array().expect("tools");
    let names: Vec<&str> = all_tools
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["bash", "Agent", "get_subagent_result", "steer_subagent"]);
    for tool in all_tools {
        let params = &tool["function"]["parameters"];
        assert_eq!(params["type"], "object");
        assert!(params["required"].is_array(), "required schema for {}", tool["function"]["name"]);
        assert_eq!(params["additionalProperties"], false);
    }
    let agent_required = all_tools[1]["function"]["parameters"]["required"].as_array().unwrap();
    let required: Vec<&str> = agent_required.iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(required, vec!["prompt", "description", "subagent_type"]);
}

#[test]
fn parse_actions_accepts_all_tools_with_defaults() {
    let allowed = ToolSet::all();
    let calls = vec![
        call("bash", json!({"command": "echo hi"}), "c1"),
        call(
            "Agent",
            json!({"prompt": "do it", "description": "work", "subagent_type": "implementer"}),
            "c2",
        ),
        call("get_subagent_result", json!({"agent_id": "implementer-1"}), "c3"),
        call("steer_subagent", json!({"agent_id": "implementer-1", "message": "hurry"}), "c4"),
    ];
    let actions = parse_actions(&calls, Some("tool_calls"), &allowed).expect("valid actions");
    assert_eq!(actions.len(), 4);
    assert_eq!(actions[0].tool_call_id.as_deref(), Some("c1"));
    assert_eq!(actions[0].kind, ActionKind::Bash { command: "echo hi".into() });
    let ActionKind::Agent(request) = &actions[1].kind else { panic!("agent action") };
    assert_eq!(request.prompt, "do it");
    assert_eq!(request.description, "work");
    assert_eq!(request.subagent_type, "implementer");
    assert!(request.run_in_background, "run_in_background defaults true");
    assert!(!request.inherit_context, "inherit_context defaults false");
    assert_eq!(request.name, None);
    let ActionKind::GetSubagentResult(get) = &actions[2].kind else { panic!("get action") };
    assert!(!get.wait);
    assert!(!get.verbose);
    let ActionKind::SteerSubagent(steer) = &actions[3].kind else { panic!("steer action") };
    assert_eq!(steer.message, "hurry");
}

#[test]
fn parse_actions_rejects_bad_arguments_and_disallowed_tools() {
    let all = ToolSet::all();
    let bash_only = ToolSet::bash_only();
    let cases: Vec<(Vec<ToolCall>, ToolSet, &str)> = vec![
        (vec![call("nope", json!({}), "c1")], all, "Unknown tool"),
        (
            vec![call("Agent", json!({"prompt": "p", "description": "d", "subagent_type": "implementer"}), "c1")],
            bash_only,
            "not available",
        ),
        (vec![call("bash", json!({}), "c1")], all, "Missing 'command'"),
        (vec![call("bash", json!({"command": ""}), "c1")], all, "non-empty"),
        (vec![call("bash", json!({"command": 7}), "c1")], all, "must be a string"),
        (vec![call("bash", json!({"command": "x", "extra": 1}), "c1")], all, "Unknown argument"),
        (
            vec![call("Agent", json!({"prompt": "p", "description": "d"}), "c1")],
            all,
            "subagent_type",
        ),
        (
            vec![call("Agent", json!({"prompt": "p", "description": "d", "subagent_type": "implementer", "max_turns": 0}), "c1")],
            all,
            "max_turns",
        ),
        (
            vec![call("Agent", json!({"prompt": "p", "description": "d", "subagent_type": "implementer", "bogus": true}), "c1")],
            all,
            "bogus",
        ),
        (vec![call("get_subagent_result", json!({"agent_id": ""}), "c1")], all, "agent_id"),
        (vec![call("steer_subagent", json!({"agent_id": "a", "message": ""}), "c1")], all, "message"),
        (vec![], all, "No tool calls"),
    ];
    for (calls, allowed, needle) in cases {
        let error = parse_actions(&calls, Some("tool_calls"), &allowed).expect_err("must reject");
        assert!(error.contains(needle), "error {error:?} should mention {needle:?}");
    }
}

#[test]
fn extra_actions_round_trip_without_flatten() {
    let calls = vec![call(
        "Agent",
        json!({"prompt": "p", "description": "d", "subagent_type": "implementer", "run_in_background": false}),
        "c1",
    )];
    let actions = parse_actions(&calls, Some("tool_calls"), &ToolSet::all()).expect("actions");
    let extra = json!({"actions": actions});
    let message = Message::assistant(None, calls, extra);
    let back = message.try_actions().expect("round trip");
    assert_eq!(back, actions);
    let raw = serde_json::to_value(&message.extra).unwrap();
    assert_eq!(raw["actions"][0]["kind"]["tool"], "Agent");
    assert!(raw["actions"][0].get("tool").is_none(), "no flattened duplicate tool key");
}

#[test]
fn summarize_sends_system_user_without_tools_and_uses_override_model() {
    let server = FakeServer::start(vec![Reply::ok(summary_body("  summary text  ", "stop", (100, 50)))]);
    let limits = Limits {
        input_cost_per_mtok: Some(2.0),
        output_cost_per_mtok: Some(8.0),
        ..Limits::default()
    };
    let model = model_for(&server, limits, ToolSet::all());
    let summary = model
        .summarize(Some("override-model"), "system prompt", "user prompt", None)
        .expect("summary");
    assert_eq!(summary.text, "summary text");
    assert_eq!(summary.usage.prompt_tokens, 100);
    assert_eq!(summary.usage.completion_tokens, 50);
    assert!((summary.cost_usd - 0.0006).abs() < 1e-9, "cost {}", summary.cost_usd);
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].body["model"], "override-model");
    assert!(requests[0].body.get("tools").is_none(), "summarize sends no tools");
    assert_eq!(requests[0].body["messages"][0]["role"], "system");
    assert_eq!(requests[0].body["messages"][1]["role"], "user");
    assert_eq!(requests[0].body["max_tokens"], 4096);
}

#[test]
fn summarize_retries_retryable_status_and_rejects_bad_responses() {
    let server = FakeServer::start(vec![
        Reply::status(503, "{\"error\":\"busy\"}"),
        Reply::ok(summary_body("ok summary", "stop", (1, 1))),
    ]);
    let limits = Limits { retries: 1, retry_base_ms: 1, ..Limits::default() };
    let model = model_for(&server, limits, ToolSet::bash_only());
    let summary = model.summarize(None, "s", "u", None).expect("retry then summary");
    assert_eq!(summary.text, "ok summary");
    assert_eq!(server.requests().len(), 2);

    let bad_cases = vec![
        Reply::status(400, "{\"error\":\"bad\"}"),
        Reply::ok(summary_body("x", "length", (1, 1))),
        Reply::ok(json!({
            "choices": [{"finish_reason": "tool_calls", "message": {"role": "assistant", "content": "x", "tool_calls": [{"id": "c", "type": "function", "function": {"name": "bash", "arguments": "{}"}}]}}],
            "usage": {"prompt_tokens": 1, "completion_tokens": 1}
        }).to_string()),
        Reply::ok(summary_body("   ", "stop", (1, 1))),
        Reply::ok("not json"),
    ];
    for reply in bad_cases {
        let server = FakeServer::start(vec![reply]);
        let model = model_for(&server, Limits { retries: 0, retry_base_ms: 1, ..Limits::default() }, ToolSet::bash_only());
        let error = model.summarize(None, "s", "u", None).expect_err("must reject");
        let text = error.to_string();
        assert!(text.contains("model:"), "error text: {text}");
        assert!(!text.contains("sk-secret-key-123"), "error redacts the key: {text}");
    }
}

#[test]
fn bash_observation_json_is_unchanged() {
    let call = call("bash", json!({"command": "echo hi"}), "c1");
    let actions = parse_actions(&[call], Some("tool_calls"), &ToolSet::all()).expect("actions");
    let output = EnvOutput {
        output: "hi\n".to_string(),
        offload_path: None,
        detail: ObservationDetail::Bash { returncode: 0, exception_info: String::new() },
    };
    let messages = format_observation_messages(&actions, &[output], Some("secret"));
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].role, "tool");
    assert_eq!(messages[0].tool_call_id.as_deref(), Some("c1"));
    let content: Value = serde_json::from_str(messages[0].content.as_deref().unwrap()).expect("json");
    assert_eq!(content["command"], "echo hi");
    assert_eq!(content["returncode"], 0);
    assert_eq!(content["output"], "hi\n");
    assert_eq!(content["exception_info"], "");
    assert!(content["timestamp"].is_number());
    assert!(content.get("elided_chars").is_none());
    assert!(content.get("offloaded_path").is_none());
}

#[test]
fn subagent_and_skipped_observations_use_typed_fields_and_redact() {
    let calls = vec![
        call("get_subagent_result", json!({"agent_id": "implementer-1", "verbose": true}), "c1"),
        call("steer_subagent", json!({"agent_id": "implementer-1", "message": "go"}), "c2"),
        call("bash", json!({"command": "echo later"}), "c3"),
    ];
    let actions = parse_actions(&calls, Some("tool_calls"), &ToolSet::all()).expect("actions");
    let secret = "sk-secret-key-123";
    let long = format!("{secret} {}", "x".repeat(12_000));
    let outputs = vec![
        EnvOutput {
            output: long.clone(),
            offload_path: Some("/tmp/out.txt".to_string()),
            detail: ObservationDetail::Subagent(SubagentObservation {
                agent_id: Some("implementer-1".into()),
                name: Some("worker".into()),
                role: Some("implementer".into()),
                status: "finished".into(),
                exit_status: Some("Submitted".into()),
                steps: Some(3),
                cost_usd: Some(0.25),
                trajectory: Some("/tmp/traj.json".into()),
                message: None,
                verbose_messages: Some(vec![Message::user(format!("hello {secret}"))]),
            }),
        },
        EnvOutput {
            output: String::new(),
            offload_path: None,
            detail: ObservationDetail::Subagent(SubagentObservation {
                agent_id: Some("implementer-1".into()),
                status: "steered".into(),
                ..SubagentObservation::default()
            }),
        },
        EnvOutput {
            output: String::new(),
            offload_path: None,
            detail: ObservationDetail::Skipped {
                tool: "bash".into(),
                reason: "submit deferred".into(),
            },
        },
    ];
    let messages = format_observation_messages(&actions, &outputs, Some(secret));
    assert_eq!(messages.len(), 3);
    let first: Value = serde_json::from_str(messages[0].content.as_deref().unwrap()).expect("json");
    assert_eq!(first["tool"], "get_subagent_result");
    assert_eq!(first["agent_id"], "implementer-1");
    assert_eq!(first["status"], "finished");
    assert_eq!(first["exit_status"], "Submitted");
    assert_eq!(first["steps"], 3);
    assert_eq!(first["cost_usd"], 0.25);
    assert_eq!(first["trajectory"], "/tmp/traj.json");
    assert_eq!(first["offloaded_path"], "/tmp/out.txt");
    assert!(first["elided_chars"].as_u64().unwrap() > 0);
    assert!(first["result"].as_str().unwrap().starts_with("<redacted>"));
    assert!(!messages[0].content.as_deref().unwrap().contains(secret));
    let verbose = first["messages"].as_array().expect("verbose messages");
    assert_eq!(verbose[0]["content"], "hello <redacted>");
    let second: Value = serde_json::from_str(messages[1].content.as_deref().unwrap()).expect("json");
    assert_eq!(second["tool"], "steer_subagent");
    assert_eq!(second["status"], "steered");
    let third: Value = serde_json::from_str(messages[2].content.as_deref().unwrap()).expect("json");
    assert_eq!(third["tool"], "bash");
    assert_eq!(third["status"], "skipped");
    assert_eq!(third["reason"], "submit deferred");
    assert_eq!(messages[2].tool_call_id.as_deref(), Some("c3"));
}

#[test]
fn format_error_wording_follows_the_toolset() {
    let server = FakeServer::start(vec![
        Reply::ok(chat_text_body("done")),
        Reply::ok(chat_text_body("done")),
    ]);
    let messages = vec![Message::system("sys"), Message::user("task")];
    let bash_only = model_for(&server, Limits::default(), ToolSet::bash_only());
    let first = match bash_only.query(&messages, None).expect("query") {
        rig::model::QueryResult::FormatError(message) => message,
        _ => panic!("expected format error"),
    };
    let first_text = first.content.unwrap();
    assert!(first_text.contains("the bash tool with one command argument"), "text: {first_text}");
    let all = model_for(&server, Limits::default(), ToolSet::all());
    let second = match all.query(&messages, None).expect("query") {
        rig::model::QueryResult::FormatError(message) => message,
        _ => panic!("expected format error"),
    };
    let second_text = second.content.unwrap();
    assert!(second_text.contains("Agent"), "text: {second_text}");
    assert!(second_text.contains("get_subagent_result"), "text: {second_text}");
    assert!(second_text.contains("steer_subagent"), "text: {second_text}");
}

#[test]
fn summarize_sends_session_header_and_reasoning_effort_and_counts_cached_tokens() {
    let server = FakeServer::start(vec![Reply::ok(summary_body_cached(
        "summary text",
        "stop",
        100,
        50,
        80,
    ))]);
    let limits = Limits {
        reasoning_effort: Some("max".to_string()),
        input_cost_per_mtok: Some(1.0),
        output_cost_per_mtok: Some(2.0),
        cache_read_cost_per_mtok: Some(0.25),
        ..Limits::default()
    };
    let model = model_for(&server, limits, ToolSet::all());
    let summary = model
        .summarize(None, "system prompt", "user prompt", None)
        .expect("summary");
    assert_eq!(summary.usage.prompt_tokens, 100);
    assert_eq!(summary.usage.completion_tokens, 50);
    assert_eq!(summary.usage.cached_tokens, 80);
    assert!((summary.cost_usd - 0.00014).abs() < 1e-9, "cost {}", summary.cost_usd);
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].header("CommandCode-Session-Id"), Some("test-session-id"));
    assert_eq!(requests[0].body["reasoning_effort"], "max");
}

