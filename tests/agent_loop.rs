#[path = "support/scripted.rs"]
mod scripted;
#[path = "support/recording_env.rs"]
mod recording_env;
#[path = "support/vars.rs"]
mod vars;
#[path = "support/fixture_harness.rs"]
mod fixture_harness;
#[path = "support/fake_launcher.rs"]
mod fake_launcher;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;

use std::sync::Arc;

use rig::agent::{Agent, AgentConfig, RunMetadata, TrajectoryWriter};
use rig::config::{Config, Limits, Overrides};
use rig::env::ExecOutcome;
use rig::harness::AllowedSubagents;
use rig::message::{
    ActionKind, AgentRequest, EnvOutput, Message, ObservationDetail, ToolCall, ToolFunction, Usage,
};
use rig::model::{QueryResult, SummaryCompletion};
use rig::render::render;
use rig::subagent::SubagentManager;
use fake_launcher::FakeLauncher;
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

fn bash_output(output: &str, returncode: i32) -> EnvOutput {
    EnvOutput {
        output: output.to_string(),
        offload_path: None,
        detail: ObservationDetail::Bash { returncode, exception_info: String::new() },
    }
}

fn cached_reply(command: &str, id: &str, prompt: u64, completion: u64, cached: u64) -> QueryResult {
    let call = ToolCall {
        id: id.to_string(),
        kind: "function".to_string(),
        function: ToolFunction {
            name: "bash".to_string(),
            arguments: json!({"command": command}).to_string(),
        },
    };
    let extra = json!({
        "actions": [{"tool_call_id": id, "kind": {"tool": "bash", "command": command}}],
        "cost": 0.0,
        "usage": {"prompt_tokens": prompt, "completion_tokens": completion, "cached_tokens": cached}
    });
    QueryResult::Message(Message::assistant(Some("running".to_string()), vec![call], extra))
}

fn completed(output: &str, returncode: i32) -> ExecOutcome {
    ExecOutcome::Completed(bash_output(output, returncode))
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
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone!\n", 0),
        },
    ]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.submission, "done!");
    assert_eq!(outcome.steps, 2);

    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["trajectory_format"], "rig-1.2");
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
            "actions": [{"tool_call_id": "c1", "kind": {"tool": "bash", "command": format!("echo {secret}")}}],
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
            output: bash_output(&format!("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone {secret}\n"), 0),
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
        messages[2]["extra"]["actions"][0]["kind"]["command"]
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
fn trajectory_redacts_reasoning_content() {
    let dir = temp_dir("redact-reasoning");
    let secret = "sk-reasoning-secret";
    let first: Message = serde_json::from_value(json!({
        "role": "assistant",
        "content": null,
        "reasoning_content": format!("reason {secret}"),
        "extra": {
            "actions": [{"tool_call_id": "c1", "kind": {"tool": "bash", "command": "echo hi"}}],
            "cost": 0.0,
            "usage": {"prompt_tokens": 0, "completion_tokens": 0}
        }
    }))
    .expect("assistant message");
    let model = ScriptedModel::new(vec![
        QueryResult::Message(first),
        tool_reply("submit", "c2"),
    ])
    .with_secret(secret);
    let env = RecordingEnv::new(vec![
        completed("hi", 0),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
        },
    ]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");

    let trajectory_text = std::fs::read_to_string(dir.join("run").join("trajectory.json"))
        .expect("trajectory");
    assert!(!trajectory_text.contains(secret));
    let trajectory = read_trajectory(&dir);
    let messages = trajectory["messages"].as_array().expect("messages");
    assert_eq!(messages[2]["reasoning_content"], "reason <redacted>");
}

