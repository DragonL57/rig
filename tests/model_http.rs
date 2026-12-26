#[path = "support/http.rs"]
mod http;
#[path = "support/recording_env.rs"]
mod recording_env;
#[path = "support/vars.rs"]
mod vars;
#[path = "support/bodies_model.rs"]
mod bodies_model;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use time::format_description::well_known::Rfc2822;
use time::OffsetDateTime;

use rig::agent::{Agent, AgentConfig, TrajectoryWriter};
use rig::config::Limits;
use rig::env::ExecOutcome;
use rig::message::{Action, ActionKind, EnvOutput, Message, ObservationDetail, ToolCall, ToolFunction, ToolSet};
use rig::model::{new_session_id, parse_actions, Model, ModelConfig, OpenAiModel, QueryResult};
use bodies_model::*;
use http::*;
use recording_env::*;
use vars::base_vars;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-model-http-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn chat_tool_call_body_usage(command: &str, id: &str, prompt_tokens: u64, completion_tokens: u64) -> String {
    json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "model": "test-model",
        "choices": [{
            "index": 0,
            "finish_reason": "tool_calls",
            "message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": id,
                    "type": "function",
                    "function": {"name": "bash", "arguments": json!({"command": command}).to_string()}
                }]
            }
        }],
        "usage": {"prompt_tokens": prompt_tokens, "completion_tokens": completion_tokens, "total_tokens": prompt_tokens + completion_tokens}
    })
    .to_string()
}

fn chat_tool_call_body_cached(
    command: &str,
    id: &str,
    prompt_tokens: u64,
    completion_tokens: u64,
    cached_tokens: u64,
) -> String {
    json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "model": "test-model",
        "choices": [{
            "index": 0,
            "finish_reason": "tool_calls",
            "message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": id,
                    "type": "function",
                    "function": {"name": "bash", "arguments": json!({"command": command}).to_string()}
                }]
            }
        }],
        "usage": {
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "total_tokens": prompt_tokens + completion_tokens,
            "prompt_tokens_details": {"cached_tokens": cached_tokens}
        }
    })
    .to_string()
}

fn model_for(server: &FakeServer, limits: Limits, secret: &str) -> OpenAiModel {
    let config = ModelConfig {
        model: "test-model".to_string(),
        api_base: server.url(),
        api_key: secret.to_string(),
        limits,
        session_id: "test-session-id".to_string(),
    };
    OpenAiModel::new(config).expect("model")
}

fn agent_config(dir: &Path, limits: Limits) -> AgentConfig {
    AgentConfig {
        system_text: "You are rig.".to_string(),
        instance_template: "Task: {{task}}".to_string(),
        limits,
        max_consecutive_format_errors: 3,
        trajectory: Some(TrajectoryWriter::new(dir.join("run").join("trajectory.json"))),
    }
}

fn bash_output(output: &str) -> EnvOutput {
    EnvOutput {
        output: output.to_string(),
        offload_path: None,
        detail: ObservationDetail::Bash { returncode: 0, exception_info: String::new() },
    }
}

fn completed(output: &str) -> ExecOutcome {
    ExecOutcome::Completed(bash_output(output))
}

fn unknown_tool_body(tool_name: &str, command: &str, id: &str) -> String {
    json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "model": "test-model",
        "choices": [{
            "index": 0,
            "finish_reason": "tool_calls",
            "message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": id,
                    "type": "function",
                    "function": {"name": tool_name, "arguments": json!({"command": command}).to_string()}
                }]
            }
        }],
        "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15, "prompt_tokens_details": {"cached_tokens": 4}}
    })
    .to_string()
}

fn chat_tool_call_body_reasoning(command: &str, id: &str, reasoning: Option<Value>) -> String {
    let mut body: Value = serde_json::from_str(&chat_tool_call_body_usage(command, id, 10, 5))
        .expect("tool call body json");
    let message = body["choices"][0]["message"]
        .as_object_mut()
        .expect("message object");
    match reasoning {
        Some(value) => {
            message.insert("reasoning_content".to_string(), value);
        }
        None => {
            message.remove("reasoning_content");
        }
    }
    body.to_string()
}

