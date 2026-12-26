#[path = "support/http.rs"]
mod http;
#[path = "support/fixture_harness.rs"]
mod fixture_harness;
#[path = "support/task_fixture.rs"]
mod task_fixture;
#[path = "support/write_file.rs"]
mod write_file;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::json;

use fixture_harness::fixture_harness;
use http::*;
use task_fixture::{write_scoped_task, write_task, write_task_text, SCOPED_TASK, VALID_TASK_PLAN};
use write_file::write_file;

const RIG_ENV_VARS: &[&str] = &[
    "RIG_MODEL",
    "RIG_API_BASE",
    "RIG_API_KEY",
    "RIG_API_KEY_FILE",
    "RIG_HOME",
    "RIG_LEDGER",
    "RIG_COST_LIMIT",
    "RIG_INPUT_COST_PER_MTOK",
    "RIG_OUTPUT_COST_PER_MTOK",
    "RIG_CACHE_READ_COST_PER_MTOK",
    "RIG_REASONING_EFFORT",
    "RIG_MAX_STEPS",
    "RIG_TIME_LIMIT_SECS",
    "RIG_COMMAND_TIMEOUT_SECS",
    "RIG_REQUEST_TIMEOUT_SECS",
    "RIG_MAX_OUTPUT_TOKENS",
    "RIG_MAX_RESPONSE_BYTES",
    "RIG_RETRIES",
    "RIG_RETRY_BASE_MS",
    "RIG_KEEP_RUNS",
    "RIG_CONTEXT_WINDOW_TOKENS",
    "RIG_COMPACT_RESERVE_TOKENS",
    "RIG_COMPACT_KEEP_TOKENS",
    "RIG_COMPACT_MODEL",
    "RIG_MAX_SUBAGENTS",
    "RIG_SUBAGENT_DEPTH",
];

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn rig_command(cwd: &Path, envs: &[(&str, &str)], args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rig"));
    command.current_dir(cwd).args(args);
    for key in RIG_ENV_VARS {
        command.env_remove(key);
    }
    for (key, value) in envs {
        command.env(key, value);
    }
    command
}

fn rig_bytes(cwd: &Path, envs: &[(&str, &str)], args: &[&str], stdin: &[u8]) -> Output {
    let mut command = rig_command(cwd, envs, args);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().expect("spawn rig");
    child.stdin.as_mut().expect("stdin").write_all(stdin).expect("write stdin");
    child.wait_with_output().expect("rig output")
}

fn rig(cwd: &Path, envs: &[(&str, &str)], args: &[&str], stdin: Option<&str>) -> Output {
    match stdin {
        Some(text) => rig_bytes(cwd, envs, args, text.as_bytes()),
        None => rig_command(cwd, envs, args).output().expect("rig output"),
    }
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn code_of(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

fn chat_tool_call_body_with_usage(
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

fn chat_two_bash_tool_calls_body(first: &str, second: &str) -> String {
    let mut body: serde_json::Value = serde_json::from_str(&chat_tool_call_body(first, "c1")).expect("base tool call body");
    let calls = body["choices"][0]["message"]["tool_calls"].as_array_mut().expect("tool calls");
    let mut second_call = calls[0].clone();
    second_call["id"] = json!("c2");
    second_call["function"]["arguments"] = serde_json::Value::String(json!({"command": second}).to_string());
    calls.push(second_call);
    body.to_string()
}

#[test]
fn run_against_fake_server_saves_trajectory_and_hides_key() {
    let project = temp_dir("run");
    let home = fixture_harness(&project);
    let secret = "sk-cli-secret-key";
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body("env", "call-1")),
        Reply::ok(chat_tool_call_body("printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nfinished sk-cli-secret-key\\n'", "call-2")),
    ]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", secret),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let trajectory_path = project.join("out").join("traj.json");
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "run", "--task", "hello", "--task-id", "TASK-9", "--output", trajectory_path.to_str().unwrap()],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let run_stdout = stdout_of(&output);
    assert!(run_stdout.contains("Submitted"), "stdout: {run_stdout}");
    assert!(run_stdout.contains("submission: finished <redacted>"), "stdout: {run_stdout}");
    assert!(!run_stdout.contains(secret), "stdout omits the key: {run_stdout}");

    let trajectory_text = std::fs::read_to_string(&trajectory_path).expect("trajectory at --output");
    assert!(!trajectory_text.contains(secret), "trajectory must not hold the key");
    assert!(!trajectory_text.contains("RIG_API_KEY"), "child env output must not expose RIG_API_KEY: {trajectory_text}");
    assert!(!trajectory_text.contains("RIG_API_KEY_FILE"));
    let trajectory: serde_json::Value = serde_json::from_str(&trajectory_text).expect("trajectory json");
    assert_eq!(trajectory["trajectory_format"], "rig-1.2");
    assert_eq!(trajectory["info"]["exit_status"], "Submitted");
    assert_eq!(trajectory["info"]["model"]["api_key"], "<redacted>");
    let messages = trajectory["messages"].as_array().unwrap();
    assert!(messages.iter().any(|m| m["role"] == "tool" && m["content"].as_str().unwrap_or("").contains("PATH=")), "the env command ran");

    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].authorization.as_deref(), Some("Bearer sk-cli-secret-key"));
}

#[test]
fn run_without_model_fails_naming_the_variable() {
    let project = temp_dir("missing-model");
    let home = fixture_harness(&project);
    let output = rig(
        &project,
        &[("RIG_HOME", home.to_str().unwrap())],
        &["--cwd", project.to_str().unwrap(), "run", "--task", "hello"],
        None,
    );
    assert_eq!(code_of(&output), 1);
    assert!(stderr_of(&output).contains("RIG_MODEL"), "stderr: {}", stderr_of(&output));
}

#[test]
fn role_run_writes_result_json_and_copy() {
    let project = temp_dir("role");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(
        "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nrole done sk-role-secret\\n'",
        "call-1",
    ))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-role-secret"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    write_file(&project.join("brief.txt"), "Do the implementer work.\n");
    let copy = project.join("copy.json");
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd",
            project.to_str().unwrap(),
            "role",
            "implementer",
            "--brief",
            "brief.txt",
            "--task-id",
            "TASK-9",
            "--out",
            copy.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));

    let runs: Vec<PathBuf> = std::fs::read_dir(project.join(".rig").join("runs"))
        .expect("runs dir")
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(runs.len(), 1, "one run directory");
    let result_path = runs[0].join("result.json");
    let result_text = std::fs::read_to_string(&result_path).expect("result.json in the run dir");
    let report: serde_json::Value = serde_json::from_str(&result_text).expect("result json");
    assert_eq!(report["role"], "implementer");
    assert_eq!(report["exit_status"], "Submitted");
    assert_eq!(report["submission"], "role done <redacted>");
    let role_stdout = stdout_of(&output);
    assert!(!role_stdout.contains("sk-role-secret"), "stdout: {role_stdout}");
    assert!(report["steps"].as_u64().unwrap_or(0) >= 1);
    assert!(report["cost_usd"].is_number());
    let trajectory = report["trajectory"].as_str().expect("trajectory path");
    assert!(Path::new(trajectory).exists(), "trajectory path {trajectory} exists");
    assert_eq!(std::fs::read_to_string(&copy).expect("copy"), result_text, "--out holds the same report");
    assert!(!result_text.contains("sk-role-secret"));

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let system = requests[0].body["messages"][0]["content"].as_str().unwrap_or("");
    assert!(system.contains("Rig contract"), "contract is in the system message: {system}");
    assert!(system.contains("You are the implementer"), "role body follows the contract");
    assert!(system.contains(home.to_str().unwrap()), "RIG_HOME resolved in the role body");
    let user = requests[0].body["messages"][1]["content"].as_str().unwrap_or("");
    assert!(user.contains("TASK-9"), "task id rendered: {user}");
    assert!(user.contains("Do the implementer work"), "brief rendered: {user}");
    assert!(user.contains("Role: implementer"));
}

#[test]
fn role_name_traversal_and_missing_role_are_rejected() {
    let project = temp_dir("role-bad");
    let home = fixture_harness(&project);
    write_file(&project.join("brief.txt"), "brief\n");
    let output = rig(
        &project,
        &[("RIG_HOME", home.to_str().unwrap()), ("RIG_MODEL", "m"), ("RIG_API_BASE", "http://127.0.0.1:9/v1"), ("RIG_API_KEY", "k")],
        &["--cwd", project.to_str().unwrap(), "role", "../escape", "--brief", "brief.txt"],
        None,
    );
    assert_ne!(code_of(&output), 0);
    assert!(stderr_of(&output).to_lowercase().contains("role name"), "stderr: {}", stderr_of(&output));

    let output = rig(
        &project,
        &[("RIG_HOME", home.to_str().unwrap()), ("RIG_MODEL", "m"), ("RIG_API_BASE", "http://127.0.0.1:9/v1"), ("RIG_API_KEY", "k")],
        &["--cwd", project.to_str().unwrap(), "role", "ghost", "--brief", "brief.txt"],
        None,
    );
    assert_ne!(code_of(&output), 0);
    let err = stderr_of(&output);
    assert!(err.contains("ghost.md") || err.contains("agents"), "missing role names the path: {err}");
}

