//! §7.3.4 `SessionStart`: once for each new root agent session, before its first model request,
//! its context in that request; never for a resumed session or a subagent's.

use serde_json::json;

use super::kit::{CHILD, Lab, Says, answering, bash, everything, ok};
use super::lane::Acp;
use crate::common::model::{Model, Reply, said};

#[test]
fn core_7_3_4_runs_once_before_the_first_request_which_holds_its_context() {
    // §7.3.4: "the client MUST run the event exactly once after `session_id` and `cwd` are
    // established and before submitting that request."; "Before submitting the first root-agent
    // model request, the client MUST include the content of every successfully returned
    // `additional_context` value"; "The handler receives only the common input fields".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let start = lab.handler("start");
    let says = Says::always(r#"{"additional_context":"Follow the release checklist."}"#);
    plugin.on(&[("SessionStart", &start, &says)]);
    let model = Model::start(vec![bash("echo hi"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert_eq!(start.runs(), 1);
    let input = &start.inputs()[0];
    let mut keys: Vec<&String> = input.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["cwd", "hook_event_name", "session_id"]);
    assert_eq!(input["hook_event_name"], "SessionStart");
    assert!(said(&model, 0).contains("Follow the release checklist."));
}

#[test]
fn core_7_3_4_every_returned_context_is_included() {
    // §7.3.4: "the client MUST include the content of every successfully returned
    // `additional_context` value in the context it provides to its ordinary model-request
    // preparation."
    let lab = Lab::new();
    let first = lab.plugin("first");
    let second = lab.plugin("second");
    let (a, b, c) = (lab.handler("a"), lab.handler("b"), lab.handler("c"));
    first.on(&[
        (
            "SessionStart",
            &a,
            &Says::always(r#"{"additional_context":"CONTEXT-ALPHA"}"#),
        ),
        (
            "SessionStart",
            &b,
            &Says::always(r#"{"additional_context":"CONTEXT-BETA"}"#),
        ),
    ]);
    second.on(&[(
        "SessionStart",
        &c,
        &Says::always(r#"{"additional_context":"CONTEXT-GAMMA"}"#),
    )]);
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&first, &second], &[], "go"));
    let first_request = said(&model, 0);
    for context in ["CONTEXT-ALPHA", "CONTEXT-BETA", "CONTEXT-GAMMA"] {
        assert!(
            first_request.contains(context),
            "{context}: {first_request}"
        );
    }
}

#[test]
fn core_7_3_4_a_failed_handler_does_not_hold_the_session() {
    // §7.3.4: "A failed invocation contributes no context and MUST NOT by itself prevent the
    // session or its first model request from proceeding."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let failing = lab.handler("failing");
    let says = Says::always(r#"{"additional_context":"FAILED-CONTEXT"}"#).exit(1);
    plugin.on(&[("SessionStart", &failing, &says)]);
    let model = answering("Still here.");
    let out = lab.exec(&model, &[&plugin], &[], "go");
    ok(&out);
    assert_eq!(failing.runs(), 1);
    assert_eq!(crate::common::home::text(&out.stdout), "Still here.\n");
    assert!(!everything(&model).contains("FAILED-CONTEXT"));
}

#[test]
fn core_7_3_4_a_result_outside_its_schema_adds_nothing() {
    // §7.3.4: "`additional_context` MUST be a nonempty string."; §7.3.3: other output is invalid,
    // and an invalid output is a failed invocation.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let outs = [
        r#"{"additional_context":""}"#,
        r#"{"additional_context":"BAD-CONTEXT-ONE","priority":1}"#,
        r#"{"additional_context":["BAD-CONTEXT-TWO"]}"#,
        r#"{"context":"BAD-CONTEXT-THREE"}"#,
        r#"{"decision":"continue","reason":"BAD-CONTEXT-FOUR"}"#,
    ];
    let handlers: Vec<_> = (0..outs.len())
        .map(|at| lab.handler(&format!("h{at}")))
        .collect();
    let says: Vec<Says> = outs.iter().map(|out| Says::always(out)).collect();
    let good = lab.handler("good");
    let good_says = Says::always(r#"{"additional_context":"GOOD-CONTEXT"}"#);
    let mut entries: Vec<(&str, &super::kit::Handler, &Says)> = (handlers.iter().zip(&says))
        .map(|(handler, says)| ("SessionStart", handler, says))
        .collect();
    entries.push(("SessionStart", &good, &good_says));
    plugin.on(&entries);
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let all = everything(&model);
    assert!(all.contains("GOOD-CONTEXT"), "{all}");
    for mark in [
        "BAD-CONTEXT-ONE",
        "BAD-CONTEXT-TWO",
        "BAD-CONTEXT-THREE",
        "BAD-CONTEXT-FOUR",
    ] {
        assert!(!all.contains(mark), "{mark}");
    }
}

/// A saved session in the lab's workspace, and `rig exec resume` going on with it.
fn resume(lab: &Lab, model: &Model, id: &str) {
    let args = ["exec", "resume", "-C", lab.work(), id, "go", "on"];
    ok(&lab.run(lab.home.with_model(model, &args)));
}

#[test]
fn core_7_3_4_resuming_a_session_does_not_run_it_and_keeps_its_id() {
    // §7.3.4: "Resuming or reopening an existing session with the same `session_id` does not
    // qualify."; §7.3.3: "It MUST use the same `session_id` for hook invocations it associates
    // with the same root agent session."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (start, prompt) = (lab.handler("start"), lab.handler("prompt"));
    plugin.on(&[
        ("SessionStart", &start, &Says::nothing()),
        ("UserPromptSubmit", &prompt, &Says::nothing()),
    ]);
    lab.settings(&json!({ "plugins": [plugin.path()] }));
    lab.home
        .save_session("1700000000-ab12", lab.work(), 1_700_000_000);
    let model = Model::start(vec![]);
    resume(&lab, &model, "1700000000-ab12");
    resume(&lab, &model, "1700000000-ab12");
    assert_eq!(prompt.runs(), 2, "the plugin of the settings is loaded");
    assert_eq!(start.runs(), 0);
    let inputs = prompt.inputs();
    assert_eq!(inputs[0]["session_id"], inputs[1]["session_id"]);
}

#[test]
fn core_7_3_4_it_does_not_run_for_a_subagent_session() {
    // §7.3.4: "The event does not run for subagent sessions."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let start = lab.handler("start");
    plugin.on(&[("SessionStart", &start, &Says::nothing())]);
    let model = Model::start(vec![
        Reply::call(
            "agents",
            json!({"action": "spawn", "task": "Check the build.", "name": "scout"}),
        ),
        Reply::only_for(CHILD, Reply::done("The build passes.")),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "start scout"));
    assert!(everything(&model).contains(CHILD), "the agent ran");
    assert_eq!(start.runs(), 1);
}

#[test]
fn core_7_3_4_each_new_session_in_one_process_runs_it_once() {
    // §7.3.4: "Starting another session within the same client process qualifies."; "For each
    // such session that reaches a first root-agent model request, the client MUST run the event
    // exactly once".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let start = lab.handler("start");
    let says = Says::always(r#"{"additional_context":"SESSION-CONTEXT"}"#);
    plugin.on(&[("SessionStart", &start, &says)]);
    let model = Model::start(vec![]);
    let mut acp = Acp::start(&lab, &model, &[&plugin], &[]);
    let first = acp.new_session();
    acp.prompt(&first, "first task");
    let second = acp.new_session();
    acp.prompt(&second, "second task");
    acp.resume(&first);
    acp.prompt(&first, "third task");
    acp.finish();
    assert_eq!(start.runs(), 2);
    let inputs = start.inputs();
    assert_ne!(inputs[0]["session_id"], inputs[1]["session_id"]);
    assert!(
        said(&model, 0).contains("SESSION-CONTEXT"),
        "{}",
        said(&model, 0)
    );
    assert!(
        said(&model, 1).contains("SESSION-CONTEXT"),
        "{}",
        said(&model, 1)
    );
}

#[test]
fn core_7_3_4_its_context_waits_for_the_first_request_a_denied_prompt_does_not_make() {
    // §7.3.4: "Before submitting the first root-agent model request, the client MUST include the
    // content of every successfully returned `additional_context` value"; §7.3.5: a prompt a
    // handler denies is not processed, so the session's first request is the next prompt's, and
    // the start's context goes with it, while the denied prompt's own context never does.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (start, gate, context) = (
        lab.handler("start"),
        lab.handler("gate"),
        lab.handler("context"),
    );
    let denied = r#"{"decision":"deny","reason":"Not that."}"#;
    let added = r#"{"additional_context":"DENIED-CONTEXT"}"#;
    plugin.on(&[
        (
            "SessionStart",
            &start,
            &Says::always(r#"{"additional_context":"START-CONTEXT"}"#),
        ),
        ("UserPromptSubmit", &gate, &Says::when("FORBIDDEN", denied)),
        (
            "UserPromptSubmit",
            &context,
            &Says::when("FORBIDDEN", added),
        ),
    ]);
    let model = Model::start(vec![]);
    let mut acp = Acp::start(&lab, &model, &[&plugin], &[]);
    let session = acp.new_session();
    acp.prompt(&session, "FORBIDDEN task");
    acp.prompt(&session, "an allowed task");
    acp.finish();
    assert_eq!(start.runs(), 1);
    assert_eq!(model.requests().len(), 1, "{}", everything(&model));
    let first = said(&model, 0);
    assert!(first.contains("START-CONTEXT"), "{first}");
    assert!(!first.contains("DENIED-CONTEXT"), "{first}");
}