#[test]
fn stored_message_without_reasoning_content_stays_absent() {
    let old: Message = serde_json::from_value(json!({
        "role": "assistant",
        "content": "ok"
    }))
    .expect("old message");
    let stored = serde_json::to_value(&old).expect("stored old message");
    assert!(stored.get("reasoning_content").is_none());
    assert!(old.api_value().get("reasoning_content").is_none());
    let reparsed: Message = serde_json::from_value(stored).expect("reparsed old message");
    assert_eq!(reparsed, old);

    let with_reasoning: Message = serde_json::from_value(json!({
        "role": "assistant",
        "content": "ok",
        "reasoning_content": "why"
    }))
    .expect("message with reasoning");
    let stored = serde_json::to_value(with_reasoning).expect("stored reasoning");
    assert_eq!(stored["reasoning_content"], "why");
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
    let content = render("Tool call error:\n\n<error>\n{{error}}\n</error>", &vars).expect("render format error template");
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


struct SharedModel {
    inner: ScriptedModel,
    seen: Arc<std::sync::Mutex<Vec<Vec<Message>>>>,
    summaries: Arc<std::sync::Mutex<Vec<(Option<String>, String, String)>>>,
}

impl SharedModel {
    fn new(inner: ScriptedModel) -> (Self, Arc<std::sync::Mutex<Vec<Vec<Message>>>>, Arc<std::sync::Mutex<Vec<(Option<String>, String, String)>>>) {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let summaries = Arc::new(std::sync::Mutex::new(Vec::new()));
        (
            SharedModel { inner, seen: seen.clone(), summaries: summaries.clone() },
            seen,
            summaries,
        )
    }
}

impl rig::model::Model for SharedModel {
    fn query(&self, messages: &[Message], remaining: Option<Duration>) -> rig::error::Result<QueryResult> {
        self.seen.lock().unwrap().push(messages.to_vec());
        self.inner.query(messages, remaining)
    }

    fn summarize(
        &self,
        model_override: Option<&str>,
        system: &str,
        user: &str,
        remaining: Option<Duration>,
    ) -> rig::error::Result<SummaryCompletion> {
        self.summaries
            .lock()
            .unwrap()
            .push((model_override.map(str::to_owned), system.to_string(), user.to_string()));
        self.inner.summarize(model_override, system, user, remaining)
    }

    fn format_observation_messages(&self, actions: &[rig::message::Action], outputs: &[EnvOutput]) -> Vec<Message> {
        self.inner.format_observation_messages(actions, outputs)
    }

    fn redact(&self, text: &str) -> String {
        self.inner.redact(text)
    }

    fn serialize_info(&self) -> serde_json::Value {
        self.inner.serialize_info()
    }
}

struct SteeringModel {
    inner: ScriptedModel,
    control: Arc<rig::subagent::SubagentControl>,
    steered: std::sync::atomic::AtomicBool,
}

impl SteeringModel {
    fn new(inner: ScriptedModel, control: Arc<rig::subagent::SubagentControl>) -> Self {
        SteeringModel { inner, control, steered: std::sync::atomic::AtomicBool::new(false) }
    }
}

impl rig::model::Model for SteeringModel {
    fn query(&self, messages: &[Message], remaining: Option<Duration>) -> rig::error::Result<QueryResult> {
        if !self.steered.swap(true, std::sync::atomic::Ordering::SeqCst) {
            self.control.push_steering("steer after first query sk-steer".to_string());
        }
        self.inner.query(messages, remaining)
    }

    fn summarize(
        &self,
        model_override: Option<&str>,
        system: &str,
        user: &str,
        remaining: Option<Duration>,
    ) -> rig::error::Result<SummaryCompletion> {
        self.inner.summarize(model_override, system, user, remaining)
    }

    fn format_observation_messages(&self, actions: &[rig::message::Action], outputs: &[EnvOutput]) -> Vec<Message> {
        self.inner.format_observation_messages(actions, outputs)
    }

    fn redact(&self, text: &str) -> String {
        self.inner.redact(text)
    }

    fn serialize_info(&self) -> serde_json::Value {
        self.inner.serialize_info()
    }
}

struct WaitForRequestModel {
    inner: ScriptedModel,
    launcher: Arc<FakeLauncher>,
    waited: std::sync::atomic::AtomicBool,
}

impl WaitForRequestModel {
    fn new(inner: ScriptedModel, launcher: Arc<FakeLauncher>) -> Self {
        WaitForRequestModel { inner, launcher, waited: std::sync::atomic::AtomicBool::new(false) }
    }
}

impl rig::model::Model for WaitForRequestModel {
    fn query(&self, messages: &[Message], remaining: Option<Duration>) -> rig::error::Result<QueryResult> {
        if self.waited.swap(true, std::sync::atomic::Ordering::SeqCst) {
            while self.launcher.requests().is_empty() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        self.inner.query(messages, remaining)
    }

    fn summarize(
        &self,
        model_override: Option<&str>,
        system: &str,
        user: &str,
        remaining: Option<Duration>,
    ) -> rig::error::Result<SummaryCompletion> {
        self.inner.summarize(model_override, system, user, remaining)
    }

    fn format_observation_messages(&self, actions: &[rig::message::Action], outputs: &[EnvOutput]) -> Vec<Message> {
        self.inner.format_observation_messages(actions, outputs)
    }

    fn redact(&self, text: &str) -> String {
        self.inner.redact(text)
    }

    fn serialize_info(&self) -> serde_json::Value {
        self.inner.serialize_info()
    }
}

fn summary(text: &str, prompt_tokens: u64, completion_tokens: u64, cost_usd: f64) -> SummaryCompletion {
    SummaryCompletion {
        text: text.to_string(),
        usage: Usage { prompt_tokens, completion_tokens, cached_tokens: 0 },
        cost_usd,
    }
}

fn summary_cached(
    text: &str,
    prompt_tokens: u64,
    completion_tokens: u64,
    cached_tokens: u64,
    cost_usd: f64,
) -> SummaryCompletion {
    SummaryCompletion {
        text: text.to_string(),
        usage: Usage { prompt_tokens, completion_tokens, cached_tokens },
        cost_usd,
    }
}

fn agent_call(name: &str, arguments: serde_json::Value, id: &str) -> ToolCall {
    ToolCall {
        id: id.to_string(),
        kind: "function".to_string(),
        function: ToolFunction { name: name.to_string(), arguments: arguments.to_string() },
    }
}

fn action_reply(calls: Vec<ToolCall>, actions: Vec<rig::message::Action>, cost: f64) -> QueryResult {
    QueryResult::Message(Message::assistant(
        Some("working".to_string()),
        calls,
        json!({"actions": actions, "cost": cost, "usage": {"prompt_tokens": 0, "completion_tokens": 0}}),
    ))
}

fn subagent_manager(dir: &Path, launcher: Arc<FakeLauncher>, max_background: usize, max_depth: u32) -> Arc<SubagentManager> {
    let secret = "sk-subagent-secret";
    SubagentManager::new(
        dir.join("run"),
        launcher,
        max_background,
        max_depth,
        Arc::new(move |text: &str| text.replace(secret, "<redacted>")),
    )
}

fn attach_subagents<M: rig::model::Model>(agent: &mut Agent<M, RecordingEnv>, manager: Arc<SubagentManager>, dir: &Path, allowed: AllowedSubagents) {
    agent.set_subagent_launcher(manager);
    agent.set_subagent_scope(0, allowed);
    agent.set_run_metadata(RunMetadata {
        model: "parent-model".to_string(),
        task_id: "TASK-2".to_string(),
        cwd: dir.to_path_buf(),
        harness_home: fixture_harness(dir),
    });
}

#[test]
fn compaction_projects_summary_and_kept_suffix_into_next_request() {
    let dir = temp_dir("compact-project");
    let inner = ScriptedModel::new(vec![
        tool_reply("echo 1", "c1"),
        tool_reply("echo 2", "c2"),
        tool_reply("submit", "c3"),
    ])
    .with_summaries(vec![Ok(summary("## Goal\nfinish the task", 100, 20, 0.25))]);
    let (model, seen, summaries) = SharedModel::new(inner);
    let env = RecordingEnv::new(vec![
        completed("1", 0),
        completed("2", 0),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
        },
    ]);
    let limits = Limits {
        context_window_tokens: 60,
        compact_reserve_tokens: 10,
        compact_keep_tokens: 5,
        compact_model: Some("compact-model".to_string()),
        ..Limits::default()
    };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.cost_usd, 0.25, "compaction cost is added to the run cost");
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["trajectory_format"], "rig-1.2");
    assert_eq!(trajectory["info"]["stats"]["compactions"], 1);
    assert_eq!(trajectory["info"]["stats"]["compaction_cost_usd"].as_f64(), Some(0.25));
    let compactions = trajectory["compactions"].as_array().expect("compactions array");
    assert_eq!(compactions.len(), 1);
    assert_eq!(compactions[0]["prompt_version"], "compaction-1");
    assert_eq!(compactions[0]["model"], "compact-model");
    assert_eq!(compactions[0]["cost_usd"].as_f64(), Some(0.25));
    assert_eq!(compactions[0]["usage"]["prompt_tokens"], 100);
    assert_eq!(compactions[0]["usage"]["completion_tokens"], 20);
    assert!(compactions[0]["summary"].as_str().unwrap().contains("finish the task"));
    let raw_messages = trajectory["messages"].as_array().expect("raw messages");
    assert!(raw_messages.len() > 3, "raw messages stay complete");

    let summary_requests = summaries.lock().unwrap();
    assert_eq!(summary_requests.len(), 1);
    assert_eq!(summary_requests[0].0.as_deref(), Some("compact-model"), "compact_model override reaches summarize");
    let seen = seen.lock().unwrap();
    let compacted = seen
        .iter()
        .find(|history| {
            history
                .iter()
                .any(|message| message.role == "user" && message.content.as_deref().unwrap_or("").contains("<summary>"))
        })
        .expect("a later request carries the compacted summary");
    let summary_message = compacted
        .iter()
        .find(|message| message.role == "user" && message.content.as_deref().unwrap_or("").contains("<summary>"))
        .unwrap();
    assert!(summary_message.content.as_deref().unwrap().contains("finish the task"));
    assert_eq!(compacted[0].role, "system");
    let first_kept = compactions[0]["first_kept_index"].as_u64().unwrap() as usize;
    let raw = trajectory["messages"].as_array().unwrap();
    let suffix_len = compacted.len() - 2;
    assert!(suffix_len >= 1 && suffix_len < raw.len() - 1 - first_kept, "projection keeps only the suffix that existed at compaction time");
    assert_eq!(
        serde_json::to_value(&compacted[2]).unwrap()["content"],
        raw[first_kept]["content"],
        "kept suffix starts at first_kept_index"
    );
    assert_eq!(
        serde_json::to_value(compacted.last().unwrap()).unwrap()["content"],
        raw[first_kept + suffix_len - 1]["content"],
        "kept suffix ends at the last message present at compaction time"
    );
}

#[test]
fn compaction_request_history_contains_summary_and_kept_suffix() {
    let dir = temp_dir("compact-history");
    let model = ScriptedModel::new(vec![
        tool_reply("echo 1", "c1"),
        tool_reply("echo 2", "c2"),
        tool_reply("submit", "c3"),
    ])
    .with_summaries(vec![Ok(summary("SUMMARY-TEXT", 10, 5, 0.1))]);
    let env = RecordingEnv::new(vec![
        completed("1", 0),
        completed("2", 0),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
        },
    ]);
    let limits = Limits {
        context_window_tokens: 60,
        compact_reserve_tokens: 10,
        compact_keep_tokens: 5,
        ..Limits::default()
    };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let trajectory = read_trajectory(&dir);
    let record = &trajectory["compactions"][0];
    let first_kept = record["first_kept_index"].as_u64().unwrap() as usize;
    assert!(first_kept > 1, "compaction summarized at least the task prompt");
    assert_eq!(record["summarized_end_index"].as_u64().unwrap() as usize, first_kept);
    assert_eq!(record["split_turn"], false);
    assert_eq!(record["prompt_version"], "compaction-1");
}