#[test]
fn workflow_commands_mark_next_graph_plan_and_ledger() {
    let project = temp_dir("workflow");
    write_task(&project, "TASK-1", VALID_TASK_PLAN);

    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "check-plan", "TASK-1"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));

    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "mark", "plan", "--task", "TASK-1"], None);
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert!(stdout_of(&output).contains("\"phase\":\"plan\"") || stdout_of(&output).contains("\"phase\": \"plan\""));
    let ledger = project.join(".rig").join("ledger.jsonl");
    assert_eq!(std::fs::read_to_string(&ledger).unwrap().lines().count(), 1);

    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1", "--json"], None);
    assert_eq!(code_of(&output), 0);
    let payload: serde_json::Value = serde_json::from_str(stdout_of(&output).trim()).expect("next json");
    assert_eq!(payload["step"], 2);
    assert_eq!(payload["phase"], "plan-review");

    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "mark", "proceed", "--task", "TASK-1"], None);
    assert_eq!(code_of(&output), 2, "unknown legacy phase exits 2");
    assert!(stderr_of(&output).contains("unknown phase 'proceed'"), "stderr: {}", stderr_of(&output));
    assert!(!stderr_of(&output).contains("allowed next"), "stderr: {}", stderr_of(&output));
    assert_eq!(std::fs::read_to_string(&ledger).unwrap().lines().count(), 1, "rejected mark did not append");

    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "mark", "plan-review", "--task", "TASK-1"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "mark", "build", "--task", "TASK-1"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));

    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "graph", "--task", "TASK-1", "--json"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    let graph: serde_json::Value = serde_json::from_str(stdout_of(&output).trim()).expect("graph json");
    assert_eq!(graph["task"], "TASK-1");
    assert_eq!(graph["nodes"].as_array().expect("nodes").len(), 6, "six current phase nodes");
    assert!(graph["mermaid"].as_str().unwrap_or("").contains("plan"));
    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "graph", "--task", "TASK-1"], None);
    assert_eq!(code_of(&output), 0);
    assert!(stdout_of(&output).contains("plan-review"));

    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "ledger", "check"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));

    let bad_plan = VALID_TASK_PLAN.replace("Done when: `cargo test` passes.", "");
    write_task(&project, "TASK-2", &bad_plan);
    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "check-plan", "TASK-2"], None);
    assert_eq!(code_of(&output), 1);
    assert!(stderr_of(&output).to_lowercase().contains("done when"), "stderr: {}", stderr_of(&output));

    std::fs::OpenOptions::new().append(true).open(&ledger).unwrap().write_all(b"junk line\n").unwrap();
    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "ledger", "check"], None);
    assert_eq!(code_of(&output), 1, "malformed ledger line fails check");
}

#[test]
fn legacy_phase_marks_and_legacy_skips_are_rejected() {
    let project = temp_dir("legacy-reject");
    write_task(&project, "TASK-1", VALID_TASK_PLAN);
    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "mark", "plan", "--task", "TASK-1"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    let ledger = project.join(".rig").join("ledger.jsonl");

    for legacy in ["proceed", "invariants", "dispatch", "handoff"] {
        let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "mark", legacy, "--task", "TASK-1"], None);
        assert_eq!(code_of(&output), 2, "{legacy}: {}", stderr_of(&output));
        let err = stderr_of(&output);
        assert!(err.contains(&format!("unknown phase '{legacy}'")), "{legacy}: {err}");
        assert!(
            err.contains("use one of: plan, plan-review, build, review, verify, commit, stop"),
            "{legacy}: {err}"
        );
        assert!(!err.contains("allowed next"), "{legacy}: {err}");
    }
    assert_eq!(
        std::fs::read_to_string(&ledger).unwrap().lines().count(),
        1,
        "no legacy phase mark appended"
    );

    for raw in ["invariants", "dispatch", "invariants,dispatch"] {
        let output = rig(
            &project,
            &[],
            &[
                "--cwd", project.to_str().unwrap(),
                "mark", "build", "--task", "TASK-1",
                "--skip", raw, "--note", "legacy skip",
            ],
            None,
        );
        assert_eq!(code_of(&output), 2, "{raw}: {}", stderr_of(&output));
        assert!(
            stderr_of(&output).contains("skip only plan-review, review"),
            "{raw}: {}",
            stderr_of(&output)
        );
    }
    assert_eq!(
        std::fs::read_to_string(&ledger).unwrap().lines().count(),
        1,
        "no legacy skip mark appended"
    );
}

#[test]
fn legacy_ledger_resumes_at_build_or_commit() {
    let cases: Vec<(&str, &str, u32, &str, &str)> = vec![
        ("proceed", "build", 3, "verify", "allowed next: build"),
        ("invariants", "build", 3, "review", "allowed next: build"),
        ("dispatch", "build", 3, "verify", "allowed next: build"),
        ("handoff", "commit", 6, "build", "allowed next: commit"),
    ];
    for (tail, target, step, wrong, needle) in cases {
        let project = temp_dir(&format!("legacy-{tail}"));
        write_task(&project, "TASK-1", VALID_TASK_PLAN);
        let ledger = project.join(".rig").join("ledger.jsonl");
        std::fs::create_dir_all(ledger.parent().unwrap()).unwrap();
        let original = format!(
            "{{\"schema\":1,\"event\":\"mark\",\"ts\":\"2026-01-01T00:00:00Z\",\"phase\":\"plan\",\"task\":\"TASK-1\"}}\n{{\"schema\":1,\"event\":\"mark\",\"ts\":\"2026-01-02T00:00:00Z\",\"phase\":\"{tail}\",\"task\":\"TASK-1\"}}\n"
        );
        std::fs::write(&ledger, &original).unwrap();

        let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1", "--json"], None);
        assert_eq!(code_of(&output), 0, "{tail}: {}", stderr_of(&output));
        let payload: serde_json::Value = serde_json::from_str(stdout_of(&output).trim()).expect("next json");
        assert_eq!(payload["phase"], target, "{tail} next phase");
        assert_eq!(payload["step"], step, "{tail} next step");

        let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "mark", wrong, "--task", "TASK-1"], None);
        assert_eq!(code_of(&output), 2, "{tail}: {}", stderr_of(&output));
        assert!(stderr_of(&output).contains(needle), "{tail}: {}", stderr_of(&output));
        assert_eq!(
            std::fs::read_to_string(&ledger).unwrap(),
            original,
            "{tail}: refused mark appended"
        );

        let output = rig(
            &project,
            &[],
            &[
                "--cwd", project.to_str().unwrap(),
                "mark", target, "--task", "TASK-1",
                "--skip", "review", "--note", "n",
            ],
            None,
        );
        assert_eq!(code_of(&output), 2, "{tail}: {}", stderr_of(&output));
        assert!(
            stderr_of(&output).contains("takes no --skip"),
            "{tail}: {}",
            stderr_of(&output)
        );
        assert!(stderr_of(&output).contains(needle), "{tail}: {}", stderr_of(&output));
        assert_eq!(
            std::fs::read_to_string(&ledger).unwrap(),
            original,
            "{tail}: skip-bearing resume mark appended"
        );

        let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "mark", target, "--task", "TASK-1"], None);
        assert_eq!(code_of(&output), 0, "{tail}: {}", stderr_of(&output));
        let bytes = std::fs::read(&ledger).unwrap();
        assert!(bytes.starts_with(original.as_bytes()), "{tail}: original byte prefix changed");
        assert_eq!(
            std::fs::read_to_string(&ledger).unwrap().lines().count(),
            3,
            "{tail}: one line appended"
        );
    }
}

#[test]
fn ledger_problems_fail_check_and_block_read_consumers() {
    let project = temp_dir("ledger-problems");
    write_task(&project, "TASK-1", VALID_TASK_PLAN);
    let ledger = project.join(".rig").join("ledger.jsonl");
    std::fs::create_dir_all(ledger.parent().unwrap()).unwrap();
    let bad = "{\"schema\":1,\"event\":\"mark\",\"ts\":\"2026-01-01T00:00:00Z\",\"phase\":\"review\",\"task\":\"TASK-1\",\"skipped\":[\"dispatch\",\"invariants\"]}\n";
    std::fs::write(&ledger, bad).unwrap();

    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "ledger", "check"], None);
    assert_eq!(code_of(&output), 1, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert!(
        stderr_of(&output).contains("skipped must list phases in chain order: invariants,dispatch"),
        "stderr: {}",
        stderr_of(&output)
    );

    for args in [
        vec!["mark", "plan", "--task", "TASK-1"],
        vec!["next", "--task", "TASK-1"],
        vec!["graph", "--task", "TASK-1"],
    ] {
        let mut full = vec!["--cwd", project.to_str().unwrap()];
        full.extend(args.iter().copied());
        let output = rig(&project, &[], &full, None);
        assert_eq!(code_of(&output), 2, "{args:?}: {}", stderr_of(&output));
        assert_eq!(
            std::fs::read_to_string(&ledger).unwrap(),
            bad,
            "{args:?}: ledger bytes changed"
        );
    }
}