fn run_reasoning_scenario(name: &str, reasoning: Option<Value>) -> (Vec<RequestRecord>, Value) {
    let dir = temp_dir(name);
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body_reasoning("echo hi", "call-1", reasoning)),
        Reply::ok(chat_tool_call_body(
            "echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT",
            "call-2",
        )),
    ]);
    let model = model_for(&server, Limits::default(), "sk-secret");
    let env = RecordingEnv::new(vec![
        completed("hi\n"),
        ExecOutcome::Submitted {
            submission: "all done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nall done"),
        },
    ]);
    let mut agent = Agent::new(model, env, agent_config(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    let trajectory: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory"),
    )
    .expect("trajectory json");
    (requests, trajectory)
}

fn assert_call_one_reasoning(messages: &[Value], expected: Option<&str>) {
    let assistant = messages
        .iter()
        .find(|message| {
            message["role"] == "assistant" && message["tool_calls"][0]["id"] == "call-1"
        })
        .expect("first assistant message");
    match expected {
        Some(text) => assert_eq!(assistant["reasoning_content"], text),
        None => assert!(
            assistant.get("reasoning_content").is_none(),
            "reasoning_content must be absent: {assistant}"
        ),
    }
}

#[test]
fn reasoning_content_replays_on_following_request() {
    let reasoning = format!("think {}\nend", "x".repeat(788));
    assert_eq!(reasoning.chars().count(), 798);
    let (requests, trajectory) =
        run_reasoning_scenario("reasoning-replay", Some(Value::String(reasoning.clone())));
    assert_call_one_reasoning(
        requests[1].body["messages"].as_array().expect("request messages"),
        Some(&reasoning),
    );
    assert_call_one_reasoning(
        trajectory["messages"].as_array().expect("stored messages"),
        Some(&reasoning),
    );
    assert_eq!(trajectory["trajectory_format"], "rig-1.2");
}

#[test]
fn reasoning_content_empty_null_and_missing_wire_shapes() {
    let cases = [
        ("reasoning-empty", Some(json!("")), Some("")),
        ("reasoning-null", Some(Value::Null), None),
        ("reasoning-missing", None, None),
    ];
    for (name, reasoning, expected) in cases {
        let (requests, trajectory) = run_reasoning_scenario(name, reasoning);
        assert_call_one_reasoning(
            requests[1].body["messages"].as_array().expect("request messages"),
            expected,
        );
        assert_call_one_reasoning(
            trajectory["messages"].as_array().expect("stored messages"),
            expected,
        );
    }
}

#[test]
fn reasoning_content_wrong_type_is_a_format_error() {
    for wrong in [json!(7), json!(true), json!({}), json!([])] {
        let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body_reasoning(
            "echo hi",
            "call-1",
            Some(wrong),
        ))]);
        let model = model_for(&server, Limits::default(), "sk-secret");
        let result = model
            .query(&[Message::user("demo")], None)
            .expect("query result");
        match result {
            QueryResult::FormatError(message) => {
                let content = message.content.as_deref().unwrap_or("");
                assert!(content.contains("reasoning_content"), "content: {content}");
                assert!(content.contains("string or null"), "content: {content}");
            }
            QueryResult::Message(_) => panic!("wrong reasoning_content type was accepted"),
        }
    }
}

#[test]
fn fake_server_run_submits_and_trajectory_redacts_key() {
    let dir = temp_dir("submit");
    let secret = "sk-secret-key-123";
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body("echo hi", "call-1")),
        Reply::ok(chat_tool_call_body("echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT", "call-2")),
    ]);
    let model = model_for(&server, Limits::default(), secret);
    let env = RecordingEnv::new(vec![
        completed("hi\n"),
        ExecOutcome::Submitted {
            submission: "all done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nall done"),
        },
    ]);
    let mut agent = Agent::new(model, env, agent_config(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.submission, "all done");

    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(request.authorization.as_deref(), Some("Bearer sk-secret-key-123"));
        assert_eq!(request.body["model"], "test-model");
        assert_eq!(request.body["tools"][0]["function"]["name"], "bash");
        assert_eq!(request.body["max_tokens"], 4096);
    }
    assert_eq!(requests[0].body["messages"][0]["role"], "system");
    assert_eq!(requests[0].body["messages"][1]["role"], "user");
    assert!(requests[1].body["messages"].as_array().unwrap().iter().any(|m| m["role"] == "tool"));

    let trajectory_text = std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory");
    assert!(!trajectory_text.contains(secret), "trajectory text never contains the API key");
    let trajectory: serde_json::Value = serde_json::from_str(&trajectory_text).expect("json");
    assert_eq!(trajectory["trajectory_format"], "rig-1.2");
    assert_eq!(trajectory["info"]["model"]["api_key"], "<redacted>");
    assert_eq!(trajectory["info"]["exit_status"], "Submitted");
    let last = trajectory["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["role"], "exit");
    assert_eq!(last["extra"]["exit_status"], "Submitted");
}