#[test]
fn compaction_summary_failure_finishes_model_error_without_state_change() {
    let dir = temp_dir("compact-fail");
    let model = ScriptedModel::new(vec![tool_reply("echo 1", "c1"), tool_reply("echo 2", "c2")])
        .with_summaries(vec![Err(rig::error::RigError::Model("summary boom sk-secret".into()))])
        .with_secret("sk-secret");
    let env = RecordingEnv::new(vec![completed("1", 0), completed("2", 0)]);
    let limits = Limits {
        context_window_tokens: 60,
        compact_reserve_tokens: 10,
        compact_keep_tokens: 5,
        ..Limits::default()
    };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "ModelError");
    let last = agent.messages().last().expect("exit");
    let content = last.content.as_deref().unwrap_or("");
    assert!(content.starts_with("compaction failed: "), "content: {content}");
    assert!(content.contains("<redacted>"), "content: {content}");
    assert!(!content.contains("sk-secret"), "content: {content}");
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["compactions"].as_array().unwrap().len(), 0);
    assert_eq!(trajectory["info"]["stats"]["compactions"], 0);
    assert_eq!(trajectory["info"]["exit_status"], "ModelError");
}

#[test]
fn compaction_disabled_or_under_threshold_never_summarizes() {
    let dir = temp_dir("compact-off");
    let model = ScriptedModel::new(vec![tool_reply("submit", "c1")]);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
    }]);
    let limits = Limits { context_window_tokens: 0, ..Limits::default() };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["compactions"].as_array().unwrap().len(), 0);
    assert_eq!(trajectory["info"]["stats"]["compactions"], 0);
}

#[test]
fn compaction_no_plan_fails_with_named_error() {
    let dir = temp_dir("compact-noplan");
    let model = ScriptedModel::new(vec![tool_reply("echo 1", "c1")]);
    let env = RecordingEnv::new(vec![completed("1", 0)]);
    let limits = Limits {
        context_window_tokens: 30,
        compact_reserve_tokens: 10,
        compact_keep_tokens: 100,
        ..Limits::default()
    };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "ModelError");
    let content = agent.messages().last().unwrap().content.clone().unwrap_or_default();
    assert!(content.starts_with("compaction failed: "), "content: {content}");
}

#[test]
fn compaction_redacts_summary_and_keeps_raw_messages() {
    let dir = temp_dir("compact-redact");
    let secret = "sk-compact-secret";
    let model = ScriptedModel::new(vec![
        tool_reply("echo 1", "c1"),
        tool_reply("echo 2", "c2"),
        tool_reply("submit", "c3"),
    ])
    .with_secret(secret)
    .with_summaries(vec![Ok(summary(&format!("summary with {secret}"), 10, 5, 0.1))]);
    let env = RecordingEnv::new(vec![
        completed("1", 0),
        completed("2", 0),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
        },
    ]);
    let limits = Limits {
        context_window_tokens: 60,
        compact_reserve_tokens: 10,
        compact_keep_tokens: 5,
        ..Limits::default()
    };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let trajectory_text = std::fs::read_to_string(dir.join("run").join("trajectory.json")).expect("trajectory");
    assert!(!trajectory_text.contains(secret), "trajectory redacts the secret");
    let trajectory = read_trajectory(&dir);
    assert!(trajectory["compactions"][0]["summary"].as_str().unwrap().contains("<redacted>"));
}

#[test]
fn restore_session_and_snapshot_session_round_trip() {
    let dir = temp_dir("session");
    let model = ScriptedModel::new(vec![tool_reply("submit", "c1")]);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
    }]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let snapshot = agent.snapshot_session();
    assert!(snapshot.messages.iter().all(|m| m.role != "exit"), "snapshot drops the exit message");
    assert_eq!(snapshot.messages[0].role, "system");
    assert!(snapshot.compaction.is_none());

    let model2 = ScriptedModel::new(vec![tool_reply("submit", "c2")]);
    let env2 = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "resumed".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nresumed", 0),
    }]);
    let mut resumed = Agent::new(model2, env2, config_for(&dir, Limits::default()));
    resumed.restore_session(snapshot.clone());
    let outcome = resumed.run("next task", &base_vars("next task")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.submission, "resumed");
    let messages = resumed.messages();
    assert_eq!(messages[0].role, "system");
    assert!(messages.iter().any(|m| m.content.as_deref() == Some("Task: next task")));
    assert!(messages.len() > snapshot.messages.len(), "restored history is kept");
}

#[test]
fn seed_inherited_context_prepends_parent_messages() {
    let dir = temp_dir("seed");
    let model = ScriptedModel::new(vec![tool_reply("submit", "c1")]);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
    }]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    agent.seed_inherited_context(vec![Message::user("parent context")]);
    let outcome = agent.run("child task", &base_vars("child task")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let messages = agent.messages();
    assert_eq!(messages[0].role, "system");
    assert_eq!(messages[1].content.as_deref(), Some("parent context"));
    assert_eq!(messages[2].content.as_deref(), Some("Task: child task"));
}

#[test]
fn foreground_subagent_action_returns_inline_result_and_accounts() {
    let dir = temp_dir("fg-subagent");
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "child result", 3, 0.4));
    let manager = subagent_manager(&dir, launcher.clone(), 2, 2);
    let request = AgentRequest {
        prompt: "do work".to_string(),
        description: "work".to_string(),
        subagent_type: "implementer".to_string(),
        name: None,
        model: None,
        max_turns: None,
        run_in_background: false,
        resume: None,
        inherit_context: false,
    };
    let calls = vec![agent_call("Agent", json!({"prompt": "do work", "description": "work", "subagent_type": "implementer", "run_in_background": false}), "c1")];
    let actions = vec![rig::message::Action {
        tool_call_id: Some("c1".to_string()),
        kind: ActionKind::Agent(request),
    }];
    let model = ScriptedModel::new(vec![
        action_reply(calls, actions, 0.1),
        tool_reply("submit", "c2"),
    ]);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
    }]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.cost_usd, 0.5, "model cost plus child accounting");
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["stats"]["subagent_calls"], 1);
    assert_eq!(trajectory["info"]["stats"]["subagent_steps"], 3);
    assert_eq!(trajectory["info"]["stats"]["subagent_cost_usd"].as_f64(), Some(0.4));
    let tool = trajectory["messages"].as_array().unwrap().iter().find(|m| m["role"] == "tool").expect("tool observation");
    let content: serde_json::Value = serde_json::from_str(tool["content"].as_str().unwrap()).expect("json");
    assert_eq!(content["tool"], "Agent");
    assert_eq!(content["status"], "finished");
    assert_eq!(content["exit_status"], "Submitted");
    assert_eq!(content["result"], "child result");
    assert_eq!(content["steps"], 3);
    assert_eq!(launcher.requests().len(), 1);
}

