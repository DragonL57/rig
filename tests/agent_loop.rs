#[path = "support/scripted.rs"]
mod scripted;
#[path = "support/recording_env.rs"]
mod recording_env;
#[path = "support/vars.rs"]
mod vars;
#[path = "support/fixture_harness.rs"]
mod fixture_harness;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;

use rig::agent::{Agent, AgentConfig, TrajectoryWriter};
use rig::config::{Config, Limits, Overrides};
use rig::env::ExecOutcome;
use rig::message::{EnvOutput, Message};
use rig::model::{QueryResult, FORMAT_ERROR_TEMPLATE};
use rig::render::render;
use fixture_harness::fixture_harness;
use recording_env::*;
use scripted::*;
use vars::base_vars;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-agent-loop-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn config_for(dir: &Path, limits: Limits) -> AgentConfig {
    AgentConfig {
        system_text: "You are rig.".to_string(),
        instance_template: "Task: {{task}}".to_string(),
        limits,
        max_consecutive_format_errors: 3,
        trajectory: Some(TrajectoryWriter::new(dir.join("run").join("trajectory.json"))),
    }
}

fn completed(output: &str, returncode: i32) -> ExecOutcome {
    ExecOutcome::Completed(EnvOutput {
        output: output.to_string(),
        returncode,
        exception_info: String::new(),
        offload_path: None,
    })
}

fn read_trajectory(dir: &Path) -> serde_json::Value {
    let text = std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory file");
    serde_json::from_str(&text).expect("trajectory json")
}

#[test]
fn run_submits_and_saves_trajectory() {
    let dir = temp_dir("submit");
    let model = ScriptedModel::new(vec![tool_reply("echo hi", "call-1"), tool_reply("submit", "call-2")]);
    let env = RecordingEnv::new(vec![
        completed("hi\n", 0),
        ExecOutcome::Submitted {
            submission: "done!".to_string(),
            output: EnvOutput {
                output: "COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone!\n".to_string(),
                returncode: 0,
                exception_info: String::new(),
                offload_path: None,
            },
        },
    ]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.submission, "done!");
    assert_eq!(outcome.steps, 2);

    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["trajectory_format"], "rig-1.0");
    assert_eq!(trajectory["info"]["exit_status"], "Submitted");
    assert_eq!(trajectory["info"]["model"]["api_key"], "<redacted>");
    let messages = trajectory["messages"].as_array().expect("messages array");
    assert_eq!(messages.first().unwrap()["role"], "system");
    assert_eq!(messages.last().unwrap()["role"], "exit");
    assert_eq!(messages.last().unwrap()["extra"]["exit_status"], "Submitted");
    assert!(messages.iter().any(|m| m["role"] == "tool"));
    assert_eq!(agent.messages().last().unwrap().exit_status(), Some("Submitted"));
}

#[test]
fn step_limit_saves_partial_trajectory() {
    let dir = temp_dir("steps");
    let model = ScriptedModel::new(vec![
        tool_reply("echo 1", "c1"),
        tool_reply("echo 2", "c2"),
        tool_reply("echo 3", "c3"),
    ]);
    let env = RecordingEnv::new(vec![completed("1", 0), completed("2", 0), completed("3", 0)]);
    let limits = Limits { max_steps: 2, ..Limits::default() };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "LimitsExceeded");
    assert_eq!(outcome.steps, 2);
    assert_eq!(outcome.messages, 7, "two exchanges plus exit message");
    assert_eq!(agent.messages().len(), 7);
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["exit_status"], "LimitsExceeded");
    let messages = trajectory["messages"].as_array().expect("messages array");
    assert_eq!(messages.len(), 7, "partial trajectory keeps earlier steps");
    assert_eq!(messages.last().unwrap()["role"], "exit");
    assert_eq!(messages.last().unwrap()["extra"]["exit_status"], "LimitsExceeded");
}