#[test]
fn no_tool_call_is_a_format_error_and_three_end_repeated_format_error() {
    let dir = temp_dir("format");
    let server = FakeServer::start(vec![
        Reply::ok(chat_text_body("plain text one")),
        Reply::ok(chat_text_body("plain text two")),
        Reply::ok(chat_text_body("plain text three")),
    ]);
    let model = model_for(&server, Limits::default(), "sk-secret");
    let env = RecordingEnv::new(Vec::new());
    let mut agent = Agent::new(model, env, agent_config(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "RepeatedFormatError");
    assert_eq!(server.requests().len(), 3);
    assert_eq!(agent.messages().iter().filter(|m| m.role == "user").count(), 4, "task plus three format-error messages");
    let format_errors: Vec<String> = agent
        .messages()
        .iter()
        .filter(|m| m.role == "user")
        .skip(1)
        .filter_map(|m| m.content.clone())
        .collect();
    assert_eq!(format_errors.len(), 3);
    for content in &format_errors {
        assert!(content.contains("Tool call error"), "content: {content}");
        assert!(
            content.contains("Model stopped without calling a tool"),
            "content: {content}"
        );
    }
    let trajectory_text = std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory");
    assert!(!trajectory_text.contains("sk-secret"));
    let trajectory: serde_json::Value = serde_json::from_str(&trajectory_text).expect("json");
    assert_eq!(trajectory["messages"].as_array().unwrap().last().unwrap()["extra"]["exit_status"], "RepeatedFormatError");
}

#[test]
fn auth_failure_is_fatal_without_retry() {
    let dir = temp_dir("auth");
    let secret = "sk-secret-auth";
    let server = FakeServer::start(vec![Reply::status(
        401,
        json!({"error": {"message": format!("invalid key {secret}")}}).to_string(),
    )]);
    let model = model_for(&server, Limits::default(), secret);
    let env = RecordingEnv::new(Vec::new());
    let mut agent = Agent::new(model, env, agent_config(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("fatal model error still returns an outcome");
    assert_eq!(outcome.exit_status, "ModelError");
    assert_eq!(outcome.submission, "");
    assert_eq!(server.requests().len(), 1, "401 is not retried");
    let last = agent.messages().last().expect("exit message");
    let content = last.content.clone().expect("exit content");
    assert_eq!(last.exit_status(), Some("ModelError"));
    assert!(content.contains("401"), "error names the status: {content}");
    assert!(content.contains("invalid key"), "error names the provider message: {content}");
    assert!(content.contains("<redacted>"), "error redacts the key: {content}");
    assert!(!content.contains(secret), "error never echoes the key: {content}");
    let trajectory_text = std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory");
    assert!(!trajectory_text.contains(secret));
    assert!(trajectory_text.contains("<redacted>"));
    let trajectory: serde_json::Value = serde_json::from_str(&trajectory_text).expect("json");
    let last_json = trajectory["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(last_json["extra"]["exit_status"], "ModelError");
    let last_content = last_json["content"].as_str().unwrap_or("");
    assert!(last_content.contains("401"), "trajectory exit content: {last_content}");
    assert!(last_content.contains("<redacted>"), "trajectory exit content: {last_content}");
}

#[test]
fn server_error_is_retried_then_succeeds() {
    let dir = temp_dir("retry");
    let server = FakeServer::start(vec![
        Reply::status(500, json!({"error": {"message": "boom"}}).to_string()),
        Reply::status(503, json!({"error": {"message": "busy"}}).to_string()),
        Reply::ok(chat_tool_call_body("echo hi", "call-1")),
        Reply::ok(chat_tool_call_body("echo submit", "call-2")),
    ]);
    let limits = Limits { retries: 3, retry_base_ms: 1, ..Limits::default() };
    let model = model_for(&server, limits.clone(), "sk-secret");
    let env = RecordingEnv::new(vec![
        completed("hi\n"),
        ExecOutcome::Submitted {
            submission: "ok".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nok"),
        },
    ]);
    let started = Instant::now();
    let mut agent = Agent::new(model, env, agent_config(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(server.requests().len(), 4);
    assert!(started.elapsed() < Duration::from_secs(3), "retry backoff stays bounded");
}

#[test]
fn retry_exhaustion_is_a_model_error() {
    let dir = temp_dir("exhaust");
    let secret = "sk-secret-exhaust";
    let body = json!({"error": {"message": format!("upstream error {secret}")}}).to_string();
    let server = FakeServer::start(vec![
        Reply::status(500, body.clone()),
        Reply::status(500, body.clone()),
        Reply::status(500, body),
    ]);
    let limits = Limits { retries: 2, retry_base_ms: 1, ..Limits::default() };
    let model = model_for(&server, limits.clone(), secret);
    let env = RecordingEnv::new(Vec::new());
    let mut agent = Agent::new(model, env, agent_config(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "ModelError");
    assert_eq!(server.requests().len(), 3, "one attempt plus two retries");
    let last = agent.messages().last().expect("exit message");
    let content = last.content.as_deref().unwrap_or("");
    assert_eq!(last.exit_status(), Some("ModelError"));
    assert!(content.contains("HTTP 500"), "content: {content}");
    assert!(content.contains("<redacted>"), "content: {content}");
    assert!(!content.contains(secret), "content: {content}");
    let trajectory_text = std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory");
    assert!(!trajectory_text.contains(secret));
    let trajectory: serde_json::Value = serde_json::from_str(&trajectory_text).expect("json");
    assert_eq!(
        trajectory["messages"].as_array().unwrap().last().unwrap()["extra"]["exit_status"],
        "ModelError"
    );
}

#[test]
fn oversized_response_body_fails_without_retry() {
    let dir = temp_dir("oversize");
    let padding = "x".repeat(4096);
    let body = chat_text_body(&padding);
    let server = FakeServer::start(vec![Reply::ok(body)]);
    let limits = Limits { max_response_bytes: 64, ..Limits::default() };
    let model = model_for(&server, limits.clone(), "sk-secret");
    let env = RecordingEnv::new(Vec::new());
    let mut agent = Agent::new(model, env, agent_config(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "ModelError");
    assert_eq!(server.requests().len(), 1, "oversized response is not retried");
    let trajectory: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory")).expect("json");
    assert_eq!(trajectory["messages"].as_array().unwrap().last().unwrap()["extra"]["exit_status"], "ModelError");
}

#[test]
fn parse_actions_rejects_bad_tool_calls_and_accepts_valid_ones() {
    let call = |name: &str, arguments: &str| ToolCall {
        id: "id-1".to_string(),
        kind: "function".to_string(),
        function: ToolFunction { name: name.to_string(), arguments: arguments.to_string() },
    };
    let allowed = ToolSet::bash_only();
    let unknown = vec![call("shell", r#"{"command":"echo hi"}"#)];
    assert!(parse_actions(&unknown, Some("tool_calls"), &allowed).is_err());
    let bad_json = vec![call("bash", "{not json")];
    assert!(parse_actions(&bad_json, Some("tool_calls"), &allowed).is_err());
    let missing = vec![call("bash", r#"{"cmd":"echo hi"}"#)];
    assert!(parse_actions(&missing, Some("tool_calls"), &allowed).is_err());
    let empty = Vec::new();
    assert!(parse_actions(&empty, Some("stop"), &allowed).is_err());
    let valid = vec![call("bash", r#"{"command":"echo hi"}"#)];
    let actions: Vec<Action> = parse_actions(&valid, Some("tool_calls"), &allowed).expect("valid tool call");
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].kind, ActionKind::Bash { command: "echo hi".to_string() });
}

#[test]
fn observation_formatting_redacts_secret_and_offloads_long_output() {
    let _dir = temp_dir("obs");
    let secret = "sk-secret-obs";
    let actions = vec![Action {
        tool_call_id: Some("t1".to_string()),
        kind: ActionKind::Bash { command: "echo big".to_string() },
    }];
    let long = format!("{} {secret}", "é".repeat(6000));
    let output = bash_output(&long);
    let messages = rig::model::format_observation_messages(&actions, std::slice::from_ref(&output), Some(secret));
    assert_eq!(messages.len(), 1);
    let content = messages[0].content.clone().expect("content");
    assert!(!content.contains(secret));
    assert!(!content.contains(&"é".repeat(6000)));
    assert!(content.contains("elided"));
}


#[test]
fn malformed_response_json_is_a_format_error() {
    let dir = temp_dir("malformed");
    let server = FakeServer::start(vec![Reply::ok("{not json")]);
    let model = model_for(&server, Limits::default(), "sk-secret");
    let env = RecordingEnv::new(Vec::new());
    let mut agent = Agent::new(model, env, agent_config(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "RepeatedFormatError");
    assert_eq!(server.requests().len(), 3);
    assert!(
        agent.messages().iter().all(|m| m.role != "tool"),
        "malformed model output never executes an action"
    );
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory"),
    )
    .expect("json");
    assert_eq!(
        trajectory["messages"].as_array().unwrap().last().unwrap()["extra"]["exit_status"],
        "RepeatedFormatError"
    );
}


#[test]
fn retry_after_header_is_honored_for_503() {
    let dir = temp_dir("retry-after");
    let server = FakeServer::start(vec![
        Reply {
            status: 503,
            body: json!({"error": {"message": "busy"}}).to_string(),
            headers: vec![("Retry-After".to_string(), "1".to_string())],
        },
        Reply::ok(chat_tool_call_body("echo hi", "call-1")),
        Reply::ok(chat_tool_call_body("echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT", "call-2")),
    ]);
    let limits = Limits { retries: 3, retry_base_ms: 50, ..Limits::default() };
    let model = model_for(&server, limits.clone(), "sk-secret");
    let env = RecordingEnv::new(vec![
        completed("hi\n"),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone"),
        },
    ]);
    let started = Instant::now();
    let mut agent = Agent::new(model, env, agent_config(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    let elapsed = started.elapsed();
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(server.requests().len(), 3);
    assert!(elapsed >= Duration::from_millis(900), "Retry-After delayed the retry: {elapsed:?}");
    assert!(elapsed < Duration::from_secs(3), "Retry-After delay stays bounded: {elapsed:?}");
}

#[test]
fn retry_after_http_date_is_honored_for_503() {
    let dir = temp_dir("retry-after-date");
    let date = (OffsetDateTime::now_utc() + time::Duration::seconds(2))
        .format(&Rfc2822)
        .expect("format HTTP date");
    let server = FakeServer::start(vec![
        Reply {
            status: 503,
            body: json!({"error": {"message": "busy"}}).to_string(),
            headers: vec![("Retry-After".to_string(), date)],
        },
        Reply::ok(chat_tool_call_body("echo hi", "call-1")),
        Reply::ok(chat_tool_call_body("echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT", "call-2")),
    ]);
    let limits = Limits { retries: 3, retry_base_ms: 50, ..Limits::default() };
    let model = model_for(&server, limits.clone(), "sk-secret");
    let env = RecordingEnv::new(vec![
        completed("hi\n"),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone"),
        },
    ]);
    let started = Instant::now();
    let mut agent = Agent::new(model, env, agent_config(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    let elapsed = started.elapsed();
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(server.requests().len(), 3);
    assert!(elapsed >= Duration::from_millis(900), "HTTP-date Retry-After delayed the retry: {elapsed:?}");
    assert!(elapsed < Duration::from_secs(4), "HTTP-date Retry-After delay stays bounded: {elapsed:?}");
}

#[test]
fn usage_tokens_are_costed_with_configured_prices() {
    let dir = temp_dir("usage-cost");
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body_usage("echo 1", "c1", 10, 5))]);
    let limits = Limits {
        max_steps: 1,
        input_cost_per_mtok: Some(2.0),
        output_cost_per_mtok: Some(8.0),
        ..Limits::default()
    };
    let model = model_for(&server, limits.clone(), "sk-secret");
    let env = RecordingEnv::new(vec![completed("1\n")]);
    let mut agent = Agent::new(model, env, agent_config(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.cost_usd, 0.00006);
    assert_eq!(outcome.prompt_tokens, 10);
    assert_eq!(outcome.cached_tokens, 0, "missing prompt_tokens_details means zero cached tokens");
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory"),
    )
    .expect("json");
    assert_eq!(trajectory["info"]["stats"]["cost_usd"].as_f64(), Some(0.00006));
}

#[test]
fn cost_limit_trips_from_usage_after_first_response() {
    let dir = temp_dir("usage-limit");
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body_usage("echo 1", "c1", 10, 5)),
        Reply::ok(chat_tool_call_body_usage("echo 2", "c2", 10, 5)),
    ]);
    let limits = Limits {
        cost_limit_usd: Some(0.00005),
        input_cost_per_mtok: Some(2.0),
        output_cost_per_mtok: Some(8.0),
        ..Limits::default()
    };
    let model = model_for(&server, limits.clone(), "sk-secret");
    let env = RecordingEnv::new(vec![completed("1\n"), completed("2\n")]);
    let mut agent = Agent::new(model, env, agent_config(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "LimitsExceeded");
    assert_eq!(outcome.steps, 1);
    assert_eq!(server.requests().len(), 1, "cost limit stops before the second query");
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory"),
    )
    .expect("json");
    assert_eq!(trajectory["info"]["exit_status"], "LimitsExceeded");
    assert_eq!(trajectory["info"]["stats"]["cost_usd"].as_f64(), Some(0.00006));
    let last = trajectory["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(last["role"], "exit");
    assert_eq!(last["extra"]["exit_status"], "LimitsExceeded");
}

#[test]
fn production_model_redacts_observation_offload_and_trajectory() {
    let dir = temp_dir("prod-redact");
    let secret = "sk-prod-redact-secret";
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body("echo big", "call-1")),
        Reply::ok(chat_tool_call_body("echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT", "call-2")),
    ]);
    let model = model_for(&server, Limits::default(), secret);
    let big_output = format!("{secret} {}", "x".repeat(12_000));
    let env = RecordingEnv::new(vec![
        completed(&big_output),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone"),
        },
    ]);
    let mut agent = Agent::new(model, env, agent_config(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");

    let tool_message = agent.messages().iter().find(|m| m.role == "tool").expect("tool observation");
    let content = tool_message.content.as_deref().expect("content");
    assert!(content.contains("<redacted>"), "observation content redacts the key: {content}");
    assert!(!content.contains(secret), "observation content omits the key");
    assert!(content.contains("outputs/"), "observation content names the offloaded path");

    let outputs_dir = dir.join("run").join("outputs");
    let entries: Vec<_> = std::fs::read_dir(&outputs_dir).expect("outputs dir").collect();
    assert_eq!(entries.len(), 1, "one offloaded file for the large output");
    let offloaded = std::fs::read_to_string(entries[0].as_ref().unwrap().path()).expect("offload file");
    assert!(offloaded.contains("<redacted>"), "offload file redacts the key");
    assert!(!offloaded.contains(secret), "offload file omits the key");

    let trajectory_text = std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory");
    assert!(trajectory_text.contains("<redacted>"), "trajectory names the redaction");
    assert!(!trajectory_text.contains(secret), "trajectory omits the key");
}

#[test]
fn unknown_tool_call_is_a_format_error_and_ends_repeated_format_error() {
    let dir = temp_dir("unknown-tool");
    let server = FakeServer::start(vec![
        Reply::ok(unknown_tool_body("shell", "echo nope", "call-1")),
        Reply::ok(unknown_tool_body("shell", "echo nope", "call-2")),
        Reply::ok(unknown_tool_body("shell", "echo nope", "call-3")),
    ]);
    let model = model_for(&server, Limits::default(), "sk-secret");
    let env = RecordingEnv::new(Vec::new());
    let mut agent = Agent::new(model, env, agent_config(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "RepeatedFormatError");
    assert_eq!(server.requests().len(), 3);
    assert_eq!(outcome.prompt_tokens, 30);
    assert_eq!(outcome.completion_tokens, 15);
    assert_eq!(outcome.cached_tokens, 12);
    assert!(
        agent.messages().iter().all(|m| m.role != "tool"),
        "an unknown tool never executes"
    );
    let format_errors: Vec<String> = agent
        .messages()
        .iter()
        .filter(|m| m.role == "user")
        .skip(1)
        .filter_map(|m| m.content.clone())
        .collect();
    assert_eq!(format_errors.len(), 3);
    for content in &format_errors {
        assert!(content.contains("Tool call error"), "content: {content}");
        assert!(content.contains("Unknown tool 'shell'"), "content: {content}");
    }
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory"),
    )
    .expect("json");
    assert_eq!(
        trajectory["messages"].as_array().unwrap().last().unwrap()["extra"]["exit_status"],
        "RepeatedFormatError"
    );
}

#[test]
fn requests_send_session_header_and_reasoning_effort() {
    let dir = temp_dir("request-settings");
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body("echo 1", "c1")),
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\ndone\\n'",
            "c2",
        )),
    ]);
    let limits = Limits {
        reasoning_effort: Some("max".to_string()),
        ..Limits::default()
    };
    let model = model_for(&server, limits.clone(), "sk-secret");
    let env = RecordingEnv::new(vec![
        completed("1\n"),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone"),
        },
    ]);
    let mut agent = Agent::new(model, env, agent_config(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory"),
    )
    .expect("json");
    assert_eq!(trajectory["info"]["model"]["session_id"], "test-session-id");
    assert_eq!(trajectory["info"]["agent"]["config"]["limits"]["reasoning_effort"], "max");
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(request.header("CommandCode-Session-Id"), Some("test-session-id"));
        assert_eq!(request.body["reasoning_effort"], "max");
    }
}

#[test]
fn session_id_rotates_and_unset_effort_is_omitted() {
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body("echo 1", "c1")),
        Reply::ok(chat_tool_call_body("echo 2", "c2")),
    ]);
    let model = model_for(&server, Limits::default(), "sk-secret");
    model
        .query(&[Message::user("one")], None)
        .expect("first query");
    model.rotate_session_id();
    let rotated = model.serialize_info()["session_id"]
        .as_str()
        .expect("serialized session id")
        .to_string();
    assert_ne!(rotated, "test-session-id");
    model
        .query(&[Message::user("two")], None)
        .expect("second query");
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    let first = requests[0].header("CommandCode-Session-Id").expect("first header");
    let second = requests[1].header("CommandCode-Session-Id").expect("second header");
    assert_eq!(first, "test-session-id");
    assert_ne!(second, first);
    assert_eq!(second, rotated);
    assert!(!second.is_empty());
    for request in &requests {
        assert!(request.body.get("reasoning_effort").is_none(), "unset effort is absent");
    }
    let generated = new_session_id();
    assert_ne!(generated, new_session_id());
    assert!(generated.len() <= 256);
    assert!(generated.bytes().all(|byte| (0x20..=0x7e).contains(&byte)));
}