#[test]
fn observe_commands_and_info() {
    let project = temp_dir("observe");
    let home = fixture_harness(&project);
    std::fs::create_dir_all(project.join("observations")).unwrap();
    write_file(&project.join("src").join("sample.rs"), "pub fn sample() {}\n");
    let envs = [("RIG_HOME", home.to_str().unwrap())];

    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "observe", "new", "--kind", "gap", "--title", "CLI gap", "--target", "skill:foo"],
        Some("Body from stdin.\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let created = stdout_of(&output).trim().to_string();
    assert!(created.starts_with("observations/"), "prints the relative path: {created}");
    assert!(project.join(&created).is_file());

    let output = rig(&project, &envs, &["--cwd", project.to_str().unwrap(), "observe", "list", "--open"], None);
    assert_eq!(code_of(&output), 0);
    assert!(stdout_of(&output).contains("CLI gap"), "stdout: {}", stdout_of(&output));
    let output = rig(&project, &envs, &["--cwd", project.to_str().unwrap(), "observe", "brief"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    assert!(stdout_of(&output).contains("1 open"), "stdout: {}", stdout_of(&output));
    let output = rig(&project, &envs, &["--cwd", project.to_str().unwrap(), "observe", "check"], None);
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));

    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "observe", "new", "--kind", "gap", "--title", "Bad target", "--target", "skill:../x"],
        Some("Body.\n"),
    );
    assert_ne!(code_of(&output), 0);
    assert!(stderr_of(&output).to_lowercase().contains("lowercase"), "stderr: {}", stderr_of(&output));

    let output = rig(&project, &envs, &["--cwd", project.to_str().unwrap(), "info"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    let info = stdout_of(&output);
    assert!(info.contains(home.to_str().unwrap()), "info names the harness home: {info}");
    assert!(info.contains(".rig/ledger.jsonl"), "info names the ledger path: {info}");
}

#[test]
fn next_plan_gate_rejects_bad_plan_and_prints_next_text() {
    let project = temp_dir("next-gate");
    let bad_plan = VALID_TASK_PLAN.replace("Done when: `cargo test` passes.", "");
    write_task(&project, "TASK-2", &bad_plan);
    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-2"], None);
    assert_eq!(code_of(&output), 1, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let err = stderr_of(&output);
    assert!(err.contains("plan gate fails"), "stderr: {err}");
    assert!(err.to_lowercase().contains("done when"), "stderr: {err}");

    write_task(&project, "TASK-3", VALID_TASK_PLAN);
    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "mark", "plan", "--task", "TASK-3"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-3"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    let text = stdout_of(&output);
    assert!(text.contains("TASK-3: next step 2 Review the plan"), "stdout: {text}");
    assert!(text.contains("record: rig mark plan-review --task TASK-3"), "stdout: {text}");
}

#[test]
fn role_reads_brief_from_stdin_and_missing_brief_names_the_path() {
    let project = temp_dir("role-stdin");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(
        "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nplain done\\n'",
        "call-1",
    ))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-stdin-secret"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "role", "plain", "--brief", "-"],
        Some("Work from stdin.\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(stdout.contains("role: plain"), "stdout: {stdout}");
    assert!(stdout.contains("Submitted"), "stdout: {stdout}");
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let user = requests[0].body["messages"][1]["content"].as_str().unwrap_or("");
    assert!(user.contains("Work from stdin."), "brief from stdin is rendered: {user}");

    let output = rig(
        &project,
        &[("RIG_HOME", home.to_str().unwrap())],
        &["--cwd", project.to_str().unwrap(), "role", "plain", "--brief", "missing-brief.txt"],
        None,
    );
    assert_ne!(code_of(&output), 0);
    assert!(stderr_of(&output).contains("missing-brief.txt"), "stderr: {}", stderr_of(&output));
}

#[test]
fn info_reports_model_configured_without_printing_the_key() {
    let project = temp_dir("info-model");
    let home = fixture_harness(&project);
    let output = rig(
        &project,
        &[("RIG_HOME", home.to_str().unwrap()), ("RIG_MODEL", "test-model"), ("RIG_API_KEY", "sk-info-secret")],
        &["--cwd", project.to_str().unwrap(), "info"],
        None,
    );
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    let info = stdout_of(&output);
    assert!(info.contains("model: configured"), "stdout: {info}");
    assert!(!info.contains("sk-info-secret"), "stdout: {info}");
}


#[test]
fn role_wiring_model_turns_model_flag_and_output() {
    let project = temp_dir("role-wiring");
    let home = fixture_harness(&project);
    write_file(
        &home.join("agents").join("max-two.md"),
        "---\nversion: 1\ndescription: Two-turn role\nmax_turns: 2\n---\nYou are max two.\n",
    );
    write_file(&project.join("brief.txt"), "Do the work.\n");
    let submit_command = "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\ndone\\n'";

    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(submit_command, "call-1"))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-role-wiring"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "role", "model-pinned", "--brief", "brief.txt"],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert_eq!(server.requests()[0].body["model"], "pinned-model");

    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(submit_command, "call-1"))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-role-wiring"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd", project.to_str().unwrap(),
            "role", "model-pinned", "--model", "flag-model", "--brief", "brief.txt",
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert_eq!(server.requests()[0].body["model"], "flag-model");

    let max_two_result = project.join("max-two-result.json");
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body("echo 1", "call-1")),
        Reply::ok(chat_tool_call_body("echo 2", "call-2")),
        Reply::ok(chat_tool_call_body("echo 3", "call-3")),
    ]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-role-wiring"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd", project.to_str().unwrap(),
            "role", "max-two", "--brief", "brief.txt", "--out", max_two_result.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code_of(&output), 1, "LimitsExceeded role exits 1: stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert_eq!(server.requests().len(), 2, "max_turns 2 caps model calls");
    let report: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&max_two_result).expect("max-two result"),
    )
    .expect("result json");
    assert_eq!(report["role"], "max-two");
    assert_eq!(report["exit_status"], "LimitsExceeded");
    assert_eq!(report["steps"], 2);
    let trajectory_path = report["trajectory"].as_str().expect("trajectory path");
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(trajectory_path).expect("trajectory"),
    )
    .expect("trajectory json");
    assert_eq!(trajectory["info"]["exit_status"], "LimitsExceeded");
    assert_eq!(
        trajectory["messages"].as_array().unwrap().last().unwrap()["extra"]["exit_status"],
        "LimitsExceeded"
    );

    let one_result = project.join("one-result.json");
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body("echo 1", "call-1")),
        Reply::ok(chat_tool_call_body("echo 2", "call-2")),
    ]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-role-wiring"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd", project.to_str().unwrap(),
            "role", "implementer", "--max-turns", "1", "--brief", "brief.txt",
            "--out", one_result.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code_of(&output), 1, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert_eq!(server.requests().len(), 1, "--max-turns 1 overrides role front matter");
    let report: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&one_result).expect("one-turn result"),
    )
    .expect("result json");
    assert_eq!(report["exit_status"], "LimitsExceeded");
    assert_eq!(report["steps"], 1);
    let trajectory_path = report["trajectory"].as_str().expect("trajectory path");
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(trajectory_path).expect("trajectory"),
    )
    .expect("trajectory json");
    assert_eq!(
        trajectory["messages"].as_array().unwrap().last().unwrap()["extra"]["exit_status"],
        "LimitsExceeded"
    );

    let custom_trajectory = project.join("custom").join("trajectory.json");
    let plain_out = project.join("plain-result.json");
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(submit_command, "call-1"))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-role-wiring"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd", project.to_str().unwrap(),
            "role", "plain", "--brief", "brief.txt", "--out", plain_out.to_str().unwrap(),
            "--output", custom_trajectory.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let report_text = std::fs::read_to_string(&plain_out).expect("plain result");
    let report: serde_json::Value = serde_json::from_str(&report_text).expect("result json");
    assert_eq!(report["trajectory"], custom_trajectory.to_str().unwrap());
    let custom: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&custom_trajectory).expect("custom trajectory"),
    )
    .expect("custom trajectory json");
    assert_eq!(custom["trajectory_format"], "rig-1.2");
    let plain_run = std::fs::read_dir(project.join(".rig").join("runs"))
        .expect("runs dir")
        .map(|entry| entry.unwrap().path())
        .find(|path| path.file_name().unwrap().to_string_lossy().contains("-plain-"))
        .expect("plain run directory");
    assert_eq!(
        std::fs::read_to_string(plain_run.join("result.json")).expect("run dir result"),
        report_text,
        "run dir result matches --out copy"
    );
}

#[test]
fn api_key_file_overrides_conflicting_env_key() {
    let project = temp_dir("api-key-file");
    let home = fixture_harness(&project);
    write_file(&project.join("key.txt"), "sk-file-key\n");
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(
        "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\ndone\\n'",
        "call-1",
    ))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-env-key"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd", project.to_str().unwrap(),
            "run", "--task", "hello", "--task-id", "TASK-9",
            "--api-key-file", project.join("key.txt").to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].authorization.as_deref(), Some("Bearer sk-file-key"));
    let stdout = stdout_of(&output);
    assert!(!stdout.contains("sk-file-key"), "stdout: {stdout}");
    assert!(!stdout.contains("sk-env-key"), "stdout: {stdout}");
    let runs: Vec<PathBuf> = std::fs::read_dir(project.join(".rig").join("runs"))
        .expect("runs dir")
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(runs.len(), 1);
    let trajectory_text = std::fs::read_to_string(runs[0].join("trajectory.json")).expect("trajectory");
    assert!(!trajectory_text.contains("sk-file-key"));
    assert!(!trajectory_text.contains("sk-env-key"));
}