#[test]
fn time_limit_ends_with_time_exceeded() {
    let dir = temp_dir("time");
    let model = ScriptedModel::new(vec![tool_reply("sleep", "c1")]).with_delay(Duration::from_millis(1100));
    let env = RecordingEnv::new(vec![completed("ok", 0)]);
    let limits = Limits { time_limit_secs: 1, ..Limits::default() };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let started = Instant::now();
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "TimeExceeded");
    assert!(started.elapsed() >= Duration::from_millis(900));
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["exit_status"], "TimeExceeded");
    assert_eq!(trajectory["messages"].as_array().unwrap().last().unwrap()["extra"]["exit_status"], "TimeExceeded");
}

#[test]
fn cost_limit_ends_with_limits_exceeded_before_next_query() {
    let dir = temp_dir("cost");
    let model = ScriptedModel::new(vec![
        tool_reply_cost("echo 1", "c1", 0.6),
        tool_reply_cost("echo 2", "c2", 0.6),
    ]);
    let env = RecordingEnv::new(vec![completed("1", 0), completed("2", 0)]);
    let limits = Limits {
        cost_limit_usd: Some(0.5),
        input_cost_per_mtok: Some(1000.0),
        output_cost_per_mtok: Some(1000.0),
        ..Limits::default()
    };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "LimitsExceeded");
    assert_eq!(agent.messages().iter().filter(|m| m.role == "assistant").count(), 1);
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["exit_status"], "LimitsExceeded");
    let last = trajectory["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(last["role"], "exit");
    assert_eq!(last["extra"]["exit_status"], "LimitsExceeded");
}

#[test]
fn cost_limit_without_prices_fails_at_config_load() {
    let cwd = temp_dir("config");
    let mut env = BTreeMap::new();
    env.insert("RIG_MODEL".to_string(), "m".to_string());
    env.insert("RIG_API_BASE".to_string(), "http://127.0.0.1:9/v1".to_string());
    env.insert("RIG_API_KEY".to_string(), "k".to_string());
    env.insert("RIG_HOME".to_string(), fixture_harness(&cwd).display().to_string());
    env.insert("RIG_COST_LIMIT".to_string(), "1".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("RIG_INPUT_COST_PER_MTOK"), "names the missing input price: {text}");
    env.insert("RIG_INPUT_COST_PER_MTOK".to_string(), "1".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(err.to_string().contains("RIG_OUTPUT_COST_PER_MTOK"), "names the missing output price");

    env.insert("RIG_OUTPUT_COST_PER_MTOK".to_string(), "2".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("config loads with both prices");
    assert_eq!(config.limits.cost_limit_usd, Some(1.0));
    assert_eq!(config.limits.input_cost_per_mtok, Some(1.0));
    assert_eq!(config.limits.output_cost_per_mtok, Some(2.0));
    assert!(!format!("{config:?}").contains("\"k\""), "Debug redacts the key");
}

#[test]
fn three_consecutive_format_errors_end_run() {
    let dir = temp_dir("format");
    let model = ScriptedModel::new(vec![
        format_error_reply("bad 1"),
        format_error_reply("bad 2"),
        format_error_reply("bad 3"),
        tool_reply("echo never", "c4"),
    ]);
    let env = RecordingEnv::new(Vec::new());
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "RepeatedFormatError");
    assert_eq!(agent.messages().iter().filter(|m| m.role == "assistant").count(), 0);
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["exit_status"], "RepeatedFormatError");
    assert_eq!(trajectory["messages"].as_array().unwrap().last().unwrap()["extra"]["exit_status"], "RepeatedFormatError");
}