#[test]
fn cached_tokens_are_costed_and_recorded() {
    let dir = temp_dir("cached-cost");
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body_cached(
        "submit",
        "c1",
        100,
        10,
        80,
    ))]);
    let limits = Limits {
        input_cost_per_mtok: Some(1.0),
        output_cost_per_mtok: Some(2.0),
        cache_read_cost_per_mtok: Some(0.25),
        ..Limits::default()
    };
    let model = model_for(&server, limits.clone(), "sk-secret");
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone"),
    }]);
    let mut agent = Agent::new(model, env, agent_config(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.prompt_tokens, 100);
    assert_eq!(outcome.completion_tokens, 10);
    assert_eq!(outcome.cached_tokens, 80);
    assert!((outcome.cost_usd - 0.00006).abs() < 1e-9, "cost {}", outcome.cost_usd);
    let usage = rig::message::Usage {
        prompt_tokens: 100,
        completion_tokens: 10,
        cached_tokens: 80,
    };
    assert!((usage.cost_usd(Some(1.0), Some(2.0), None) - 0.00012).abs() < 1e-9);
    assert!((usage.cost_usd(Some(1.0), Some(2.0), Some(0.0)) - 0.00004).abs() < 1e-9);
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory"),
    )
    .expect("json");
    assert_eq!(trajectory["info"]["stats"]["prompt_tokens"], 100);
    assert_eq!(trajectory["info"]["stats"]["completion_tokens"], 10);
    assert_eq!(trajectory["info"]["stats"]["cached_tokens"], 80);
    assert_eq!(trajectory["info"]["stats"]["cost_usd"].as_f64(), Some(0.00006));
    assert_eq!(
        trajectory["info"]["agent"]["config"]["limits"]["cache_read_cost_per_mtok"].as_f64(),
        Some(0.25)
    );
    let assistant = trajectory["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["role"] == "assistant")
        .expect("assistant message");
    assert_eq!(assistant["extra"]["usage"]["cached_tokens"], 80);
}