#[test]
fn observe_archive_resolve_and_brief_exit_codes() {
    let project = temp_dir("observe-archive");
    let home = fixture_harness(&project);
    std::fs::create_dir_all(project.join("observations")).unwrap();
    write_file(&project.join("src").join("sample.rs"), "pub fn sample() {}\n");
    write_file(&project.join("body.txt"), "Body from file.\n");
    let envs = [("RIG_HOME", home.to_str().unwrap())];

    let output = rig(
        &project,
        &envs,
        &[
            "--cwd", project.to_str().unwrap(),
            "observe", "new", "--kind", "gap", "--title", "Local note",
            "--target", "skill:foo", "--local", "--body-file", "body.txt",
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let local_rel = stdout_of(&output).trim().to_string();
    assert!(local_rel.starts_with("observations/local/"), "local path: {local_rel}");
    let local_text = std::fs::read_to_string(project.join(&local_rel)).expect("local observation");
    assert!(local_text.contains("Body from file."));

    let output = rig(
        &project,
        &envs,
        &[
            "--cwd", project.to_str().unwrap(),
            "observe", "new", "--kind", "gap", "--title", "Tracked note",
            "--target", "agent:implementer",
        ],
        Some("Tracked body.\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let tracked_rel = stdout_of(&output).trim().to_string();
    assert!(tracked_rel.starts_with("observations/") && !tracked_rel.starts_with("observations/local/"));
    assert!(project.join(&tracked_rel).is_file());

    let output = rig(&project, &envs, &["--cwd", project.to_str().unwrap(), "observe", "list", "--target", "skill:foo"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    assert!(stdout_of(&output).contains("Local note"), "stdout: {}", stdout_of(&output));
    assert!(!stdout_of(&output).contains("Tracked note"), "stdout: {}", stdout_of(&output));
    let output = rig(&project, &envs, &["--cwd", project.to_str().unwrap(), "observe", "list", "--target", "agent:implementer"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    assert!(stdout_of(&output).contains("Tracked note"), "stdout: {}", stdout_of(&output));
    assert!(!stdout_of(&output).contains("Local note"), "stdout: {}", stdout_of(&output));

    let output = rig(&project, &envs, &["--cwd", project.to_str().unwrap(), "observe", "brief"], None);
    assert_eq!(code_of(&output), 0, "clean brief exits 0: stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert!(stdout_of(&output).contains("2 open"), "stdout: {}", stdout_of(&output));
    assert!(stderr_of(&output).is_empty(), "clean brief stderr: {}", stderr_of(&output));

    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "observe", "resolve", "tracked-note", "--status", "done", "--note", "fixed", "--archive"],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let archived = stdout_of(&output).trim().to_string();
    assert!(archived.starts_with("observations/archive/"), "archived path: {archived}");
    assert!(project.join(&archived).is_file(), "archived file exists: {archived}");
    assert!(!project.join(&tracked_rel).exists(), "original archived file moved");

    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "observe", "resolve", "local-note", "--status", "done", "--note", "fixed", "--archive"],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let archived_local = stdout_of(&output).trim().to_string();
    assert!(archived_local.starts_with("observations/local/archive/"), "archived local path: {archived_local}");
    assert!(project.join(&archived_local).is_file(), "archived local file exists: {archived_local}");
    assert!(!project.join(&local_rel).exists(), "original local file moved");

    write_file(
        &project.join("observations").join("20260101T000000Z-bad-status.md"),
        "+++\nversion = 1\ntitle = \"Bad status\"\ndate = 2026-01-01\ntargets = [\"skill:foo\"]\nkind = \"gap\"\nstatus = \"bogus\"\n+++\n\nBody.\n",
    );
    let output = rig(&project, &envs, &["--cwd", project.to_str().unwrap(), "observe", "brief"], None);
    assert_eq!(code_of(&output), 1, "invalid status exits 1: stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let err = stderr_of(&output);
    assert!(err.contains("bad-status.md"), "stderr names the path: {err}");
    assert!(err.contains("bogus"), "stderr names the bad status: {err}");
    assert!(stdout_of(&output).contains("1 unreadable"), "stdout: {}", stdout_of(&output));

    std::fs::remove_file(project.join("observations").join("20260101T000000Z-bad-status.md")).unwrap();
    write_file(&project.join("observations").join("20260102T000000Z-broken.md"), "not an observation header\n");
    let output = rig(&project, &envs, &["--cwd", project.to_str().unwrap(), "observe", "brief"], None);
    assert_eq!(code_of(&output), 2, "broken scan exits 2: stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert!(stderr_of(&output).contains("broken.md"), "stderr names the path: {}", stderr_of(&output));
    let output = rig(&project, &envs, &["--cwd", project.to_str().unwrap(), "observe", "list"], None);
    assert_eq!(code_of(&output), 2, "list with no readable files exits 2: stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert!(stderr_of(&output).contains("broken.md"), "stderr names the path: {}", stderr_of(&output));
    assert!(stdout_of(&output).is_empty(), "no rows printed for broken files: {}", stdout_of(&output));
}

#[test]
fn next_plan_gate_at_step_two_names_the_plan_problem() {
    let project = temp_dir("next-gate-step2");
    let bad_plan = VALID_TASK_PLAN.replace("Done when: `cargo test` passes.", "");
    write_task(&project, "TASK-4", &bad_plan);
    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "mark", "plan", "--task", "TASK-4"], None);
    assert_eq!(code_of(&output), 0, "stderr: {}", stderr_of(&output));
    let output = rig(&project, &[], &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-4"], None);
    assert_eq!(code_of(&output), 1, "plan gate at step 2 exits 1: stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let err = stderr_of(&output);
    assert!(err.contains("plan gate fails"), "stderr: {err}");
    assert!(err.to_lowercase().contains("done when"), "stderr: {err}");
}

#[test]
fn role_model_error_redacts_echoed_key_in_result_and_trajectory() {
    let project = temp_dir("role-model-error");
    let home = fixture_harness(&project);
    let secret = "sk-role-model-error";
    let server = FakeServer::start(vec![Reply::status(
        401,
        json!({"error": {"message": format!("bad key {secret}")}}).to_string(),
    )]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", secret),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    write_file(&project.join("brief.txt"), "Work.\n");
    let copy = project.join("result.json");
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd", project.to_str().unwrap(),
            "role", "plain", "--brief", "brief.txt", "--out", copy.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code_of(&output), 1, "ModelError role exits 1: stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert!(stdout_of(&output).contains("exit: ModelError"), "stdout: {}", stdout_of(&output));
    assert!(!stdout_of(&output).contains(secret), "stdout: {}", stdout_of(&output));
    assert!(!stderr_of(&output).contains(secret), "stderr: {}", stderr_of(&output));
    let result_text = std::fs::read_to_string(&copy).expect("result copy");
    assert!(!result_text.contains(secret), "result must not hold the key: {result_text}");
    let report: serde_json::Value = serde_json::from_str(&result_text).expect("result json");
    assert_eq!(report["exit_status"], "ModelError");
    let trajectory_path = report["trajectory"].as_str().expect("trajectory path");
    let trajectory_text = std::fs::read_to_string(trajectory_path).expect("trajectory");
    assert!(!trajectory_text.contains(secret), "trajectory must not hold the key");
    assert!(trajectory_text.contains("<redacted>"));
    let trajectory: serde_json::Value = serde_json::from_str(&trajectory_text).expect("trajectory json");
    let last = trajectory["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(last["extra"]["exit_status"], "ModelError");
    let content = last["content"].as_str().unwrap_or("");
    assert!(content.contains("401"), "exit content: {content}");
    assert!(content.contains("bad key"), "exit content: {content}");
    assert!(content.contains("<redacted>"), "exit content: {content}");
}


#[test]
fn run_exposes_four_tools_and_spawns_foreground_and_background_subagents() {
    let project = temp_dir("subagent-cli");
    let home = fixture_harness(&project);
    let secret = "sk-cli-subagent-secret";
    let parent_calls = std::sync::Arc::new(std::sync::Mutex::new(0usize));
    let handler_calls = parent_calls.clone();
    let server = FakeServer::start_handler(move |request| {
        let tools = request.body["tools"].as_array().cloned().unwrap_or_default();
        if tools.len() == 1 {
            let command = "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nchild done\\n'";
            return Reply::ok(chat_tool_call_body(command, "child-call"));
        }
        let mut count = handler_calls.lock().unwrap();
        *count += 1;
        let body = match *count {
            1 => json!({
                "id": "chatcmpl-parent-1",
                "object": "chat.completion",
                "model": "test-model",
                "choices": [{
                    "index": 0,
                    "finish_reason": "tool_calls",
                    "message": {
                        "role": "assistant",
                        "content": null,
                        "tool_calls": [
                            {
                                "id": "p1",
                                "type": "function",
                                "function": {
                                    "name": "Agent",
                                    "arguments": json!({
                                        "prompt": "foreground work",
                                        "description": "fg work",
                                        "subagent_type": "implementer",
                                        "run_in_background": false
                                    }).to_string()
                                }
                            },
                            {
                                "id": "p2",
                                "type": "function",
                                "function": {
                                    "name": "Agent",
                                    "arguments": json!({
                                        "prompt": "background work",
                                        "description": "bg work",
                                        "subagent_type": "implementer",
                                        "name": "worker",
                                        "run_in_background": true
                                    }).to_string()
                                }
                            }
                        ]
                    }
                }],
                "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}
            }).to_string(),
            2 => json!({
                "id": "chatcmpl-parent-2",
                "object": "chat.completion",
                "model": "test-model",
                "choices": [{
                    "index": 0,
                    "finish_reason": "tool_calls",
                    "message": {
                        "role": "assistant",
                        "content": null,
                        "tool_calls": [{
                            "id": "p3",
                            "type": "function",
                            "function": {
                                "name": "get_subagent_result",
                                "arguments": json!({"agent_id": "worker", "wait": true}).to_string()
                            }
                        }]
                    }
                }],
                "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}
            }).to_string(),
            _ => chat_tool_call_body(
                "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nparent done\\n'",
                "p4",
            ),
        };
        Reply::ok(body)
    });
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", secret),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let trajectory_path = project.join("out").join("traj.json");
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd", project.to_str().unwrap(),
            "run", "--task", "delegate", "--task-id", "TASK-9",
            "--output", trajectory_path.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(stdout.contains("Submitted"), "stdout: {stdout}");
    assert!(stdout.contains("parent done"), "stdout: {stdout}");
    assert!(!stdout.contains(secret), "stdout omits the key: {stdout}");

    let requests = server.requests();
    assert_eq!(requests.len(), 5, "two child calls plus three parent calls");
    let parent_tools: Vec<&str> = requests[0].body["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(parent_tools, vec!["bash", "Agent", "get_subagent_result", "steer_subagent"]);
    let child_requests: Vec<&RequestRecord> = requests
        .iter()
        .filter(|request| request.body["tools"].as_array().map(|tools| tools.len() == 1).unwrap_or(false))
        .collect();
    assert_eq!(child_requests.len(), 2, "both children ran with bash only");
    assert_eq!(child_requests[0].body["tools"][0]["function"]["name"], "bash");

    let trajectory_text = std::fs::read_to_string(&trajectory_path).expect("trajectory");
    assert!(!trajectory_text.contains(secret), "trajectory omits the key");
    let trajectory: serde_json::Value = serde_json::from_str(&trajectory_text).expect("trajectory json");
    assert_eq!(trajectory["trajectory_format"], "rig-1.2");
    assert_eq!(trajectory["info"]["stats"]["subagent_calls"], 2);
    assert!(trajectory["info"]["stats"]["subagent_steps"].as_u64().unwrap_or(0) >= 2);
    let run_dir = std::fs::read_dir(project.join(".rig").join("runs"))
        .expect("runs dir")
        .map(|entry| entry.unwrap().path())
        .find(|path| path.is_dir())
        .expect("run directory");
    let subagents_dir = run_dir.join("subagents");
    let mut ids: Vec<String> = std::fs::read_dir(&subagents_dir)
        .expect("subagents dir")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    ids.sort();
    assert_eq!(ids, vec!["implementer-1".to_string(), "implementer-2".to_string()]);
    for id in &ids {
        let dir = subagents_dir.join(id);
        assert!(dir.join("trajectory.json").is_file(), "{id} trajectory exists");
        let result_text = std::fs::read_to_string(dir.join("result.json")).expect("result.json");
        assert!(!result_text.contains(secret), "result redacts the key");
        let result: serde_json::Value = serde_json::from_str(&result_text).expect("result json");
        assert_eq!(result["exit_status"], "Submitted");
        assert_eq!(result["role"], "implementer");
        assert!(result["trajectory"].is_string());
    }
    let fg_result: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(subagents_dir.join("implementer-1").join("result.json")).expect("fg result"),
    )
    .expect("json");
    assert_eq!(fg_result["submission"], "child done");
    let bg_result: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(subagents_dir.join("implementer-2").join("result.json")).expect("bg result"),
    )
    .expect("json");
    assert_eq!(bg_result["name"], "worker");
    assert_eq!(bg_result["submission"], "child done");
}

#[test]
fn role_without_allowed_subagents_advertises_bash_only_and_delegator_advertises_four() {
    let project = temp_dir("subagent-role-tools");
    let home = fixture_harness(&project);
    write_file(&project.join("brief.txt"), "Do the work.\n");
    let submit_command = "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\ndone\\n'";

    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(submit_command, "call-1"))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-role-tools"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "role", "implementer", "--brief", "brief.txt"],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let tools = requests[0].body["tools"].as_array().expect("tools");
    assert_eq!(tools.len(), 1, "implementer has no allowed_subagents");
    assert_eq!(tools[0]["function"]["name"], "bash");

    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(submit_command, "call-1"))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-role-tools"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "role", "delegator", "--brief", "brief.txt"],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let names: Vec<&str> = requests[0].body["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["bash", "Agent", "get_subagent_result", "steer_subagent"]);
}

#[test]
fn role_allowlist_rejection_is_a_tool_observation() {
    let project = temp_dir("subagent-allowlist");
    let home = fixture_harness(&project);
    write_file(
        &home.join("agents").join("limited.md"),
        "---\nversion: 1\ndescription: Limited delegator\nallowed_subagents: plain\n---\nYou are limited.\n",
    );
    write_file(&project.join("brief.txt"), "Delegate.\n");
    let server = FakeServer::start(vec![
        Reply::ok(json!({
            "id": "chatcmpl-1",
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
                        "function": {
                            "name": "Agent",
                            "arguments": json!({
                                "prompt": "work",
                                "description": "work",
                                "subagent_type": "implementer",
                                "run_in_background": false
                            }).to_string()
                        }
                    }]
                }
            }],
            "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}
        }).to_string()),
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\ndone\\n'",
            "c2",
        )),
    ]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-allowlist"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let trajectory_path = project.join("out").join("traj.json");
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd", project.to_str().unwrap(),
            "role", "limited", "--brief", "brief.txt",
            "--output", trajectory_path.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&trajectory_path).expect("trajectory"),
    )
    .expect("json");
    let tool = trajectory["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "tool")
        .expect("tool observation");
    let content: serde_json::Value = serde_json::from_str(tool["content"].as_str().unwrap()).expect("json");
    assert_eq!(content["status"], "error");
    assert!(content["message"].as_str().unwrap().contains("not allowed"), "content: {content}");
    let subagents_dir = trajectory_path.parent().unwrap().join("subagents");
    assert!(!subagents_dir.exists() || std::fs::read_dir(&subagents_dir).unwrap().count() == 0, "rejected spawn creates no child directory");
}

#[test]
fn chat_runs_two_turns_and_keeps_history() {
    let project = temp_dir("chat-two-turns");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nfirst answer\\n'",
            "c1",
        )),
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nsecond answer\\n'",
            "c2",
        )),
    ]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-chat"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "chat"],
        Some("first question\nsecond question\n/exit\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let chat_stdout = stdout_of(&output);
    assert!(chat_stdout.contains("first answer"), "stdout: {chat_stdout}");
    assert!(chat_stdout.contains("second answer"), "stdout: {chat_stdout}");
    assert_eq!(chat_stdout.matches("steps: 1").count(), 2, "per-turn steps: {chat_stdout}");
    assert!(chat_stdout.contains("trajectory:"), "trajectory path printed: {chat_stdout}");
    let requests = server.requests();
    assert_eq!(requests.len(), 2, "two turns make two model requests");
    let first_session = requests[0].header("CommandCode-Session-Id").expect("session header");
    assert!(!first_session.is_empty(), "session header is generated");
    let second_session = requests[1].header("CommandCode-Session-Id").expect("session header");
    assert_eq!(first_session, second_session, "one session id across turns");
    let second_messages = requests[1].body["messages"].as_array().expect("messages");
    let serialized = serde_json::to_string(second_messages).expect("serialize");
    assert!(serialized.contains("first question"), "second request carries the first turn: {serialized}");
    assert!(serialized.contains("first answer"), "second request carries the first submission: {serialized}");
    assert!(serialized.contains("second question"), "second request carries the new turn: {serialized}");
}