#[test]
fn long_output_is_truncated_on_utf8_boundary_offloaded_and_redacted() {
    let dir = temp_dir("offload");
    let secret = "sk-test-secret-xyz";
    let big_output = format!("start {secret} {}", "é".repeat(6000));
    assert!(big_output.len() > 10_000);
    let model = ScriptedModel::new(vec![tool_reply("echo big", "c1")]).with_secret(secret);
    let env = RecordingEnv::new(vec![completed(&big_output, 0)]);
    let limits = Limits { max_steps: 1, ..Limits::default() };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "LimitsExceeded");

    let messages = agent.messages();
    let tool_message = messages.iter().find(|m| m.role == "tool").expect("tool observation message");
    let content = tool_message.content.as_deref().expect("content");
    assert!(!content.contains(secret), "observation content redacts the secret");
    assert!(!content.contains(&"é".repeat(6000)), "observation keeps a bounded excerpt");
    assert!(content.contains("elided"), "truncation marker names the elided bytes or chars");
    assert!(content.contains("outputs/"), "offloaded path is included");

    let outputs_dir = dir.join("run").join("outputs");
    let entries: Vec<_> = std::fs::read_dir(&outputs_dir).expect("outputs dir").collect();
    assert_eq!(entries.len(), 1, "one offloaded file per large output");
    let offloaded = std::fs::read_to_string(entries[0].as_ref().unwrap().path()).expect("offload file");
    assert!(!offloaded.contains(secret), "offload file redacts the secret");
    assert!(offloaded.len() <= 1_048_576);

    let trajectory_text = std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory");
    assert!(!trajectory_text.contains(secret), "trajectory never contains the secret");
}

#[test]
fn prune_runs_keeps_newest_and_missing_dir_is_ok() {
    let cwd = temp_dir("prune");
    TrajectoryWriter::prune_runs(&cwd, 2).expect("missing runs dir is ok");
    let runs = cwd.join(".rig").join("runs");
    for name in ["2026-01-01-a", "2026-01-02-b", "2026-01-03-c"] {
        std::fs::create_dir_all(runs.join(name)).expect("run dir");
    }
    TrajectoryWriter::prune_runs(&cwd, 2).expect("prune");
    let mut names: Vec<String> = std::fs::read_dir(&runs)
        .expect("runs dir")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["2026-01-02-b".to_string(), "2026-01-03-c".to_string()]);
}


#[test]
fn oversized_tool_output_offload_is_capped_and_notes_truncation() {
    let dir = temp_dir("offload-cap");
    let big_output = "a".repeat(1_572_864);
    let model = ScriptedModel::new(vec![tool_reply("echo huge", "c1")]);
    let env = RecordingEnv::new(vec![completed(&big_output, 0)]);
    let limits = Limits { max_steps: 1, ..Limits::default() };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "LimitsExceeded");

    let tool_message = agent.messages().iter().find(|m| m.role == "tool").expect("tool observation message");
    let content = tool_message.content.as_deref().expect("content");
    assert!(content.contains("outputs/"), "observation names the offloaded path: {content}");
    assert!(content.contains("elided"), "observation notes truncation: {content}");

    let outputs_dir = dir.join("run").join("outputs");
    let entries: Vec<_> = std::fs::read_dir(&outputs_dir).expect("outputs dir").collect();
    assert_eq!(entries.len(), 1, "one offloaded file per large output");
    let bytes = std::fs::read(entries[0].as_ref().unwrap().path()).expect("offloaded file");
    assert!(bytes.len() <= 1_048_576, "offloaded file stays within the cap: {}", bytes.len());
    let offloaded = String::from_utf8(bytes).expect("offloaded file is utf8");
    assert!(offloaded.contains("output truncated"), "offloaded file notes truncation");
}