#[test]
fn cached_token_usage_validation_is_a_format_error() {
    let cases = [
        (
            json!({"prompt_tokens": 10, "completion_tokens": 5, "prompt_tokens_details": {"cached_tokens": "bad"}}),
            "usage.prompt_tokens_details.cached_tokens must be a non-negative integer",
        ),
        (
            json!({"prompt_tokens": 10, "completion_tokens": 5, "prompt_tokens_details": {"cached_tokens": 20}}),
            "usage.prompt_tokens_details.cached_tokens must not exceed prompt_tokens",
        ),
        (
            json!({"prompt_tokens": 10, "completion_tokens": 5, "prompt_tokens_details": "bad"}),
            "usage.prompt_tokens_details must be an object",
        ),
        (
            json!({"prompt_tokens": 10, "completion_tokens": 5, "prompt_tokens_details": {"cached_tokens": -1}}),
            "usage.prompt_tokens_details.cached_tokens must be a non-negative integer",
        ),
        (
            json!({"prompt_tokens": 10, "completion_tokens": 5, "prompt_tokens_details": {"cached_tokens": 1.5}}),
            "usage.prompt_tokens_details.cached_tokens must be a non-negative integer",
        ),
    ];
    for (index, (usage, expected)) in cases.into_iter().enumerate() {
        let dir = temp_dir(&format!("cached-invalid-{index}"));
        let server = FakeServer::start(vec![Reply::ok(json!({"usage": usage}).to_string())]);
        let limits = Limits::default();
        let model = model_for(&server, limits.clone(), "sk-secret");
        let env = RecordingEnv::new(Vec::new());
        let mut config = agent_config(&dir, limits);
        config.max_consecutive_format_errors = 1;
        let mut agent = Agent::new(model, env, config);
        let outcome = agent.run("demo", &base_vars("demo")).expect("run");
        assert_eq!(outcome.exit_status, "RepeatedFormatError", "case {index}");
        let content = agent
            .messages()
            .iter()
            .filter_map(|message| message.content.as_deref())
            .find(|content| content.contains(expected))
            .unwrap_or("")
            .to_string();
        assert!(content.contains(expected), "case {index}: {content}");
    }
}