#[test]
fn background_subagent_notification_is_delivered_once_before_next_query() {
    let dir = temp_dir("bg-subagent");
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "bg result", 2, 0.3));
    let manager = subagent_manager(&dir, launcher.clone(), 2, 2);
    let request = AgentRequest {
        prompt: "do bg work".to_string(),
        description: "bg work".to_string(),
        subagent_type: "implementer".to_string(),
        name: Some("worker".to_string()),
        model: None,
        max_turns: None,
        run_in_background: true,
        resume: None,
        inherit_context: false,
    };
    let calls = vec![
        agent_call("Agent", json!({"prompt": "do bg work", "description": "bg work", "subagent_type": "implementer", "name": "worker"}), "c1"),
        agent_call("get_subagent_result", json!({"agent_id": "worker", "wait": true}), "c2"),
    ];
    let actions = vec![
        rig::message::Action {
            tool_call_id: Some("c1".to_string()),
            kind: ActionKind::Agent(request),
        },
        rig::message::Action {
            tool_call_id: Some("c2".to_string()),
            kind: ActionKind::GetSubagentResult(rig::message::GetSubagentResultRequest {
                agent_id: "worker".to_string(),
                wait: true,
                verbose: false,
            }),
        },
    ];
    let model = ScriptedModel::new(vec![
        action_reply(calls, actions, 0.0),
        tool_reply("submit", "c3"),
    ]);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
    }]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["stats"]["subagent_calls"], 1);
    assert_eq!(trajectory["info"]["stats"]["subagent_steps"], 2);
    let notification_count = trajectory["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["role"] == "user" && m["content"].as_str().unwrap_or("").starts_with("Background subagent results:"))
        .count();
    assert_eq!(notification_count, 1, "notification is delivered exactly once");
    let notification = trajectory["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "user" && m["content"].as_str().unwrap_or("").starts_with("Background subagent results:"))
        .unwrap();
    let text = notification["content"].as_str().unwrap();
    assert!(text.contains("implementer-1"), "text: {text}");
    assert!(text.contains("worker"), "text: {text}");
    assert!(text.contains("exit_status=Submitted"), "text: {text}");
    assert!(text.contains("bg result"), "text: {text}");
    assert!(text.contains("get_subagent_result"), "text: {text}");
}

#[test]
fn submit_gate_defers_while_background_work_is_pending() {
    let dir = temp_dir("submit-gate");
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "bg result", 2, 0.3));
    let manager = subagent_manager(&dir, launcher.clone(), 2, 2);
    let request = AgentRequest {
        prompt: "do bg work".to_string(),
        description: "bg work".to_string(),
        subagent_type: "implementer".to_string(),
        name: None,
        model: None,
        max_turns: None,
        run_in_background: true,
        resume: None,
        inherit_context: false,
    };
    let calls = vec![
        agent_call("Agent", json!({"prompt": "do bg work", "description": "bg work", "subagent_type": "implementer"}), "c1"),
        agent_call("bash", json!({"command": "echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT"}), "c2"),
        agent_call("bash", json!({"command": "echo later"}), "c3"),
    ];
    let actions = vec![
        rig::message::Action {
            tool_call_id: Some("c1".to_string()),
            kind: ActionKind::Agent(request),
        },
        rig::message::Action {
            tool_call_id: Some("c2".to_string()),
            kind: ActionKind::Bash { command: "echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT".to_string() },
        },
        rig::message::Action {
            tool_call_id: Some("c3".to_string()),
            kind: ActionKind::Bash { command: "echo later".to_string() },
        },
    ];
    let model = ScriptedModel::new(vec![
        action_reply(calls, actions, 0.0),
        tool_reply("submit", "c4"),
    ]);
    let env = RecordingEnv::new(vec![
        ExecOutcome::Submitted {
            submission: "premature".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\npremature", 0),
        },
        ExecOutcome::Submitted {
            submission: "final".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nfinal", 0),
        },
    ]);
    let env_actions = env.actions.clone();
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.submission, "final");
    let executed = env_actions.lock().unwrap();
    assert_eq!(executed.len(), 2, "the skipped action never executes");
    let commands: Vec<&str> = executed
        .iter()
        .map(|action| match &action.kind {
            ActionKind::Bash { command } => command.as_str(),
            other => panic!("unexpected action {other:?}"),
        })
        .collect();
    assert_eq!(commands, vec!["echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT", "submit"]);
    drop(executed);
    let trajectory = read_trajectory(&dir);
    let messages = trajectory["messages"].as_array().unwrap();
    let tool_messages: Vec<&serde_json::Value> = messages.iter().filter(|m| m["role"] == "tool").collect();
    assert_eq!(tool_messages.len(), 4, "every tool call gets a paired observation");
    let skipped: serde_json::Value = serde_json::from_str(tool_messages[2]["content"].as_str().unwrap()).expect("json");
    assert_eq!(skipped["status"], "skipped");
    assert_eq!(skipped["tool"], "bash");
    assert_eq!(tool_messages[2]["tool_call_id"], "c3");
    assert_eq!(tool_messages[3]["tool_call_id"], "c4", "the final submit call is paired too");
    let notification_count = messages
        .iter()
        .filter(|m| m["role"] == "user" && m["content"].as_str().unwrap_or("").starts_with("Background subagent results:"))
        .count();
    assert_eq!(notification_count, 1, "deferred submit delivers the notification");
}

#[test]
fn foreground_subagent_never_triggers_the_submit_gate() {
    let dir = temp_dir("fg-no-gate");
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "fg result", 1, 0.1));
    let manager = subagent_manager(&dir, launcher, 2, 2);
    let request = AgentRequest {
        prompt: "do fg work".to_string(),
        description: "fg work".to_string(),
        subagent_type: "implementer".to_string(),
        name: None,
        model: None,
        max_turns: None,
        run_in_background: false,
        resume: None,
        inherit_context: false,
    };
    let calls = vec![
        agent_call("Agent", json!({"prompt": "do fg work", "description": "fg work", "subagent_type": "implementer", "run_in_background": false}), "c1"),
        agent_call("bash", json!({"command": "echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT"}), "c2"),
    ];
    let actions = vec![
        rig::message::Action {
            tool_call_id: Some("c1".to_string()),
            kind: ActionKind::Agent(request),
        },
        rig::message::Action {
            tool_call_id: Some("c2".to_string()),
            kind: ActionKind::Bash { command: "echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT".to_string() },
        },
    ];
    let model = ScriptedModel::new(vec![action_reply(calls, actions, 0.0)]);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
    }]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.submission, "done");
}

#[test]
fn subagent_validation_errors_become_tool_observations() {
    let dir = temp_dir("subagent-errors");
    let launcher = Arc::new(FakeLauncher::new());
    let manager = subagent_manager(&dir, launcher, 2, 2);
    let request = AgentRequest {
        prompt: "do work".to_string(),
        description: "work".to_string(),
        subagent_type: "implementer".to_string(),
        name: None,
        model: None,
        max_turns: None,
        run_in_background: false,
        resume: None,
        inherit_context: false,
    };
    let calls = vec![agent_call("Agent", json!({"prompt": "do work", "description": "work", "subagent_type": "implementer", "run_in_background": false}), "c1")];
    let actions = vec![rig::message::Action {
        tool_call_id: Some("c1".to_string()),
        kind: ActionKind::Agent(request),
    }];
    let model = ScriptedModel::new(vec![action_reply(calls, actions, 0.0), tool_reply("submit", "c2")]);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
    }]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::None);
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let trajectory = read_trajectory(&dir);
    let tool = trajectory["messages"].as_array().unwrap().iter().find(|m| m["role"] == "tool").expect("tool observation");
    let content: serde_json::Value = serde_json::from_str(tool["content"].as_str().unwrap()).expect("json");
    assert_eq!(content["status"], "error");
    assert!(content["message"].as_str().unwrap().contains("not allowed"), "content: {content}");
}

#[test]
fn get_and_steer_actions_return_typed_observations() {
    let dir = temp_dir("get-steer");
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "child result", 2, 0.2));
    let manager = subagent_manager(&dir, launcher, 2, 2);
    let spawn = AgentRequest {
        prompt: "do work".to_string(),
        description: "work".to_string(),
        subagent_type: "implementer".to_string(),
        name: Some("worker".to_string()),
        model: None,
        max_turns: None,
        run_in_background: false,
        resume: None,
        inherit_context: false,
    };
    let calls = vec![
        agent_call("Agent", json!({"prompt": "do work", "description": "work", "subagent_type": "implementer", "name": "worker", "run_in_background": false}), "c1"),
        agent_call("get_subagent_result", json!({"agent_id": "worker", "verbose": true}), "c2"),
        agent_call("steer_subagent", json!({"agent_id": "worker", "message": "late"}), "c3"),
    ];
    let actions = vec![
        rig::message::Action {
            tool_call_id: Some("c1".to_string()),
            kind: ActionKind::Agent(spawn),
        },
        rig::message::Action {
            tool_call_id: Some("c2".to_string()),
            kind: ActionKind::GetSubagentResult(rig::message::GetSubagentResultRequest {
                agent_id: "worker".to_string(),
                wait: false,
                verbose: true,
            }),
        },
        rig::message::Action {
            tool_call_id: Some("c3".to_string()),
            kind: ActionKind::SteerSubagent(rig::message::SteerSubagentRequest {
                agent_id: "worker".to_string(),
                message: "late".to_string(),
            }),
        },
    ];
    let model = ScriptedModel::new(vec![action_reply(calls, actions, 0.0), tool_reply("submit", "c4")]);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
    }]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let trajectory = read_trajectory(&dir);
    let tools: Vec<&serde_json::Value> = trajectory["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["role"] == "tool")
        .collect();
    assert_eq!(tools.len(), 4, "three subagent calls plus the final submit call");
    assert_eq!(tools[3]["tool_call_id"], "c4");
    let get: serde_json::Value = serde_json::from_str(tools[1]["content"].as_str().unwrap()).expect("json");
    assert_eq!(get["tool"], "get_subagent_result");
    assert_eq!(get["status"], "finished");
    assert_eq!(get["result"], "child result");
    assert!(get["messages"].is_array(), "verbose includes messages");
    let steer: serde_json::Value = serde_json::from_str(tools[2]["content"].as_str().unwrap()).expect("json");
    assert_eq!(steer["tool"], "steer_subagent");
    assert_eq!(steer["status"], "rejected");
}