#[test]
fn trajectory_redacts_key_in_assistant_tool_and_submission() {
    let dir = temp_dir("redact-trajectory");
    let secret = "sk-trajectory-secret";
    let first = Message::assistant(
        Some(format!("thinking about {secret}")),
        Vec::new(),
        json!({
            "actions": [{"command": format!("echo {secret}"), "tool_call_id": "c1"}],
            "cost": 0.0,
            "usage": {"prompt_tokens": 0, "completion_tokens": 0},
            "response": {"body": format!("reply {secret}")}
        }),
    );
    let model = ScriptedModel::new(vec![
        QueryResult::Message(first),
        tool_reply("submit", "c2"),
    ])
    .with_secret(secret);
    let env = RecordingEnv::new(vec![
        completed(&format!("tool output {secret}"), 0),
        ExecOutcome::Submitted {
            submission: format!("done {secret}"),
            output: EnvOutput {
                output: format!("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone {secret}\n"),
                returncode: 0,
                exception_info: String::new(),
                offload_path: None,
            },
        },
    ]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.submission, "done <redacted>");

    let trajectory_text = std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory");
    assert!(!trajectory_text.contains(secret), "trajectory never contains the key: {trajectory_text}");
    assert!(trajectory_text.contains("<redacted>"));
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["submission"], "done <redacted>");
    let messages = trajectory["messages"].as_array().expect("messages array");
    assert_eq!(messages[2]["role"], "assistant");
    assert_eq!(messages[2]["content"], "thinking about <redacted>");
    assert_eq!(messages[2]["extra"]["response"]["body"], "reply <redacted>");
    assert!(
        messages[2]["extra"]["actions"][0]["command"]
            .as_str()
            .unwrap_or("")
            .contains("<redacted>"),
        "tool-call arguments are redacted: {}",
        messages[2]
    );
    let tool = &messages[3];
    assert_eq!(tool["role"], "tool");
    assert!(!tool.to_string().contains(secret));
    assert!(tool["extra"]["raw_output"].as_str().unwrap_or("").contains("<redacted>"));
    let last = messages.last().unwrap();
    assert_eq!(last["role"], "exit");
    assert_eq!(last["extra"]["exit_status"], "Submitted");
    assert_eq!(last["extra"]["submission"], "done <redacted>");
    assert_eq!(last["content"], "done <redacted>");
}

#[test]
fn malformed_stored_actions_fail_with_model_error() {
    let secret = "sk-malformed-actions-secret";
    let malformed: Message = serde_json::from_value(json!({
        "role": "assistant",
        "content": "running",
        "extra": {"actions": secret}
    }))
    .expect("message built from json");
    let error = malformed.try_actions().expect_err("malformed actions are rejected");
    assert!(error.contains("actions"), "error names actions: {error}");

    let dir = temp_dir("malformed-actions");
    let model = ScriptedModel::new(vec![QueryResult::Message(malformed)]).with_secret(secret);
    let env = RecordingEnv::new(Vec::new());
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "ModelError");
    let last = agent.messages().last().expect("exit message");
    assert_eq!(last.exit_status(), Some("ModelError"));
    let content = last.content.as_deref().unwrap_or("");
    assert!(content.contains("actions"), "exit content names the malformed actions: {content}");
    assert!(content.contains("<redacted>"), "exit content redacts the key: {content}");
    assert!(!content.contains(secret), "exit content omits the key: {content}");

    let trajectory_text = std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory");
    assert!(!trajectory_text.contains(secret), "trajectory omits the key");
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["exit_status"], "ModelError");
    assert_eq!(
        trajectory["messages"].as_array().unwrap().last().unwrap()["extra"]["exit_status"],
        "ModelError"
    );
}


#[test]
fn format_error_messages_keep_template_and_reason() {
    let dir = temp_dir("format-template");
    let reason = "Unknown tool 'shell'";
    let mut vars = BTreeMap::new();
    vars.insert("error".to_string(), reason.to_string());
    let content = render(FORMAT_ERROR_TEMPLATE, &vars).expect("render format error template");
    let model = ScriptedModel::new(vec![
        QueryResult::FormatError(Message::user(content.clone())),
        QueryResult::FormatError(Message::user(content.clone())),
        QueryResult::FormatError(Message::user(content.clone())),
    ]);
    let env = RecordingEnv::new(Vec::new());
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "RepeatedFormatError");
    let format_errors: Vec<String> = agent
        .messages()
        .iter()
        .filter(|m| m.role == "user")
        .skip(1)
        .filter_map(|m| m.content.clone())
        .collect();
    assert_eq!(format_errors.len(), 3);
    for error in &format_errors {
        assert!(error.contains("Tool call error"), "content: {error}");
        assert!(error.contains(reason), "content: {error}");
    }
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["exit_status"], "RepeatedFormatError");
    let last_error = trajectory["messages"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|m| m["role"] == "user")
        .expect("format-error user message");
    let last_content = last_error["content"].as_str().unwrap_or("");
    assert!(last_content.contains("Tool call error"), "content: {last_content}");
    assert!(last_content.contains(reason), "content: {last_content}");
}
