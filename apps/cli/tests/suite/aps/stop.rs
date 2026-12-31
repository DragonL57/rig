//! §7.3.8 `Stop`: when the root agent answers with no call and would yield; a `continue` makes
//! one more turn carrying every reason, `continuation_active` true while it is fulfilled. Host
//! choice: the continuation is one more model request carrying the reasons.

use serde_json::{Value, json};

use super::kit::{CHILD, Lab, Says, bash, everything, ok};
use super::lane::Acp;
use crate::common::model::{Model, Reply, said};

fn carry_on(reason: &str) -> String {
    json!({"decision": "continue", "reason": reason}).to_string()
}

fn continuations(inputs: &[Value]) -> Vec<Value> {
    inputs
        .iter()
        .map(|input| input["continuation_active"].clone())
        .collect()
}

#[test]
fn core_7_3_8_runs_once_when_the_agent_answers_and_would_yield() {
    // §7.3.8: "`Stop` runs when the root agent has completed a response normally, has no
    // immediate model or tool follow-up, and would otherwise stop its foreground agent loop";
    // "`continuation_active` MUST be ... `false`" outside a continuation.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let stop = lab.handler("stop");
    plugin.on(&[("Stop", &stop, &Says::nothing())]);
    let model = Model::start(vec![bash("echo hi"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert_eq!(stop.runs(), 1);
    let input = &stop.inputs()[0];
    let mut keys: Vec<&String> = input.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "continuation_active",
            "cwd",
            "hook_event_name",
            "session_id"
        ]
    );
    assert_eq!(input["hook_event_name"], "Stop");
    assert_eq!(input["continuation_active"], false);
}

#[test]
fn core_7_3_8_continue_makes_one_more_turn_carrying_its_reason() {
    // §7.3.8: "When the portable hooks component requests continuation, the client MUST attempt
    // another immediate root-agent continuation"; "the client MUST include the content of every
    // successfully returned reason in the continuation context"; "`continuation_active` MUST be
    // `true` if the current root-agent work is fulfilling an honored request from an earlier hook".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let stop = lab.handler("stop");
    let says = Says::nth(1, &carry_on("Run the test suite before finishing."));
    plugin.on(&[("Stop", &stop, &says)]);
    let model = Model::start(vec![
        Reply::done("First answer."),
        Reply::done("Tests pass."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert_eq!(model.requests().len(), 2);
    assert!(said(&model, 1).contains("Run the test suite before finishing."));
    assert_eq!(continuations(&stop.inputs()), [json!(false), json!(true)]);
}

#[test]
fn core_7_3_8_every_reason_goes_into_one_continuation() {
    // §7.3.8: "If any handler returns `continue`, the portable hooks component requests one
    // continuation of the root agent using all successfully returned reasons."
    let lab = Lab::new();
    let first = lab.plugin("first");
    let second = lab.plugin("second");
    let (a, b) = (lab.handler("a"), lab.handler("b"));
    first.on(&[(
        "Stop",
        &a,
        &Says::when_fresh_stop(&carry_on("REASON-ALPHA")),
    )]);
    second.on(&[("Stop", &b, &Says::when_fresh_stop(&carry_on("REASON-BETA")))]);
    let model = Model::start(vec![Reply::done("First."), Reply::done("Second.")]);
    ok(&lab.exec(&model, &[&first, &second], &[], "go"));
    assert_eq!(model.requests().len(), 2, "one continuation for both");
    let continued = said(&model, 1);
    assert!(
        continued.contains("REASON-ALPHA") && continued.contains("REASON-BETA"),
        "{continued}"
    );
    assert_eq!(continuations(&a.inputs()), [json!(false), json!(true)]);
}

#[test]
fn core_7_3_8_failed_or_invalid_results_never_continue() {
    // §7.3.8: "The `reason` MUST be a nonempty string."; "A failed invocation contributes no
    // decision and MUST NOT by itself cause continuation."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let outs = [
        (carry_on("FAILED-REASON"), 1),
        (r#"{"decision":"continue"}"#.to_string(), 0),
        (carry_on(""), 0),
        (
            r#"{"decision":"Continue","reason":"CASED-REASON"}"#.to_string(),
            0,
        ),
        (r#"{"reason":"BARE-REASON"}"#.to_string(), 0),
        (
            r#"{"decision":"block","reason":"BLOCK-REASON"}"#.to_string(),
            0,
        ),
    ];
    let handlers: Vec<_> = (0..outs.len())
        .map(|at| lab.handler(&format!("h{at}")))
        .collect();
    let says: Vec<Says> = outs
        .iter()
        .map(|(out, code)| Says::always(out).exit(*code))
        .collect();
    let entries: Vec<(&str, &super::kit::Handler, &Says)> = (handlers.iter().zip(&says))
        .map(|(handler, says)| ("Stop", handler, says))
        .collect();
    plugin.on(&entries);
    let model = answering_twice();
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    for handler in &handlers {
        assert_eq!(handler.runs(), 1, "{}", handler.name);
    }
    assert_eq!(model.requests().len(), 1, "{}", everything(&model));
}

fn answering_twice() -> Model {
    Model::start(vec![Reply::done("First."), Reply::done("Second.")])
}

#[test]
fn core_7_3_8_it_does_not_run_for_a_subagent() {
    // §7.3.8: "It does not run for subagents."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let stop = lab.handler("stop");
    plugin.on(&[(
        "Stop",
        &stop,
        &Says::when_fresh_stop(&carry_on("KEEP-GOING-MARK")),
    )]);
    let model = Model::start(vec![
        Reply::call(
            "agents",
            json!({"action": "spawn", "task": "Check the build.", "name": "scout"}),
        ),
        Reply::only_for(CHILD, Reply::done("The build passes.")),
    ]);
    ok(&lab.exec(&model, &[&plugin], &[], "start scout"));
    let requests: Vec<String> = model.requests().iter().map(Value::to_string).collect();
    assert!(
        requests.iter().any(|text| text.contains(CHILD)),
        "the agent ran"
    );
    assert!(
        requests.iter().any(|text| text.contains("KEEP-GOING-MARK")),
        "the root agent's stop ran"
    );
    assert!(
        !requests
            .iter()
            .any(|text| text.contains(CHILD) && text.contains("KEEP-GOING-MARK")),
        "a subagent was continued"
    );
}

#[test]
fn core_7_3_8_it_does_not_run_when_the_model_call_fails() {
    // §7.3.8: "It does not run solely because execution ends through cancellation, interruption,
    // or an unsuccessful model, API, or internal operation."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (start, stop) = (lab.handler("start"), lab.handler("stop"));
    plugin.on(&[
        ("SessionStart", &start, &Says::nothing()),
        ("Stop", &stop, &Says::nothing()),
    ]);
    let model = Model::start(vec![Reply::Refused(401)]);
    let out = lab.exec(&model, &[&plugin], &[], "go");
    assert_ne!(out.status.code(), Some(0));
    assert_eq!(start.runs(), 1, "the plugin was loaded");
    assert_eq!(stop.runs(), 0);
}

#[test]
fn core_7_3_8_a_new_request_is_no_continuation() {
    // §7.3.8: "A new user request, unrelated background work, or later work merely spawned during
    // a continuation does not inherit the value."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let stop = lab.handler("stop");
    plugin.on(&[("Stop", &stop, &Says::nth(1, &carry_on("ONE-MORE-TURN")))]);
    let model = Model::start(vec![]);
    let mut acp = Acp::start(&lab, &model, &[&plugin], &[]);
    let session = acp.new_session();
    acp.prompt(&session, "first request");
    acp.prompt(&session, "second request");
    acp.finish();
    assert_eq!(model.requests().len(), 3);
    assert!(said(&model, 1).contains("ONE-MORE-TURN"));
    assert_eq!(
        continuations(&stop.inputs()),
        [json!(false), json!(true), json!(false)]
    );
}