#[test]
fn fatal_finish_cancels_background_children_and_accounts() {
    let dir = temp_dir("fatal-cancel");
    let gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "partial", 4, 0.7).with_gate(gate.clone()));
    let manager = subagent_manager(&dir, launcher.clone(), 1, 2);
    let request = AgentRequest {
        prompt: "do bg work".to_string(),
        description: "bg work".to_string(),
        subagent_type: "implementer".to_string(),
        name: None,
        model: None,
        max_turns: None,
        run_in_background: true,
        resume: None,
        inherit_context: false,
    };
    let calls = vec![agent_call("Agent", json!({"prompt": "do bg work", "description": "bg work", "subagent_type": "implementer"}), "c1")];
    let actions = vec![rig::message::Action {
        tool_call_id: Some("c1".to_string()),
        kind: ActionKind::Agent(request),
    }];
    let inner = ScriptedModel::new(vec![
        action_reply(calls, actions, 0.0),
        QueryResult::Message(Message::assistant(Some("waiting".to_string()), Vec::new(), json!({"actions": [], "cost": 0.0}))),
    ]);
    let model = WaitForRequestModel::new(inner, launcher.clone());
    let env = RecordingEnv::new(Vec::new());
    let limits = Limits { max_steps: 2, ..Limits::default() };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let opener = {
        let gate = gate.clone();
        let launcher = launcher.clone();
        std::thread::spawn(move || {
            while launcher.requests().is_empty() {
                std::thread::sleep(Duration::from_millis(5));
            }
            let (lock, cv) = &*gate;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        })
    };
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    opener.join().expect("opener");
    assert_eq!(outcome.exit_status, "LimitsExceeded");
    let trajectory = read_trajectory(&dir);
    let record = trajectory["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "tool")
        .expect("tool observation");
    let content: serde_json::Value = serde_json::from_str(record["content"].as_str().unwrap()).expect("json");
    assert_eq!(content["status"], "running");
    assert_eq!(outcome.cost_usd, 0.7, "cancelled child cost rolls into the parent");
    assert_eq!(trajectory["info"]["stats"]["subagent_steps"], 4);
    assert_eq!(trajectory["info"]["stats"]["subagent_cost_usd"].as_f64(), Some(0.7));
}

#[test]
fn inherit_context_passes_projected_parent_messages_to_child() {
    let dir = temp_dir("inherit-context");
    let launcher = Arc::new(FakeLauncher::new());
    let manager = subagent_manager(&dir, launcher.clone(), 2, 2);
    let request = AgentRequest {
        prompt: "child work".to_string(),
        description: "child work".to_string(),
        subagent_type: "implementer".to_string(),
        name: None,
        model: None,
        max_turns: None,
        run_in_background: false,
        resume: None,
        inherit_context: true,
    };
    let calls = vec![agent_call("Agent", json!({"prompt": "child work", "description": "child work", "subagent_type": "implementer", "run_in_background": false, "inherit_context": true}), "c1")];
    let actions = vec![rig::message::Action {
        tool_call_id: Some("c1".to_string()),
        kind: ActionKind::Agent(request),
    }];
    let model = ScriptedModel::new(vec![action_reply(calls, actions, 0.0), tool_reply("submit", "c2")]);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
    }]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let requests = launcher.requests();
    assert_eq!(requests.len(), 1);
    assert!(!requests[0].parent_messages.is_empty(), "inherited parent messages are passed");
    assert!(requests[0].parent_messages.iter().all(|m| m.role != "system"), "system prompt is not duplicated");
}


#[test]
fn submit_gate_wait_timeout_finishes_time_exceeded() {
    let dir = temp_dir("submit-gate-timeout");
    let gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
    let launcher = Arc::new(FakeLauncher::new().with_gate(gate.clone()));
    let manager = subagent_manager(&dir, launcher, 1, 2);
    let request = AgentRequest {
        prompt: "do bg work".to_string(),
        description: "bg work".to_string(),
        subagent_type: "implementer".to_string(),
        name: None,
        model: None,
        max_turns: None,
        run_in_background: true,
        resume: None,
        inherit_context: false,
    };
    let calls = vec![
        agent_call("Agent", json!({"prompt": "do bg work", "description": "bg work", "subagent_type": "implementer"}), "c1"),
        agent_call("bash", json!({"command": "echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT"}), "c2"),
    ];
    let actions = vec![
        rig::message::Action {
            tool_call_id: Some("c1".to_string()),
            kind: ActionKind::Agent(request),
        },
        rig::message::Action {
            tool_call_id: Some("c2".to_string()),
            kind: ActionKind::Bash { command: "echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT".to_string() },
        },
    ];
    let model = ScriptedModel::new(vec![action_reply(calls, actions, 0.0)]);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "premature".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\npremature", 0),
    }]);
    let limits = Limits { time_limit_secs: 1, ..Limits::default() };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let opener = {
        let gate = gate.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1100));
            let (lock, cv) = &*gate;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        })
    };
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    opener.join().expect("opener");
    assert_eq!(outcome.exit_status, "TimeExceeded");
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["exit_status"], "TimeExceeded");
}

#[test]
fn background_notification_is_visible_in_the_next_model_query() {
    let dir = temp_dir("bg-next-query");
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "bg result", 2, 0.3));
    let manager = subagent_manager(&dir, launcher, 2, 2);
    let request = AgentRequest {
        prompt: "do bg work".to_string(),
        description: "bg work".to_string(),
        subagent_type: "implementer".to_string(),
        name: Some("worker".to_string()),
        model: None,
        max_turns: None,
        run_in_background: true,
        resume: None,
        inherit_context: false,
    };
    let calls = vec![
        agent_call("Agent", json!({"prompt": "do bg work", "description": "bg work", "subagent_type": "implementer", "name": "worker"}), "c1"),
        agent_call("get_subagent_result", json!({"agent_id": "worker", "wait": true}), "c2"),
    ];
    let actions = vec![
        rig::message::Action {
            tool_call_id: Some("c1".to_string()),
            kind: ActionKind::Agent(request),
        },
        rig::message::Action {
            tool_call_id: Some("c2".to_string()),
            kind: ActionKind::GetSubagentResult(rig::message::GetSubagentResultRequest {
                agent_id: "worker".to_string(),
                wait: true,
                verbose: false,
            }),
        },
    ];
    let inner = ScriptedModel::new(vec![action_reply(calls, actions, 0.0), tool_reply("submit", "c3")]);
    let (model, seen, _) = SharedModel::new(inner);
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "done".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
    }]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    let second = &seen[1];
    let notification = second
        .iter()
        .find(|message| message.role == "user" && message.content.as_deref().unwrap_or("").starts_with("Background subagent results:"))
        .expect("second query sees the background notification");
    let text = notification.content.as_deref().unwrap();
    assert!(text.contains("bg result"), "text: {text}");
    assert!(text.contains("implementer-1"), "text: {text}");
}