#[test]
fn chat_clear_resets_the_conversation() {
    let project = temp_dir("chat-clear");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nfirst answer\\n'",
            "c1",
        )),
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nsecond answer\\n'",
            "c2",
        )),
    ]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-chat"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "chat"],
        Some("first question\n/clear\nsecond question\n/exit\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let requests = server.requests();
    assert_eq!(requests.len(), 2, "two turns make two model requests");
    let before_clear = requests[0].header("CommandCode-Session-Id").expect("session header before clear");
    let after_clear = requests[1].header("CommandCode-Session-Id").expect("session header after clear");
    assert_ne!(before_clear, after_clear, "/clear rotates the session id");
    let mut run_dirs: Vec<PathBuf> = std::fs::read_dir(project.join(".rig").join("runs"))
        .expect("runs dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    run_dirs.sort();
    let run_dir = run_dirs.pop().expect("run dir");
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(run_dir.join("trajectory.json")).expect("trajectory"),
    )
    .expect("json");
    assert_eq!(trajectory["info"]["model"]["session_id"], after_clear);
    let second_messages = requests[1].body["messages"].as_array().expect("messages");
    let serialized = serde_json::to_string(second_messages).expect("serialize");
    assert!(!serialized.contains("first question"), "cleared history is gone: {serialized}");
    assert!(serialized.contains("second question"), "new turn is present: {serialized}");
}

#[test]
fn chat_help_lists_commands() {
    let project = temp_dir("chat-help");
    let home = fixture_harness(&project);
    let envs = [
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", "http://127.0.0.1:9/v1"),
        ("RIG_API_KEY", "k"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "chat"],
        Some("/help\n/exit\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let help_stdout = stdout_of(&output);
    for command in ["/help", "/clear", "/exit", "/quit"] {
        assert!(help_stdout.contains(command), "help lists {command}: {help_stdout}");
    }
}

#[test]
fn bare_rig_with_piped_stdin_runs_one_task() {
    let project = temp_dir("bare-piped");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(
        "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\npiped answer\\n'",
        "c1",
    ))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-bare"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap()],
        Some("do the piped task\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let bare_stdout = stdout_of(&output);
    assert!(bare_stdout.contains("Submitted"), "stdout: {bare_stdout}");
    assert!(bare_stdout.contains("piped answer"), "stdout: {bare_stdout}");
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let serialized = serde_json::to_string(&requests[0].body["messages"]).expect("serialize");
    assert!(serialized.contains("do the piped task"), "task text reaches the model: {serialized}");
}

#[test]
fn bare_rig_with_empty_piped_stdin_names_rig_run_task() {
    let project = temp_dir("bare-empty");
    let home = fixture_harness(&project);
    let envs = [("RIG_HOME", home.to_str().unwrap())];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap()],
        Some(""),
    );
    assert_ne!(code_of(&output), 0, "empty stdin fails");
    let stderr = stderr_of(&output);
    assert!(stderr.contains("rig run --task"), "stderr names the alternative: {stderr}");
}

#[test]
fn help_lists_chat_and_existing_subcommands() {
    let project = temp_dir("help");
    let output = rig(&project, &[], &["--help"], None);
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let help_stdout = stdout_of(&output);
    for command in ["run", "role", "chat", "mark", "next", "graph", "check-plan", "ledger", "observe", "info"] {
        assert!(help_stdout.contains(command), "help lists {command}: {help_stdout}");
    }
}

