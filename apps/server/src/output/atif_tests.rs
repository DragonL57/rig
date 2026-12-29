use contracts::chat::{Spend, ToolCall, Usage};
use contracts::tool::{ToolError, ToolOutput};
use serde_json::{Value, json};

use super::Atif;
use crate::output::{Start, Summary};

fn read_json(path: &std::path::Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn usage(input: u64, cached: u64, output: u64, cost: f64) -> Usage {
    Usage {
        model: "org/model".into(),
        input_tokens: input,
        cached_tokens: cached,
        written_tokens: 0,
        output_tokens: output,
        cost,
        millis: 200,
        ..Usage::default()
    }
}

fn start(atif: &Atif, goal: &str) {
    atif.started(&Start {
        goal,
        session: "sess-1",
        model: "org/model",
        workspace: "/work",
    });
}

#[test]
fn writes_atif_v1_6_with_reasoning_tools_and_metrics() {
    let dir = std::env::temp_dir().join(format!("rig-atif-main-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("logs/trajectory.json");
    let atif = Atif::new(path.clone());

    start(&atif, "fix the bug");
    atif.thought("", "let me check tests first");
    atif.turn("", &usage(100, 40, 25, 0.001));
    let bash = ToolCall {
        id: "c1".into(),
        name: "bash".into(),
        arguments: json!({"command": "cargo test"}),
    };
    atif.call("", &bash);
    atif.result(
        "",
        &bash,
        &Ok(ToolOutput {
            seen: vec![],
            report: "test failed".into(),
            shown: String::new(),
        }),
    );
    let patch = ToolCall {
        id: "c2".into(),
        name: "apply_patch".into(),
        arguments: json!("*** Begin Patch\n*** End Patch"),
    };
    atif.call("", &patch);
    atif.result("", &patch, &Err(ToolError::Failed("bad patch".into())));
    atif.turn("", &usage(120, 80, 15, 0.0012));
    atif.completed(&Summary {
        status: "done",
        code: 0,
        answer: "Fixed the bug.",
        shown: false,
        data: None,
        error: None,
        agent: &Spend::default(),
        millis: 1_000,
        session: "sess-1",
    });

    let doc = read_json(&path);
    assert_eq!(doc["schema_version"], "ATIF-v1.6");
    assert_eq!(doc["session_id"], "sess-1");
    assert_eq!(doc["agent"]["name"], "rig");
    assert_eq!(doc["agent"]["model_name"], "org/model");
    let steps = doc["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0]["source"], "user");
    assert_eq!(steps[1]["reasoning_content"], "let me check tests first");
    assert_eq!(
        steps[1]["tool_calls"][1]["arguments"],
        json!({"input": "*** Begin Patch\n*** End Patch"})
    );
    assert_eq!(
        steps[1]["observation"]["results"][1]["extra"]["is_error"],
        true
    );
    assert_eq!(steps[2]["message"], "Fixed the bug.");
    assert_eq!(doc["final_metrics"]["total_prompt_tokens"], 220);
    assert_eq!(doc["final_metrics"]["total_cached_tokens"], 120);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn records_subagent_trajectories_and_compaction() {
    let dir = std::env::temp_dir().join(format!("rig-atif-sub-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("trajectory.json");
    let atif = Atif::new(path.clone());

    start(&atif, "audit repo");
    atif.thought("helper", "reading files");
    atif.turn("helper", &usage(50, 10, 12, 0.0005));
    atif.said("helper", "found the root cause");
    atif.fitted("", "2 outputs");

    let doc = read_json(&path);
    let steps = doc["steps"].as_array().unwrap();
    // An elision of the model's context, never a gap in the record: the marker a reviewer
    // reads as "the steps before were not recorded" is not written.
    assert_eq!(steps[1]["source"], "system");
    let message = steps[1]["message"].as_str().unwrap();
    assert!(!message.contains("[COMPACTED HISTORY]"), "{message}");
    assert_eq!(
        steps[1]["extra"]["context_management"]["type"],
        "compaction"
    );
    let subs = doc["subagent_trajectories"].as_array().unwrap();
    assert_eq!(subs.len(), 1);
    assert_eq!(subs[0]["trajectory_id"], "sess-1/helper");
    assert_eq!(subs[0]["steps"][0]["reasoning_content"], "reading files");
    assert_eq!(subs[0]["steps"][0]["message"], "found the root cause");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn agents_writing_at_once_leave_one_whole_trajectory_and_no_temporary_file() {
    let dir = std::env::temp_dir().join(format!("rig-atif-threads-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("trajectory.json");
    let atif = Atif::new(path.clone());
    start(&atif, "split the work");
    std::thread::scope(|scope| {
        for agent in ["a", "b", "c", "d"] {
            let atif = &atif;
            std::thread::Builder::new()
                .name(format!("atif-{agent}"))
                .spawn_scoped(scope, move || {
                    for turn in 0..50 {
                        atif.turn(agent, &usage(10, 0, 1, 0.0));
                        atif.said(agent, &format!("turn {turn}"));
                    }
                })
                .unwrap();
        }
    });
    let doc = read_json(&path);
    let agents = doc["subagent_trajectories"].as_array().unwrap();
    assert_eq!(agents.len(), 4);
    assert!(
        agents
            .iter()
            .all(|agent| agent["steps"].as_array().unwrap().len() == 50)
    );
    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["trajectory.json"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn records_what_the_model_was_given_and_told_how_each_reply_ended_and_how_the_run_did() {
    let dir = std::env::temp_dir().join(format!("rig-atif-whole-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("trajectory.json");
    let atif = Atif::new(path.clone());
    start(&atif, "build it");
    let bash = contracts::tool::ToolSpec {
        name: "bash".into(),
        description: "Run a command.".into(),
        input: contracts::tool::Input::Json(json!({"type": "object"})),
    };
    atif.offered(
        "",
        "You are rig.",
        "Workspace: /app",
        std::slice::from_ref(&bash),
    );
    // A later task of the session, and an agent, change nothing of it.
    atif.offered("", "other", "", &[]);
    atif.offered("helper", "other", "", &[]);
    let mut first = usage(100, 0, 40, 0.0);
    first.reasoning_tokens = Some(30);
    first.provider = "DeepInfra".into();
    atif.turn("", &first);
    atif.ended("", contracts::chat::Ending::Whole);
    let call = ToolCall {
        id: "c1".into(),
        name: "bash".into(),
        arguments: json!({"command": "make", "run_in_background": true}),
    };
    atif.call("", &call);
    atif.told("", "<job_ended>make exited 0</job_ended>");
    atif.turn("", &usage(150, 100, 5, 0.0));
    atif.ended("", contracts::chat::Ending::Cut);
    atif.completed(&Summary {
        status: "error",
        code: 3,
        answer: "",
        shown: false,
        data: None,
        error: Some("the model could not be reached"),
        agent: &Spend::default(),
        millis: 1_000,
        session: "sess-1",
    });
    let doc = read_json(&path);
    assert_eq!(doc["agent"]["extra"]["system_prompt"], "You are rig.");
    assert_eq!(
        doc["agent"]["tool_definitions"][0]["function"]["name"],
        "bash"
    );
    let steps = doc["steps"].as_array().unwrap();
    // The context, before the goal, as the model reads them.
    assert_eq!(
        steps[0]["message"],
        "<context>\nWorkspace: /app\n</context>"
    );
    assert_eq!(
        (steps[0]["source"].as_str(), steps[0]["step_id"].as_u64()),
        (Some("system"), Some(1))
    );
    assert_eq!(
        (steps[1]["source"].as_str(), steps[1]["step_id"].as_u64()),
        (Some("user"), Some(2))
    );
    let turn = &steps[2];
    assert_eq!(
        turn["metrics"]["cached_tokens"], 0,
        "zero said, not left out"
    );
    assert_eq!(turn["metrics"]["extra"]["reasoning_tokens"], 30);
    // One reply did not count its thought apart: the run's sum is unknown, not a part of it.
    assert_eq!(doc["final_metrics"].get("extra"), None);
    assert_eq!(turn["extra"]["provider"], "DeepInfra");
    assert_eq!(turn["extra"]["stop_reason"], "tool_calls");
    assert_eq!(turn["llm_call_count"], 1);
    assert_eq!(steps[3]["source"], "system");
    assert_eq!(steps[3]["message"], "<job_ended>make exited 0</job_ended>");
    assert_eq!(steps[3]["extra"]["origin"], "harness");
    assert_eq!(steps[4]["extra"]["stop_reason"], "length");
    assert_eq!(
        steps[4]["metrics"].get("extra"),
        None,
        "no split said, none written"
    );
    let end = &doc["extra"]["termination"];
    assert_eq!(
        (end["status"].as_str(), end["exit_code"].as_i64()),
        (Some("error"), Some(3))
    );
    assert_eq!(end["error_type"], "rig.error");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agents_start_links_to_the_agents_trajectory() {
    let dir = std::env::temp_dir().join(format!("rig-atif-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("trajectory.json");
    let atif = Atif::new(path.clone());
    start(&atif, "split it");
    atif.turn("", &usage(10, 0, 1, 0.0));
    let spawn = ToolCall {
        id: "c1".into(),
        name: "agents".into(),
        arguments: json!({"action": "spawn", "task": "read", "name": "reader"}),
    };
    atif.call("", &spawn);
    let started = "Started `reader` (session s2): it works in the background.";
    atif.result("", &spawn, &Ok(ToolOutput::from(started.to_string())));
    atif.turn("reader", &usage(5, 0, 1, 0.0));
    atif.ended("reader", contracts::chat::Ending::Whole);
    let doc = read_json(&path);
    let result = &doc["steps"][1]["observation"]["results"][0];
    assert_eq!(
        result["subagent_trajectory_ref"][0]["trajectory_id"],
        "sess-1/reader"
    );
    assert_eq!(
        doc["subagent_trajectories"][0]["trajectory_id"],
        "sess-1/reader"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_runs_thought_is_summed_apart_when_every_reply_counted_it() {
    let dir = std::env::temp_dir().join(format!("rig-atif-thought-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("trajectory.json");
    let atif = Atif::new(path.clone());
    start(&atif, "fix it");
    for (output, thought) in [(40, 30), (5, 2)] {
        let mut one = usage(100, 0, output, 0.0);
        one.reasoning_tokens = Some(thought);
        atif.turn("", &one);
        atif.said("", "done");
    }
    let doc = read_json(&path);
    // Its words alone can then be held to the output tokens they took.
    assert_eq!(doc["final_metrics"]["extra"]["total_reasoning_tokens"], 32);
}