#[test]
fn steering_message_is_delivered_at_the_child_boundary_and_redacted() {
    let dir = temp_dir("steer-boundary");
    let control = Arc::new(rig::subagent::SubagentControl::new());
    let inner = ScriptedModel::new(vec![
        tool_reply("echo 1", "c1"),
        tool_reply("submit", "c2"),
    ])
    .with_secret("sk-steer");
    let model = SteeringModel::new(inner, control.clone());
    let env = RecordingEnv::new(vec![
        completed("1", 0),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
        },
    ]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let outcome = agent
        .run_with_control("demo", &base_vars("demo"), Some(control))
        .expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let trajectory = read_trajectory(&dir);
    let messages = trajectory["messages"].as_array().unwrap();
    let steer = messages
        .iter()
        .find(|m| m["role"] == "user" && m["content"].as_str().unwrap_or("").contains("steer after first query"))
        .expect("steering message is appended as a user message");
    assert_eq!(steer["content"], "steer after first query <redacted>");
    let steer_index = messages.iter().position(|m| m == steer).unwrap();
    let second_assistant = messages
        .iter()
        .enumerate()
        .filter(|(_, m)| m["role"] == "assistant")
        .nth(1)
        .map(|(index, _)| index)
        .expect("second assistant message");
    assert!(steer_index < second_assistant, "steering lands before the next query");
}

#[test]
fn split_turn_compaction_merges_history_and_turn_prefix_summaries() {
    let dir = temp_dir("compact-split");
    let control = Arc::new(rig::subagent::SubagentControl::new());
    let inner = ScriptedModel::new(vec![
        tool_reply("echo 1", "c1"),
        tool_reply("echo 2", "c2"),
        tool_reply("submit", "c3"),
    ])
    .with_summaries(vec![
        Ok(summary_cached("HISTORY-SUMMARY", 10, 5, 6, 0.1)),
        Ok(summary_cached("TURN-PREFIX-SUMMARY", 8, 4, 1, 0.05)),
    ]);
    let model = SteeringModel::new(inner, control.clone());
    let env = RecordingEnv::new(vec![
        completed("1", 0),
        completed("2", 0),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
        },
    ]);
    let limits = Limits {
        context_window_tokens: 80,
        compact_reserve_tokens: 10,
        compact_keep_tokens: 30,
        ..Limits::default()
    };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent
        .run_with_control("demo", &base_vars("demo"), Some(control))
        .expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let trajectory = read_trajectory(&dir);
    let compactions = trajectory["compactions"].as_array().expect("compactions");
    assert_eq!(compactions.len(), 1);
    assert_eq!(compactions[0]["split_turn"], true, "assistant cut after a mid-run user message is a split turn");
    let summary = compactions[0]["summary"].as_str().unwrap();
    assert!(summary.contains("HISTORY-SUMMARY"), "summary: {summary}");
    assert!(summary.contains("**Turn Context (split turn):**"), "summary: {summary}");
    assert!(summary.contains("TURN-PREFIX-SUMMARY"), "summary: {summary}");
    assert_eq!(compactions[0]["usage"]["prompt_tokens"], 18);
    assert_eq!(compactions[0]["usage"]["cached_tokens"], 7);
    assert_eq!(outcome.prompt_tokens, 18, "compaction usage contributes to token stats");
    assert_eq!(outcome.cached_tokens, 7);
    assert_eq!(compactions[0]["usage"]["completion_tokens"], 9);
    assert!((compactions[0]["cost_usd"].as_f64().unwrap() - 0.15).abs() < 1e-9);
    assert_eq!(trajectory["info"]["stats"]["compactions"], 1);
    assert!((trajectory["info"]["stats"]["compaction_cost_usd"].as_f64().unwrap() - 0.15).abs() < 1e-9);
    assert!(
        trajectory["messages"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| !m["content"].as_str().unwrap_or("").contains("<summary>")),
        "raw trajectory messages stay complete and unprojected"
    );
}

#[test]
fn repeat_compaction_updates_the_previous_summary() {
    let dir = temp_dir("compact-repeat");
    let inner = ScriptedModel::new(vec![
        tool_reply("echo 1", "c1"),
        tool_reply("echo 2", "c2"),
        tool_reply("echo 3", "c3"),
        tool_reply("submit", "c4"),
    ])
    .with_summaries(vec![
        Ok(summary("FIRST-SUMMARY", 10, 5, 0.1)),
        Ok(summary("SECOND-SUMMARY", 12, 6, 0.2)),
    ]);
    let (model, _seen, summaries) = SharedModel::new(inner);
    let env = RecordingEnv::new(vec![
        completed("1", 0),
        completed("2", 0),
        completed("3", 0),
        ExecOutcome::Submitted {
            submission: "done".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\ndone", 0),
        },
    ]);
    let limits = Limits {
        context_window_tokens: 80,
        compact_reserve_tokens: 10,
        compact_keep_tokens: 30,
        ..Limits::default()
    };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "Submitted");
    let trajectory = read_trajectory(&dir);
    let compactions = trajectory["compactions"].as_array().expect("compactions");
    assert_eq!(compactions.len(), 2, "two compactions run in one session");
    let first_kept = compactions[0]["first_kept_index"].as_u64().unwrap() as usize;
    let second_kept = compactions[1]["first_kept_index"].as_u64().unwrap() as usize;
    assert!(second_kept > first_kept, "the second compaction starts at the previous kept boundary");
    assert_eq!(compactions[1]["split_turn"], false);
    assert_eq!(trajectory["info"]["stats"]["compactions"], 2);
    assert!((trajectory["info"]["stats"]["compaction_cost_usd"].as_f64().unwrap() - 0.3).abs() < 1e-9);
    let requests = summaries.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].2.contains("FIRST-SUMMARY") || requests[0].2.contains("[User]"), "first prompt carries the history");
    assert!(requests[1].2.contains("<previous-summary>"), "second prompt carries the previous summary: {}", requests[1].2);
    assert!(requests[1].2.contains("FIRST-SUMMARY"), "second prompt includes the first summary text");
    assert!(requests[1].1.contains("update an existing conversation summary"), "second prompt uses the Update system prompt");
}

#[test]
fn run_turn_keeps_session_messages_cost_and_per_turn_steps() {
    let dir = temp_dir("run-turn");
    let inner = ScriptedModel::new(vec![
        tool_reply_cost("submit", "c1", 0.25),
        tool_reply_cost("submit", "c2", 0.5),
    ]);
    let (model, seen, _summaries) = SharedModel::new(inner);
    let env = RecordingEnv::new(vec![
        ExecOutcome::Submitted {
            submission: "first".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nfirst", 0),
        },
        ExecOutcome::Submitted {
            submission: "second".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nsecond", 0),
        },
    ]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let first = agent.run_turn("first task", &base_vars("first task")).expect("first turn");
    assert_eq!(first.exit_status, "Submitted");
    assert_eq!(first.submission, "first");
    assert_eq!(first.steps, 1);
    assert!((first.cost_usd - 0.25).abs() < 1e-9, "first cost: {}", first.cost_usd);

    let second = agent.run_turn("second task", &base_vars("second task")).expect("second turn");
    assert_eq!(second.exit_status, "Submitted");
    assert_eq!(second.submission, "second");
    assert_eq!(second.steps, 1, "per-turn steps reset");
    assert!((second.cost_usd - 0.75).abs() < 1e-9, "cost accumulates: {}", second.cost_usd);

    let messages = agent.messages();
    assert_eq!(messages[0].role, "system");
    assert!(messages.iter().any(|m| m.content.as_deref() == Some("Task: first task")), "first turn message kept");
    assert!(messages.iter().any(|m| m.content.as_deref() == Some("Task: second task")), "second turn message added");
    let prior_output = messages
        .iter()
        .filter(|m| m.role == "tool")
        .find_map(|m| {
            let value: serde_json::Value = serde_json::from_str(m.content.as_deref()?).ok()?;
            (value["output"].as_str() == Some("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nfirst")).then_some(())
        });
    assert!(prior_output.is_some(), "prior submission text stays in history");
    let exits: Vec<&Message> = messages.iter().filter(|m| m.role == "exit").collect();
    assert_eq!(exits.len(), 1, "only the final turn's exit message remains");
    assert_eq!(exits[0].exit_status(), Some("Submitted"));
    assert_eq!(messages.last().unwrap().role, "exit");

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2, "one model request per turn");
    assert!(seen[1].iter().all(|m| m.role != "exit"), "second turn request strips prior exit messages");
    assert!(
        seen[1].iter().any(|m| m.content.as_deref() == Some("Task: first task")),
        "prior history reaches the second turn request"
    );
    assert!(
        seen[1]
            .iter()
            .any(|m| m.role == "tool" && m.content.as_deref().unwrap_or("").contains("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT")),
        "prior tool observation reaches the second turn request"
    );

    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["stats"]["model_calls"], 2, "trajectory model_calls is cumulative");
    assert_eq!(trajectory["info"]["exit_status"], "Submitted");
    assert_eq!(trajectory["info"]["submission"], "second");
}