#[test]
fn run_prints_cache_hit_and_trajectory_stats() {
    let project = temp_dir("run-cache");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body_with_usage(
        "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\ndone\\n'",
        "c1",
        100,
        10,
        80,
    ))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-run-cache"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
        ("RIG_REASONING_EFFORT", "max"),
        ("RIG_INPUT_COST_PER_MTOK", "1"),
        ("RIG_OUTPUT_COST_PER_MTOK", "2"),
        ("RIG_CACHE_READ_COST_PER_MTOK", "0.25"),
    ];
    let trajectory_path = project.join("out").join("traj.json");
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd",
            project.to_str().unwrap(),
            "run",
            "--task",
            "hello",
            "--task-id",
            "TASK-9",
            "--output",
            trajectory_path.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let run_stdout = stdout_of(&output);
    assert!(run_stdout.contains("cache_hit: 80.0% (80/100 prompt tokens)"), "stdout: {run_stdout}");
    assert!(run_stdout.contains("cost_usd: 0.000060"), "stdout: {run_stdout}");
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let session = requests[0].header("CommandCode-Session-Id").expect("session header");
    assert!(!session.is_empty());
    assert_eq!(requests[0].body["reasoning_effort"], "max");
    let trajectory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&trajectory_path).expect("trajectory"),
    )
    .expect("json");
    assert_eq!(trajectory["info"]["stats"]["prompt_tokens"], 100);
    assert_eq!(trajectory["info"]["stats"]["completion_tokens"], 10);
    assert_eq!(trajectory["info"]["stats"]["cached_tokens"], 80);
    assert_eq!(trajectory["info"]["model"]["session_id"], session);
    assert_eq!(trajectory["info"]["agent"]["config"]["limits"]["reasoning_effort"], "max");
    assert_eq!(
        trajectory["info"]["agent"]["config"]["limits"]["cache_read_cost_per_mtok"].as_f64(),
        Some(0.25)
    );
}

#[test]
fn role_prints_cache_hit_and_result_has_token_fields() {
    let project = temp_dir("role-cache");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body_with_usage(
        "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nrole done\\n'",
        "c1",
        100,
        10,
        80,
    ))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-role-cache"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    write_file(&project.join("brief.txt"), "Do the work.\n");
    let output = rig(
        &project,
        &envs,
        &[
            "--cwd",
            project.to_str().unwrap(),
            "role",
            "implementer",
            "--brief",
            "brief.txt",
            "--task-id",
            "TASK-9",
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    assert!(stdout_of(&output).contains("cache_hit: 80.0% (80/100 prompt tokens)"), "stdout: {}", stdout_of(&output));
    let runs: Vec<PathBuf> = std::fs::read_dir(project.join(".rig").join("runs"))
        .expect("runs dir")
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(runs.len(), 1);
    let report: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(runs[0].join("result.json")).expect("result.json"),
    )
    .expect("json");
    assert_eq!(report["prompt_tokens"], 100);
    assert_eq!(report["cached_tokens"], 80);
}

#[test]
fn chat_invalid_utf8_warns_and_keeps_the_session_open() {
    let project = temp_dir("chat-invalid-utf8");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nfirst answer\\n'",
            "c1",
        )),
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nsecond answer\\n'",
            "c2",
        )),
    ]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-chat-invalid"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig_bytes(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "chat"],
        b"first question\n\xff\n/exit\n",
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let chat_stdout = stdout_of(&output);
    assert!(chat_stdout.contains("first answer"), "stdout: {chat_stdout}");
    assert!(chat_stdout.contains("second answer"), "session kept running after invalid bytes: {chat_stdout}");
    let chat_stderr = stderr_of(&output);
    assert!(
        chat_stderr.contains("rig: input contained invalid UTF-8 at byte 0 (0xff); invalid bytes replaced"),
        "stderr: {chat_stderr}"
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 2, "the lossy line runs as the second turn");
    let second_messages = serde_json::to_string(&requests[1].body["messages"]).expect("serialize");
    assert!(second_messages.contains("first question"), "history is kept: {second_messages}");
    assert!(second_messages.contains('\u{fffd}'), "lossy replacement reaches the model: {second_messages}");
}

#[test]
fn run_omits_cache_hit_when_prompt_tokens_are_zero() {
    let project = temp_dir("run-zero-prompt");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body_with_usage(
        "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nzero\\n'",
        "c1",
        0,
        1,
        0,
    ))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-zero"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "run", "--task", "hello"],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let run_stdout = stdout_of(&output);
    assert!(run_stdout.contains("cost_usd:"), "stdout: {run_stdout}");
    assert!(!run_stdout.contains("cache_hit:"), "zero prompt tokens omit the cache line: {run_stdout}");
}

#[test]
fn run_prints_one_decimal_cache_percentage() {
    let project = temp_dir("run-cache-decimal");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body_with_usage(
        "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nthird\\n'",
        "c1",
        3,
        1,
        1,
    ))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-decimal"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "run", "--task", "hello"],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let run_stdout = stdout_of(&output);
    assert!(
        run_stdout.contains("cache_hit: 33.3% (1/3 prompt tokens)"),
        "stdout: {run_stdout}"
    );
}

#[test]
fn chat_corrupted_slash_command_warns_and_keeps_the_session_open() {
    let project = temp_dir("chat-corrupt-slash");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body("echo should-not-run", "c1"))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-corrupt-slash"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig_bytes(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "chat"],
        b"/ex\xffit\n/quit\n",
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let chat_stdout = stdout_of(&output);
    assert!(chat_stdout.contains("unknown command"), "stdout: {chat_stdout}");
    let chat_stderr = stderr_of(&output);
    assert!(
        chat_stderr.contains("rig: input contained invalid UTF-8 at byte 3 (0xff); invalid bytes replaced"),
        "stderr: {chat_stderr}"
    );
    assert_eq!(server.requests().len(), 0, "the corrupted command never reaches the model");
}

#[test]
fn chat_stdin_read_error_still_fails_naming_cannot_read_stdin() {
    let project = temp_dir("chat-read-error");
    let home = fixture_harness(&project);
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", "http://127.0.0.1:9/v1"),
        ("RIG_API_KEY", "sk-read-error"),
        ("RIG_HOME", home.to_str().unwrap()),
    ];
    let mut command = rig_command(&project, &envs, &["--cwd", project.to_str().unwrap(), "chat"]);
    command
        .stdin(Stdio::from(std::fs::File::open(&project).expect("open project directory")))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = command.output().expect("rig output");
    assert_eq!(code_of(&output), 1, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let stderr = stderr_of(&output);
    assert!(stderr.contains("cannot read stdin"), "stderr: {stderr}");
}

#[test]
fn chat_prints_live_transcript_without_ansi_when_piped() {
    let project = temp_dir("chat-transcript");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(
        "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nfirst answer\\n'",
        "c1",
    ))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-chat-transcript"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "chat"],
        Some("first question\n/exit\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let chat_stdout = stdout_of(&output);
    assert!(chat_stdout.contains("rig (step 1, $"), "step header: {chat_stdout}");
    assert!(
        chat_stdout.contains("$ printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT"),
        "command line: {chat_stdout}"
    );
    assert!(chat_stdout.contains("Observation:"), "observation header: {chat_stdout}");
    assert!(
        chat_stdout.contains("OUTPUT\nfirst answer"),
        "observation body with a real newline, not the command echo or submission line: {chat_stdout:?}"
    );
    let tagged = "<command>\nprintf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\nfirst answer\\n'\n</command>\n<output>\nCOMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nfirst answer\n</output>\n<returncode>0</returncode>\n";
    assert!(chat_stdout.contains(tagged), "tagged source, multiline output, and return code: {chat_stdout:?}");
    let rules = chat_stdout.lines().filter(|line| *line == "-".repeat(80)).count();
    assert_eq!(rules, 2, "separate step and run-info rules at the piped fallback width: {chat_stdout:?}");
    assert!(chat_stdout.contains("Run info:\nexit: Submitted"), "separated run-info block: {chat_stdout:?}");
    assert!(!chat_stdout.contains('\u{1b}'), "piped output carries no escape byte: {chat_stdout:?}");
    assert!(chat_stdout.contains("exit: Submitted"), "stats block kept: {chat_stdout}");
    assert!(chat_stdout.contains("steps: 1"), "stats block kept: {chat_stdout}");
    assert!(chat_stdout.contains("cost_usd:"), "stats block kept: {chat_stdout}");
    assert!(chat_stdout.contains("trajectory:"), "stats block kept: {chat_stdout}");
}

#[test]
fn chat_transcript_sanitizes_escape_bytes_from_command_output() {
    let project = temp_dir("chat-transcript-sanitize");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body("printf '\u{1b}[2Jb\\n'", "c1")),
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\ndone\\n'",
            "c2",
        )),
    ]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-chat-sanitize"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "chat"],
        Some("q\n/exit\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let chat_stdout = stdout_of(&output);
    let observation = chat_stdout.find("Observation:").expect("observation header");
    assert!(
        chat_stdout[observation..].contains("^[[2Jb"),
        "escape rendered as a visible marker in the observation body, past the command echo: {chat_stdout:?}"
    );
    assert!(
        chat_stdout[observation..].contains("<command>\nprintf '^[[2Jb\\n'\n</command>"),
        "source command is sanitized inside its tag: {chat_stdout:?}"
    );
    assert!(
        chat_stdout[observation..].contains("<output>\n^[[2Jb\n</output>"),
        "output body is sanitized inside its tag: {chat_stdout:?}"
    );
    assert!(!chat_stdout.contains('\u{1b}'), "no raw escape byte reaches the terminal: {chat_stdout:?}");
}