#[test]
fn null_cached_token_fields_count_as_zero() {
    let usages = [
        json!({"prompt_tokens": 10, "completion_tokens": 5, "prompt_tokens_details": {"cached_tokens": null}}),
        json!({"prompt_tokens": 10, "completion_tokens": 5, "prompt_tokens_details": null}),
        json!({"prompt_tokens": 10, "completion_tokens": 5}),
    ];
    for (index, usage) in usages.into_iter().enumerate() {
        let dir = temp_dir(&format!("cached-null-{index}"));
        let body = json!({
            "id": "chatcmpl-test",
            "object": "chat.completion",
            "model": "test-model",
            "choices": [{
                "index": 0,
                "finish_reason": "tool_calls",
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "c1",
                        "type": "function",
                        "function": {"name": "bash", "arguments": json!({"command": "submit"}).to_string()}
                    }]
                }
            }],
            "usage": usage
        })
        .to_string();
        let server = FakeServer::start(vec![Reply::ok(body)]);
        let limits = Limits::default();
        let model = model_for(&server, limits.clone(), "sk-secret");
        let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone"),
        }]);
        let mut agent = Agent::new(model, env, agent_config(&dir, limits));
        let outcome = agent.run("demo", &base_vars("demo")).expect("run");
        assert_eq!(outcome.exit_status, "Submitted", "case {index}");
        assert_eq!(outcome.prompt_tokens, 10, "case {index}");
        assert_eq!(outcome.completion_tokens, 5, "case {index}");
        assert_eq!(outcome.cached_tokens, 0, "case {index}");
    }
}