#[test]
fn reset_session_restores_system_message_and_clears_stats() {
    let dir = temp_dir("reset-session");
    let model = ScriptedModel::new(vec![
        tool_reply_cost("submit", "c1", 0.25),
        tool_reply_cost("submit", "c2", 0.5),
    ]);
    let env = RecordingEnv::new(vec![
        ExecOutcome::Submitted {
            submission: "first".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nfirst", 0),
        },
        ExecOutcome::Submitted {
            submission: "second".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nsecond", 0),
        },
    ]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    agent.run_turn("first task", &base_vars("first task")).expect("first turn");
    agent.reset_session();
    assert_eq!(agent.messages().len(), 1, "reset leaves only the system message");
    assert_eq!(agent.messages()[0].role, "system");
    let outcome = agent.run_turn("second task", &base_vars("second task")).expect("second turn");
    assert_eq!(outcome.exit_status, "Submitted");
    assert_eq!(outcome.steps, 1);
    assert!((outcome.cost_usd - 0.5).abs() < 1e-9, "cost resets with the session: {}", outcome.cost_usd);
    assert!(!agent.messages().iter().any(|m| m.content.as_deref() == Some("Task: first task")), "cleared history is gone");
}

#[test]
fn session_mode_agent_runs_a_second_turn_with_a_background_subagent() {
    let dir = temp_dir("session-subagent");
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "bg result", 2, 0.3));
    let manager = subagent_manager(&dir, launcher.clone(), 2, 2);
    let turn_reply = |name: &str, spawn_id: &str, get_id: &str| -> QueryResult {
        let calls = vec![
            agent_call(
                "Agent",
                json!({"prompt": "do bg work", "description": "bg work", "subagent_type": "implementer", "name": name}),
                spawn_id,
            ),
            agent_call("get_subagent_result", json!({"agent_id": name, "wait": true}), get_id),
        ];
        let actions = vec![
            rig::message::Action {
                tool_call_id: Some(spawn_id.to_string()),
                kind: ActionKind::Agent(AgentRequest {
                    prompt: "do bg work".to_string(),
                    description: "bg work".to_string(),
                    subagent_type: "implementer".to_string(),
                    name: Some(name.to_string()),
                    model: None,
                    max_turns: None,
                    run_in_background: true,
                    resume: None,
                    inherit_context: false,
                }),
            },
            rig::message::Action {
                tool_call_id: Some(get_id.to_string()),
                kind: ActionKind::GetSubagentResult(rig::message::GetSubagentResultRequest {
                    agent_id: name.to_string(),
                    wait: true,
                    verbose: false,
                }),
            },
        ];
        action_reply(calls, actions, 0.0)
    };
    let model = ScriptedModel::new(vec![
        turn_reply("worker1", "c1", "c2"),
        tool_reply("submit", "c3"),
        turn_reply("worker2", "c4", "c5"),
        tool_reply("submit", "c6"),
    ]);
    let env = RecordingEnv::new(vec![
        ExecOutcome::Submitted {
            submission: "first".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nfirst", 0),
        },
        ExecOutcome::Submitted {
            submission: "second".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nsecond", 0),
        },
    ]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    agent.set_session_mode(true);
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let first = agent.run_turn("first task", &base_vars("first task")).expect("first turn");
    assert_eq!(first.exit_status, "Submitted");
    let second = agent.run_turn("second task", &base_vars("second task")).expect("second turn");
    assert_eq!(second.exit_status, "Submitted");
    assert_eq!(second.submission, "second");
    assert_eq!(launcher.requests().len(), 2, "both turns launch a background child");
    assert!((second.cost_usd - 0.6).abs() < 1e-9, "turn-2 cost includes both children: {}", second.cost_usd);
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["stats"]["subagent_calls"], 2);
    assert_eq!(trajectory["info"]["stats"]["subagent_steps"], 4);
    assert_eq!(trajectory["info"]["stats"]["subagent_cost_usd"].as_f64(), Some(0.6));
    agent.close_session();
}

#[test]
fn close_session_cancels_pending_background_child() {
    let dir = temp_dir("session-close");
    let gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "gated", 2, 0.3).with_gate(gate.clone()));
    let manager = subagent_manager(&dir, launcher.clone(), 2, 2);
    let calls = vec![agent_call(
        "Agent",
        json!({"prompt": "do bg work", "description": "bg work", "subagent_type": "implementer", "name": "worker"}),
        "c1",
    )];
    let actions = vec![rig::message::Action {
        tool_call_id: Some("c1".to_string()),
        kind: ActionKind::Agent(AgentRequest {
            prompt: "do bg work".to_string(),
            description: "bg work".to_string(),
            subagent_type: "implementer".to_string(),
            name: Some("worker".to_string()),
            model: None,
            max_turns: None,
            run_in_background: true,
            resume: None,
            inherit_context: false,
        }),
    }];
    let inner = ScriptedModel::new(vec![
        action_reply(calls, actions, 0.0),
        tool_reply("submit", "c2"),
    ]);
    let model = WaitForRequestModel::new(inner, launcher.clone());
    let env = RecordingEnv::new(vec![ExecOutcome::Submitted {
        submission: "first".to_string(),
        output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nfirst", 0),
    }]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    agent.set_session_mode(true);
    attach_subagents(&mut agent, manager, &dir, AllowedSubagents::All);
    let outcome = agent.run_turn("first task", &base_vars("first task")).expect("turn");
    assert_eq!(outcome.exit_status, "Submitted", "session mode does not wait for the gated child");
    while launcher.controls.lock().unwrap().is_empty() {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!launcher.controls.lock().unwrap()[0].is_cancelled(), "child is still pending before close_session");
    let opener = {
        let gate = gate.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            let (lock, cv) = &*gate;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        })
    };
    let started = Instant::now();
    agent.close_session();
    assert!(started.elapsed() < Duration::from_secs(1), "close_session returns quickly");
    opener.join().expect("opener");
    assert!(launcher.controls.lock().unwrap()[0].is_cancelled(), "close_session cancels the pending child");
}