#[test]
fn chat_transcript_shows_returncode_for_zero_and_nonzero() {
    let project = temp_dir("chat-transcript-returncode");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![
        Reply::ok(chat_tool_call_body("exit 3", "c1")),
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\ndone\\n'",
            "c2",
        )),
    ]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-chat-exit-code"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "chat"],
        Some("q\n/exit\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let chat_stdout = stdout_of(&output);
    assert!(
        chat_stdout.contains("<command>\nexit 3\n</command>\n<output>\n</output>\n<returncode>3</returncode>\n"),
        "nonzero return code with empty output: {chat_stdout}"
    );
    assert!(chat_stdout.contains("<returncode>0</returncode>"), "zero return code shown: {chat_stdout}");
    assert_eq!(chat_stdout.matches("<returncode>").count(), 2, "one return code per bash result: {chat_stdout}");
    assert!(!chat_stdout.contains("[exit code:"), "old exit note is replaced: {chat_stdout}");
}

#[test]
fn chat_transcript_tags_each_action_with_its_own_output() {
    let project = temp_dir("chat-transcript-multi-action");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![
        Reply::ok(chat_two_bash_tool_calls_body("printf 'first\\n'; exit 3", "true")),
        Reply::ok(chat_tool_call_body(
            "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\ndone\\n'",
            "c3",
        )),
    ]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-chat-multi-action"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "chat"],
        Some("q\n/exit\n"),
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let chat_stdout = stdout_of(&output);
    let first_block = "<command>\nprintf 'first\\n'; exit 3\n</command>\n<output>\nfirst\n</output>\n<returncode>3</returncode>\n";
    let second_block = "<command>\ntrue\n</command>\n<output>\n</output>\n<returncode>0</returncode>\n";
    let first_at = chat_stdout.find(first_block).unwrap_or_else(|| panic!("first action block: {chat_stdout:?}"));
    let second_at = chat_stdout.find(second_block).unwrap_or_else(|| panic!("second action block: {chat_stdout:?}"));
    assert!(first_at < second_at, "actions and outputs stay in order: {chat_stdout:?}");
}

#[test]
fn run_one_shot_prints_no_transcript() {
    let project = temp_dir("run-no-transcript");
    let home = fixture_harness(&project);
    let server = FakeServer::start(vec![Reply::ok(chat_tool_call_body(
        "printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\\ndone\\n'",
        "c1",
    ))]);
    let api_base = server.url();
    let envs = [
        ("RIG_MODEL", "test-model"),
        ("RIG_API_BASE", api_base.as_str()),
        ("RIG_API_KEY", "sk-run-no-transcript"),
        ("RIG_HOME", home.to_str().unwrap()),
        ("RIG_RETRY_BASE_MS", "1"),
    ];
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "run", "--task", "say hi"],
        None,
    );
    assert_eq!(code_of(&output), 0, "stdout: {}\nstderr: {}", stdout_of(&output), stderr_of(&output));
    let run_stdout = stdout_of(&output);
    assert!(run_stdout.contains("exit: Submitted"), "one-shot keeps its output: {run_stdout}");
    assert!(!run_stdout.contains("rig (step"), "one-shot prints no transcript: {run_stdout}");
    assert!(!run_stdout.contains("Observation:"), "one-shot prints no transcript: {run_stdout}");
    assert!(!run_stdout.contains("<command>"), "one-shot prints no command tags: {run_stdout}");
    assert!(!run_stdout.contains("<output>"), "one-shot prints no output tags: {run_stdout}");
}

const EXPECTED_SCOPE: &str = "07f8f295dea4398a3a4488ce62c9554df83bc7478107811cae14d0584f066d73";

fn lock_scoped_fixture(project: &Path) -> PathBuf {
    let task = write_scoped_task(project);
    let output = rig(
        project,
        &[],
        &["--cwd", project.to_str().unwrap(), "mark", "plan", "--task", "TASK-1"],
        None,
    );
    assert_eq!(code_of(&output), 0, "plan mark: {}", stderr_of(&output));
    let output = rig(
        project,
        &[],
        &[
            "--cwd", project.to_str().unwrap(),
            "mark", "plan-review", "--task", "TASK-1", "--status", "ok", "--lock-scope",
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "lock mark: {}\n{}", stdout_of(&output), stderr_of(&output));
    task
}

#[test]
fn scope_lock_cli_rejects_plan_gate_failure_without_append() {
    let project = temp_dir("scope-lock-plan-gate");
    let task = write_scoped_task(&project);
    std::fs::write(
        &task,
        SCOPED_TASK.replace("Done when: `cargo test` passes.\n", ""),
    )
    .unwrap();
    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "mark", "plan", "--task", "TASK-1"],
        None,
    );
    assert_eq!(code_of(&output), 0, "plan mark: {}", stderr_of(&output));
    let ledger = project.join(".rig").join("ledger.jsonl");
    let before = std::fs::read(&ledger).unwrap();

    let output = rig(
        &project,
        &[],
        &[
            "--cwd", project.to_str().unwrap(),
            "mark", "plan-review", "--task", "TASK-1", "--status", "ok", "--lock-scope",
        ],
        None,
    );
    assert_eq!(code_of(&output), 2, "lock with invalid plan: {}", stderr_of(&output));
    let stderr = stderr_of(&output);
    assert!(stderr.contains("plan gate fails"), "{stderr}");
    assert!(stderr.contains("Done when:"), "{stderr}");
    assert_eq!(std::fs::read(&ledger).unwrap(), before, "failed lock appended nothing");
}

#[test]
fn scope_lock_next_sorts_marks_before_drift_checks() {
    let project = temp_dir("scope-lock-order");
    let task = write_scoped_task(&project);
    std::fs::write(
        &task,
        SCOPED_TASK.replace("First criterion.", "Changed criterion."),
    )
    .unwrap();
    let ledger = project.join(".rig").join("ledger.jsonl");
    std::fs::create_dir_all(ledger.parent().unwrap()).unwrap();
    let plan = json!({"schema":1,"event":"mark","ts":"2026-01-01T00:00:00Z","phase":"plan","task":"TASK-1"});
    let lock = json!({"schema":2,"event":"mark","ts":"2026-01-02T00:00:00Z","phase":"plan-review","task":"TASK-1","scope":EXPECTED_SCOPE,"status":"ok"});
    let build = json!({"schema":2,"event":"mark","ts":"2026-01-04T00:00:00Z","phase":"build","task":"TASK-1","scope":EXPECTED_SCOPE});
    let early_terminal = json!({"schema":2,"event":"mark","ts":"2026-01-03T00:00:00Z","phase":"stop","task":"TASK-1","scope":EXPECTED_SCOPE,"terminal":true,"note":"terminal"});
    let records = vec![plan.clone(), lock.clone(), build, early_terminal];
    let original = records
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>();
    std::fs::write(&ledger, &original).unwrap();

    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1", "--json"],
        None,
    );
    assert_eq!(code_of(&output), 2, "file-order terminal stop hid drift: {}", stderr_of(&output));
    assert!(stderr_of(&output).contains("scope lock mismatch"), "{}", stderr_of(&output));
    assert_eq!(std::fs::read_to_string(&ledger).unwrap(), original, "drift rejection appended nothing");

    let late_terminal = json!({"schema":2,"event":"mark","ts":"2026-01-04T00:00:00Z","phase":"stop","task":"TASK-1","scope":EXPECTED_SCOPE,"terminal":true,"note":"terminal"});
    let early_build = json!({"schema":2,"event":"mark","ts":"2026-01-03T00:00:00Z","phase":"build","task":"TASK-1","scope":EXPECTED_SCOPE});
    let records = vec![plan, lock, late_terminal, early_build];
    let original = records
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>();
    std::fs::write(&ledger, &original).unwrap();

    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1", "--json"],
        None,
    );
    assert_eq!(code_of(&output), 0, "timestamp-latest terminal stop: {}", stderr_of(&output));
    let payload: serde_json::Value = serde_json::from_str(stdout_of(&output).trim()).expect("terminal next json");
    assert_eq!(payload["terminal"], true);
    assert!(payload["reason"].as_str().unwrap_or("").contains("terminal stop"));
    assert_eq!(std::fs::read_to_string(&ledger).unwrap(), original, "terminal next appended nothing");
}

#[test]
fn scope_lock_cli_round_trip_and_drift() {
    let project = temp_dir("scope-lock");
    let task = lock_scoped_fixture(&project);
    let ledger = project.join(".rig").join("ledger.jsonl");
    let records: Vec<serde_json::Value> = std::fs::read_to_string(&ledger)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("ledger json"))
        .collect();
    assert_eq!(records.len(), 2);
    assert_eq!(records[1]["schema"], 2);
    assert_eq!(records[1]["scope"], EXPECTED_SCOPE);

    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1", "--json"],
        None,
    );
    assert_eq!(code_of(&output), 0, "locked next: {}", stderr_of(&output));
    let payload: serde_json::Value = serde_json::from_str(stdout_of(&output).trim()).expect("next json");
    assert_eq!(payload["phase"], "build");

    let changed = std::fs::read_to_string(&task)
        .unwrap()
        .replace("First criterion.", "Changed criterion.");
    std::fs::write(&task, changed).unwrap();
    let before = std::fs::read(&ledger).unwrap();
    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1"],
        None,
    );
    assert_eq!(code_of(&output), 2, "drift next: {}", stderr_of(&output));
    assert!(stderr_of(&output).contains("scope lock mismatch"), "{}", stderr_of(&output));
    assert_eq!(std::fs::read(&ledger).unwrap(), before, "drift appended nothing");

    for phase in ["build", "stop"] {
        let output = rig(
            &project,
            &[],
            &["--cwd", project.to_str().unwrap(), "mark", phase, "--task", "TASK-1"],
            None,
        );
        assert_eq!(code_of(&output), 2, "drifted {phase} mark: {}", stderr_of(&output));
        assert!(stderr_of(&output).contains("scope lock mismatch"), "{}", stderr_of(&output));
        assert_eq!(std::fs::read(&ledger).unwrap(), before, "drifted {phase} appended nothing");
    }

    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "mark", "stop", "--task", "TASK-1", "--terminal"],
        None,
    );
    assert_eq!(code_of(&output), 0, "terminal stop despite drift: {}", stderr_of(&output));
    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1", "--json"],
        None,
    );
    assert_eq!(code_of(&output), 0, "terminal next: {}", stderr_of(&output));
    let payload: serde_json::Value = serde_json::from_str(stdout_of(&output).trim()).expect("terminal json");
    assert_eq!(payload["terminal"], true);
    assert!(payload["reason"].as_str().unwrap_or("").contains("terminal stop"));
}

#[test]
fn scoped_cli_build_fail_cap_and_explicit_resume() {
    let project = temp_dir("scope-resume");
    lock_scoped_fixture(&project);
    let ledger = project.join(".rig").join("ledger.jsonl");

    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "mark", "build", "--task", "TASK-1", "--status", "fail"],
        None,
    );
    assert_eq!(code_of(&output), 0, "locked build fail: {}", stderr_of(&output));
    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1", "--json"],
        None,
    );
    assert_eq!(code_of(&output), 0, "failed next: {}", stderr_of(&output));
    let payload: serde_json::Value = serde_json::from_str(stdout_of(&output).trim()).expect("failed json");
    assert_eq!(payload["phase"], "build");
    assert_eq!(payload["failed"], true);
    assert_eq!(payload["scoped"], true);
    assert_eq!(payload["corrections"], 1);
    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1"],
        None,
    );
    assert_eq!(code_of(&output), 0, "failed next text: {}", stderr_of(&output));
    assert!(stdout_of(&output).contains("global corrections 1/2 used"), "{}", stdout_of(&output));
    assert!(
        stdout_of(&output).contains("record: rig mark build --task TASK-1"),
        "{}",
        stdout_of(&output)
    );

    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "mark", "stop", "--task", "TASK-1", "--note", "pause"],
        None,
    );
    assert_eq!(code_of(&output), 0, "generic stop: {}", stderr_of(&output));
    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1", "--json"],
        None,
    );
    let payload: serde_json::Value = serde_json::from_str(stdout_of(&output).trim()).expect("stop json");
    assert_eq!(payload["resume"], "build");

    let output = rig(
        &project,
        &[],
        &[
            "--cwd", project.to_str().unwrap(),
            "mark", "review", "--task", "TASK-1", "--resume", "--note", "Owner resume: fixture",
        ],
        None,
    );
    assert_eq!(code_of(&output), 2, "wrong resume phase: {}", stderr_of(&output));
    let output = rig(
        &project,
        &[],
        &[
            "--cwd", project.to_str().unwrap(),
            "mark", "build", "--task", "TASK-1", "--resume", "--note", "Owner resume: fixture",
        ],
        None,
    );
    assert_eq!(code_of(&output), 0, "explicit resume: {}", stderr_of(&output));
    assert!(stdout_of(&output).contains("\"resume\":true"));

    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "mark", "review", "--task", "TASK-1", "--status", "fail"],
        None,
    );
    assert_eq!(code_of(&output), 0, "second fail: {}", stderr_of(&output));
    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "next", "--task", "TASK-1"],
        None,
    );
    assert!(stdout_of(&output).contains("global correction budget exhausted (2/2)"), "{}", stdout_of(&output));
    let before = std::fs::read(&ledger).unwrap();
    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "mark", "build", "--task", "TASK-1"],
        None,
    );
    assert_eq!(code_of(&output), 2, "third mark rejected: {}", stderr_of(&output));
    assert_eq!(std::fs::read(&ledger).unwrap(), before, "cap rejection appended nothing");
}

#[test]
fn check_plan_cli_validates_budget_and_focused_sensitive_files() {
    let project = temp_dir("budget-gate");
    let home = fixture_harness(&project);
    let envs = [("RIG_HOME", home.to_str().unwrap())];

    let excessive = SCOPED_TASK
        .replace("mode=standard", "mode=focused")
        .replace("children=4", "children=99");
    write_task_text(&project, "TASK-2", &excessive);
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "check-plan", "TASK-2"],
        None,
    );
    assert_eq!(code_of(&output), 1, "excessive children: {}", stderr_of(&output));
    assert!(stderr_of(&output).contains("children"), "{}", stderr_of(&output));

    let sensitive = SCOPED_TASK
        .replace("mode=standard", "mode=focused")
        .replace("src/a.rs", "src/cli.rs");
    write_task_text(&project, "TASK-3", &sensitive);
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "check-plan", "TASK-3"],
        None,
    );
    assert_eq!(code_of(&output), 1, "focused sensitive file: {}", stderr_of(&output));
    assert!(stderr_of(&output).contains("src/cli.rs"), "{}", stderr_of(&output));

    let standard_sensitive = SCOPED_TASK.replace("src/a.rs", "src/cli.rs");
    write_task_text(&project, "TASK-4", &standard_sensitive);
    let output = rig(
        &project,
        &[],
        &["--cwd", project.to_str().unwrap(), "check-plan", "TASK-4"],
        None,
    );
    assert_eq!(code_of(&output), 0, "standard mode keeps legacy files: {}", stderr_of(&output));

    let wrong_host = SCOPED_TASK.replace("Host: rig", "Host: vibe");
    write_task_text(&project, "TASK-5", &wrong_host);
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "check-plan", "TASK-5"],
        None,
    );
    assert_eq!(code_of(&output), 1, "wrong host: {}", stderr_of(&output));
    assert!(stderr_of(&output).contains("Host"), "{}", stderr_of(&output));
}

#[test]
fn focused_cli_path_matching_boundaries_and_sensitive_load_fail_closed() {
    let project = temp_dir("focused-paths");
    let home = fixture_harness(&project);
    let envs = [("RIG_HOME", home.to_str().unwrap())];
    let focused_upper = SCOPED_TASK
        .replace("mode=standard", "mode=focused")
        .replacen("turns=20, minutes=30", "turns=40, minutes=30", 1);
    write_task_text(&project, "TASK-10", &focused_upper);
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "check-plan", "TASK-10"],
        None,
    );
    assert_eq!(
        code_of(&output),
        0,
        "focused upper boundaries: {}\n{}",
        stdout_of(&output),
        stderr_of(&output)
    );

    for (index, alias) in [
        "src/cli.rs",
        "./src/cli.rs",
        "src//cli.rs",
        "src/../src/cli.rs",
        "src/cli.rs/",
        "harness/agents",
        "harness/agents/role.md",
    ]
    .iter()
    .enumerate()
    {
        let id = format!("TASK-{}", 20 + index);
        let text = SCOPED_TASK
            .replace("mode=standard", "mode=focused")
            .replace("src/a.rs", alias);
        write_task_text(&project, &id, &text);
        let output = rig(
            &project,
            &envs,
            &["--cwd", project.to_str().unwrap(), "check-plan", &id],
            None,
        );
        assert_eq!(code_of(&output), 1, "sensitive alias {alias}: {}", stderr_of(&output));
        assert!(
            stderr_of(&output).contains("focused mode refuses sensitive file"),
            "sensitive alias {alias}: {}",
            stderr_of(&output)
        );
    }
    for (index, alias) in ["/src/cli.rs", "../src/cli.rs", "src/../../cli.rs"]
        .iter()
        .enumerate()
    {
        let id = format!("TASK-{}", 30 + index);
        let text = SCOPED_TASK
            .replace("mode=standard", "mode=focused")
            .replace("src/a.rs", alias);
        write_task_text(&project, &id, &text);
        let output = rig(
            &project,
            &envs,
            &["--cwd", project.to_str().unwrap(), "check-plan", &id],
            None,
        );
        assert_eq!(code_of(&output), 1, "invalid path {alias}: {}", stderr_of(&output));
        assert!(
            stderr_of(&output).contains("focused mode refuses invalid file"),
            "invalid path {alias}: {}",
            stderr_of(&output)
        );
    }

    std::fs::write(home.join("HARNESS.md"), "---\nversion: 1\n---\n# No sensitive list\n")
        .expect("break sensitive list");
    write_task_text(&project, "TASK-40", &focused_upper);
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "check-plan", "TASK-40"],
        None,
    );
    assert_eq!(code_of(&output), 1, "missing list fails closed: {}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("missing ## Sensitive paths"),
        "{}",
        stderr_of(&output)
    );

    let standard = focused_upper.replace("mode=focused", "mode=standard");
    write_task_text(&project, "TASK-41", &standard);
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "check-plan", "TASK-41"],
        None,
    );
    assert_eq!(code_of(&output), 0, "standard does not load list: {}", stderr_of(&output));

    let legacy = VALID_TASK_PLAN
        .replace("src/a.rs", "/src/cli.rs")
        .replace("src/b.rs", "../src/cli.rs");
    write_task(&project, "TASK-42", &legacy);
    let output = rig(
        &project,
        &envs,
        &["--cwd", project.to_str().unwrap(), "check-plan", "TASK-42"],
        None,
    );
    assert_eq!(
        code_of(&output),
        0,
        "plan without Host/Budget does not load list: {}",
        stderr_of(&output)
    );
}