#[test]
fn run_turn_keeps_compaction_across_turns() {
    let dir = temp_dir("turn-compaction");
    let inner = ScriptedModel::new(vec![
        tool_reply("echo 1", "c1"),
        tool_reply("echo 2", "c2"),
        QueryResult::Message(Message::assistant(
            Some("running".to_string()),
            vec![ToolCall {
                id: "c3".to_string(),
                kind: "function".to_string(),
                function: ToolFunction {
                    name: "bash".to_string(),
                    arguments: json!({"command": "submit"}).to_string(),
                },
            }],
            json!({
                "actions": [{"tool_call_id": "c3", "kind": {"tool": "bash", "command": "submit"}}],
                "cost": 0.0,
                "usage": {"prompt_tokens": 3, "completion_tokens": 2}
            }),
        )),
        tool_reply("submit", "c4"),
    ])
    .with_summaries(vec![Ok(summary("CROSS-TURN-SUMMARY", 10, 5, 0.1))]);
    let (model, seen, summaries) = SharedModel::new(inner);
    let env = RecordingEnv::new(vec![
        completed("1", 0),
        completed("2", 0),
        ExecOutcome::Submitted {
            submission: "first".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nfirst", 0),
        },
        ExecOutcome::Submitted {
            submission: "second".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nsecond", 0),
        },
    ]);
    let limits = Limits {
        context_window_tokens: 60,
        compact_reserve_tokens: 10,
        compact_keep_tokens: 5,
        ..Limits::default()
    };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let first = agent.run_turn("first task", &base_vars("first task")).expect("first turn");
    assert_eq!(first.exit_status, "Submitted");
    assert_eq!(summaries.lock().unwrap().len(), 1, "turn 1 compacts once");

    let second = agent.run_turn("second task", &base_vars("second task")).expect("second turn");
    assert_eq!(second.exit_status, "Submitted");
    assert_eq!(second.submission, "second");
    assert_eq!(summaries.lock().unwrap().len(), 1, "turn 2 does not re-summarize");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 4, "three requests in turn 1 and one in turn 2");
    let turn2_request = seen.last().expect("second turn request");
    assert!(
        turn2_request
            .iter()
            .any(|m| m.role == "user" && m.content.as_deref().unwrap_or("").contains("<summary>")),
        "turn 2 request carries the summary block"
    );
    assert!(
        turn2_request.iter().any(|m| m.content.as_deref().unwrap_or("").contains("CROSS-TURN-SUMMARY")),
        "turn 2 request carries the summary text"
    );
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["compactions"].as_array().unwrap().len(), 1);
    assert_eq!(trajectory["info"]["stats"]["compactions"], 1);
    assert_eq!(trajectory["info"]["stats"]["model_calls"], 4);
    assert_eq!(trajectory["info"]["exit_status"], "Submitted");
}

#[test]
fn reset_session_clears_compaction_and_total_calls() {
    let dir = temp_dir("reset-compaction");
    let inner = ScriptedModel::new(vec![
        tool_reply("echo 1", "c1"),
        tool_reply("echo 2", "c2"),
        tool_reply("submit", "c3"),
        tool_reply("submit", "c4"),
    ])
    .with_summaries(vec![Ok(summary("RESET-SUMMARY", 10, 5, 0.1))]);
    let (model, seen, summaries) = SharedModel::new(inner);
    let env = RecordingEnv::new(vec![
        completed("1", 0),
        completed("2", 0),
        ExecOutcome::Submitted {
            submission: "first".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nfirst", 0),
        },
        ExecOutcome::Submitted {
            submission: "second".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nsecond", 0),
        },
    ]);
    let limits = Limits {
        context_window_tokens: 60,
        compact_reserve_tokens: 10,
        compact_keep_tokens: 5,
        ..Limits::default()
    };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let first = agent.run_turn("first task", &base_vars("first task")).expect("first turn");
    assert_eq!(first.exit_status, "Submitted");
    assert_eq!(summaries.lock().unwrap().len(), 1, "turn 1 compacts once");

    agent.reset_session();
    assert_eq!(agent.messages().len(), 1, "reset leaves only the system message");
    assert_eq!(agent.messages()[0].role, "system");

    let second = agent.run_turn("second task", &base_vars("second task")).expect("second turn");
    assert_eq!(second.exit_status, "Submitted");
    assert_eq!(second.submission, "second");
    let seen = seen.lock().unwrap();
    let turn2_request = seen.last().expect("second turn request");
    assert_eq!(turn2_request.len(), 2, "turn 2 request is system plus the new user message");
    assert_eq!(turn2_request[0].role, "system");
    assert_eq!(turn2_request[1].role, "user");
    assert!(
        turn2_request.iter().all(|m| !m.content.as_deref().unwrap_or("").contains("<summary>")),
        "reset drops the compaction summary"
    );
    assert_eq!(summaries.lock().unwrap().len(), 1, "turn 2 does not summarize");
    let trajectory = read_trajectory(&dir);
    assert!(trajectory["compactions"].as_array().unwrap().is_empty());
    assert_eq!(trajectory["info"]["stats"]["compactions"], 0);
    assert_eq!(trajectory["info"]["stats"]["model_calls"], 1);
}


#[test]
fn token_stats_accumulate_across_turns_format_errors_and_clear_on_reset() {
    let mut format_error = Message::user("format error");
    format_error.extra = Some(json!({
        "usage": {"prompt_tokens": 30, "completion_tokens": 0, "cached_tokens": 10}
    }));

    let dir = temp_dir("token-stats");
    let model = ScriptedModel::new(vec![
        cached_reply("submit", "c1", 100, 10, 80),
        QueryResult::FormatError(format_error),
        cached_reply("submit", "c2", 50, 5, 40),
        cached_reply("submit", "c3", 20, 2, 0),
    ]);
    let env = RecordingEnv::new(vec![
        ExecOutcome::Submitted {
            submission: "first".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nfirst", 0),
        },
        ExecOutcome::Submitted {
            submission: "second".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nsecond", 0),
        },
        ExecOutcome::Submitted {
            submission: "third".to_string(),
            output: bash_output("COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nthird", 0),
        },
    ]);
    let mut agent = Agent::new(model, env, config_for(&dir, Limits::default()));
    let first = agent.run_turn("first task", &base_vars("first task")).expect("first turn");
    assert_eq!(first.prompt_tokens, 100);
    assert_eq!(first.completion_tokens, 10);
    assert_eq!(first.cached_tokens, 80);
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["stats"]["prompt_tokens"], 100);
    assert_eq!(trajectory["info"]["stats"]["completion_tokens"], 10);
    assert_eq!(trajectory["info"]["stats"]["cached_tokens"], 80);

    let second = agent.run_turn("second task", &base_vars("second task")).expect("second turn");
    assert_eq!(second.prompt_tokens, 180, "format error and second reply add to the first turn");
    assert_eq!(second.completion_tokens, 15);
    assert_eq!(second.cached_tokens, 130);
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["stats"]["completion_tokens"], 15);
    assert_eq!(trajectory["info"]["stats"]["cached_tokens"], 130);

    agent.reset_session();
    let third = agent.run_turn("third task", &base_vars("third task")).expect("third turn");
    assert_eq!(third.prompt_tokens, 20);
    assert_eq!(third.completion_tokens, 2);
    assert_eq!(third.cached_tokens, 0);
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["stats"]["prompt_tokens"], 20);
    assert_eq!(trajectory["info"]["stats"]["completion_tokens"], 2);
    assert_eq!(trajectory["info"]["stats"]["cached_tokens"], 0);
}

#[test]
fn token_stats_are_kept_on_a_step_limit_outcome() {
    let dir = temp_dir("token-step-limit");
    let model = ScriptedModel::new(vec![cached_reply("echo 1", "c1", 20, 5, 10)]);
    let env = RecordingEnv::new(vec![completed("1", 0)]);
    let limits = Limits { max_steps: 1, ..Limits::default() };
    let mut agent = Agent::new(model, env, config_for(&dir, limits));
    let outcome = agent.run("demo", &base_vars("demo")).expect("run");
    assert_eq!(outcome.exit_status, "LimitsExceeded");
    assert_eq!(outcome.prompt_tokens, 20);
    assert_eq!(outcome.completion_tokens, 5);
    assert_eq!(outcome.cached_tokens, 10);
    let trajectory = read_trajectory(&dir);
    assert_eq!(trajectory["info"]["stats"]["prompt_tokens"], 20);
    assert_eq!(trajectory["info"]["stats"]["completion_tokens"], 5);
    assert_eq!(trajectory["info"]["stats"]["cached_tokens"], 10);
}
