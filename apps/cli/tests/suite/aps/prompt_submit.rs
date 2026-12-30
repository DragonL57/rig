//! §7.3.5 `UserPromptSubmit`: for each external request, before the agent processes it; its
//! context added, a `deny` keeping the request (and what was returned for it) from every model.
//! Host choice: a denied `exec` makes no model request, exits non-zero and says why on stderr.

use std::time::Duration;

use serde_json::json;

use super::kit::{CHILD, Lab, Says, answering, everything, ok, stderr};
use super::lane::Acp;
use crate::common::model::{Model, Reply, said};
use crate::common::term::{Term, key};

/// How long a step at a terminal may take.
const LONG: Duration = Duration::from_secs(30);

#[test]
fn core_7_3_5_runs_with_the_prompt_before_the_request_which_holds_its_context() {
    // §7.3.5: "`UserPromptSubmit` MUST run for each newly submitted external user request ...
    // before the receiving agent processes it."; "In addition to the common input fields ... the
    // handler receives: `prompt`"; "If the request proceeds, the client MUST include the content
    // of every successfully returned `additional_context` value".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let handler = lab.handler("prompt");
    let says = Says::always(r#"{"additional_context":"Follow the release checklist."}"#);
    plugin.on(&[("UserPromptSubmit", &handler, &says)]);
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "Prepare the release."));
    assert_eq!(handler.runs(), 1);
    let input = &handler.inputs()[0];
    let mut keys: Vec<&String> = input.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["cwd", "hook_event_name", "prompt", "session_id"]);
    assert_eq!(input["hook_event_name"], "UserPromptSubmit");
    assert!(
        input["prompt"]
            .as_str()
            .unwrap()
            .contains("Prepare the release."),
        "{input}"
    );
    let first = said(&model, 0);
    assert!(first.contains("Follow the release checklist."), "{first}");
}

#[test]
fn core_7_3_5_every_returned_context_is_included() {
    // §7.3.5: "the client MUST include the content of every successfully returned
    // `additional_context` value in the context it provides to the receiving agent's ordinary
    // model-request preparation before that agent processes the request."
    let lab = Lab::new();
    let first = lab.plugin("first");
    let second = lab.plugin("second");
    let (a, b) = (lab.handler("a"), lab.handler("b"));
    first.on(&[(
        "UserPromptSubmit",
        &a,
        &Says::always(r#"{"additional_context":"PROMPT-ALPHA"}"#),
    )]);
    second.on(&[(
        "UserPromptSubmit",
        &b,
        &Says::always(r#"{"additional_context":"PROMPT-BETA"}"#),
    )]);
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&first, &second], &[], "go"));
    let request = said(&model, 0);
    assert!(
        request.contains("PROMPT-ALPHA") && request.contains("PROMPT-BETA"),
        "{request}"
    );
}

#[test]
fn core_7_3_5_the_client_waits_for_every_handler() {
    // §7.3.5: "Before allowing the receiving agent to process the request, the client MUST wait
    // for all applicable handlers to complete or fail, including by timeout, and process their
    // results."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (slow, quick) = (lab.handler("slow"), lab.handler("quick"));
    plugin.on(&[
        (
            "UserPromptSubmit",
            &slow,
            &Says::always(r#"{"additional_context":"SLOW-PROMPT-CONTEXT"}"#).first("/bin/sleep 2"),
        ),
        (
            "UserPromptSubmit",
            &quick,
            &Says::always(r#"{"additional_context":"QUICK-PROMPT-CONTEXT"}"#),
        ),
    ]);
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let request = said(&model, 0);
    assert!(request.contains("SLOW-PROMPT-CONTEXT"), "{request}");
    assert!(request.contains("QUICK-PROMPT-CONTEXT"), "{request}");
}

#[test]
fn core_7_3_5_a_deny_makes_no_request_and_exec_says_why() {
    // §7.3.5: "If any handler successfully returns `deny`, the client MUST prevent the entire
    // pending request ... from being processed by the agent. It MUST make at least one returned
    // denial reason available to the submitter". Host choice: `exec` exits non-zero and says why
    // on stderr.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let handler = lab.handler("gate");
    let says = Says::always(
        r#"{"decision":"deny","reason":"Release requests require a target version."}"#,
    );
    plugin.on(&[("UserPromptSubmit", &handler, &says)]);
    let model = answering("Done.");
    let out = lab.exec(&model, &[&plugin], &[], "Prepare the release.");
    assert_eq!(handler.runs(), 1);
    assert_ne!(out.status.code(), Some(0));
    assert!(model.requests().is_empty(), "{}", everything(&model));
    let stderr = stderr(&out);
    assert!(
        stderr.contains("Release requests require a target version."),
        "{stderr}"
    );
}

#[test]
fn core_7_3_5_a_deny_from_one_handler_wins_over_the_others() {
    // §7.3.5: "If any handler successfully returns `deny`, the client MUST prevent the entire
    // pending request"; "Failure handling MUST NOT cause a request denied by a successful handler
    // to proceed."
    let lab = Lab::new();
    let first = lab.plugin("first");
    let second = lab.plugin("second");
    let (context, deny, failing) = (
        lab.handler("context"),
        lab.handler("deny"),
        lab.handler("failing"),
    );
    first.on(&[
        (
            "UserPromptSubmit",
            &context,
            &Says::always(r#"{"additional_context":"OTHER-CONTEXT"}"#),
        ),
        (
            "UserPromptSubmit",
            &failing,
            &Says::always("garbage").exit(3),
        ),
    ]);
    second.on(&[(
        "UserPromptSubmit",
        &deny,
        &Says::always(r#"{"decision":"deny","reason":"Not today."}"#),
    )]);
    let model = answering("Done.");
    let out = lab.exec(&model, &[&first, &second], &[], "go");
    assert_eq!(deny.runs(), 1);
    assert_ne!(out.status.code(), Some(0));
    assert!(model.requests().is_empty(), "{}", everything(&model));
    assert!(stderr(&out).contains("Not today."), "{}", stderr(&out));
}

#[test]
fn core_7_3_5_a_denied_request_and_its_context_never_reach_a_model_later() {
    // §7.3.5: "it MUST NOT automatically deliver that submission or any `additional_context`
    // returned for that event occurrence to any agent's model input, whether as the current
    // request or as context for another request." The reason reaches the ACP client.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (gate, context) = (lab.handler("gate"), lab.handler("context"));
    plugin.on(&[
        (
            "UserPromptSubmit",
            &gate,
            &Says::when(
                "FORBIDDEN-TASK",
                r#"{"decision":"deny","reason":"DENIAL-REASON-TEXT"}"#,
            ),
        ),
        (
            "UserPromptSubmit",
            &context,
            &Says::when(
                "FORBIDDEN-TASK",
                r#"{"additional_context":"DENIED-OCCURRENCE-CONTEXT"}"#,
            ),
        ),
    ]);
    let model = Model::start(vec![]);
    let mut acp = Acp::start(&lab, &model, &[&plugin], &[]);
    let session = acp.new_session();
    let denied = acp.prompt(&session, "FORBIDDEN-TASK: ship it now");
    let told = format!("{:?} {}", denied.seen, denied.response);
    assert!(told.contains("DENIAL-REASON-TEXT"), "{told}");
    acp.prompt(&session, "an allowed task");
    acp.finish();
    assert_eq!(gate.runs(), 2);
    assert_eq!(model.requests().len(), 1, "{}", everything(&model));
    let all = everything(&model);
    assert!(all.contains("an allowed task"), "{all}");
    assert!(!all.contains("FORBIDDEN-TASK"), "{all}");
    assert!(!all.contains("DENIED-OCCURRENCE-CONTEXT"), "{all}");
}

#[test]
fn core_7_3_5_runs_for_each_follow_up_with_its_own_text() {
    // §7.3.5: "including initial and follow-up requests"; "It MUST represent the current
    // submission rather than reuse an earlier request's text."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let handler = lab.handler("prompt");
    plugin.on(&[("UserPromptSubmit", &handler, &Says::nothing())]);
    let model = Model::start(vec![]);
    let mut acp = Acp::start(&lab, &model, &[&plugin], &[]);
    let session = acp.new_session();
    acp.prompt(&session, "FIRST-PROMPT-TEXT");
    acp.prompt(&session, "SECOND-PROMPT-TEXT");
    acp.finish();
    let inputs = handler.inputs();
    assert_eq!(inputs.len(), 2);
    let second = inputs[1]["prompt"].as_str().unwrap();
    assert!(second.contains("SECOND-PROMPT-TEXT") && !second.contains("FIRST-PROMPT-TEXT"));
    assert!(
        inputs[0]["prompt"]
            .as_str()
            .unwrap()
            .contains("FIRST-PROMPT-TEXT")
    );
    assert_eq!(inputs[0]["session_id"], inputs[1]["session_id"]);
}

#[test]
fn core_7_3_5_a_failed_or_invalid_result_contributes_nothing() {
    // §7.3.5: "A failed invocation contributes no decision or context."; "A returned JSON object
    // MUST have exactly one of the two shapes above."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (failing, both, good) = (
        lab.handler("failing"),
        lab.handler("both"),
        lab.handler("good"),
    );
    plugin.on(&[
        (
            "UserPromptSubmit",
            &failing,
            &Says::always(r#"{"additional_context":"FAILED-PROMPT-CONTEXT"}"#).exit(1),
        ),
        (
            "UserPromptSubmit",
            &both,
            &Says::always(
                r#"{"additional_context":"MIXED-PROMPT-CONTEXT","decision":"deny","reason":"r"}"#,
            ),
        ),
        ("UserPromptSubmit", &good, &Says::nothing()),
    ]);
    let model = answering("Done.");
    lab.exec(&model, &[&plugin], &[], "go");
    assert_eq!(good.runs(), 1);
    let all = everything(&model);
    assert!(!all.contains("FAILED-PROMPT-CONTEXT"), "{all}");
    assert!(!all.contains("MIXED-PROMPT-CONTEXT"), "{all}");
}

#[test]
fn core_7_3_5_delegation_and_agent_reports_do_not_trigger_it() {
    // §7.3.5: "Internally generated delegation, agent reports, and automatic continuations SHOULD
    // NOT trigger the event."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let handler = lab.handler("prompt");
    plugin.on(&[("UserPromptSubmit", &handler, &Says::nothing())]);
    let model = Model::start(vec![
        Reply::call(
            "agents",
            json!({"action": "spawn", "task": "Check the build.", "name": "scout"}),
        ),
        Reply::only_for(CHILD, Reply::done("The build passes.")),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "start scout"));
    assert!(everything(&model).contains(CHILD), "the agent ran");
    assert_eq!(handler.runs(), 1);
}

#[test]
fn a_cancel_while_the_prompts_hooks_run_stops_them_and_sends_nothing() {
    // The person's cancel stops the task from the moment it is taken: a hook that hangs is
    // stopped with what it started, and the prompt never reaches the model (§7.3.5: a failed
    // invocation contributes nothing; the client may keep the request from proceeding).
    let lab = Lab::new();
    let plugin = lab.plugin("slow");
    let handler = lab.handler("prompt");
    plugin.on(&[(
        "UserPromptSubmit",
        &handler,
        &Says::always(r#"{"additional_context":"LATE-CONTEXT"}"#).first("/bin/sleep 30"),
    )]);
    let model = Model::start(vec![]);
    let mut acp = Acp::start(&lab, &model, &[&plugin], &[]);
    let session = acp.new_session();
    let (response, took) = acp.prompt_cancelled(&session, "CANCELLED-TASK", || handler.runs() == 1);
    acp.finish();
    assert_eq!(response["result"]["stopReason"], "cancelled", "{response}");
    assert!(
        took < Duration::from_secs(10),
        "the cancel came after {took:?}"
    );
    assert!(model.requests().is_empty(), "{}", everything(&model));
}

#[test]
fn core_7_3_5_words_sent_to_a_running_task_are_a_request_of_their_own() {
    // §7.3.5: "The client MUST run `UserPromptSubmit` before the receiving agent processes each
    // external user request"; a denied one is not processed and its context never reaches the
    // model. Host choice: what the person sends while a task works (steering) reaches the task at
    // its next step, so it is such a request, taken by the hooks there.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (gate, context) = (lab.handler("gate"), lab.handler("context"));
    plugin.on(&[
        (
            "UserPromptSubmit",
            &gate,
            &Says::when("FORBIDDEN", r#"{"decision":"deny","reason":"Not that."}"#),
        ),
        (
            "UserPromptSubmit",
            &context,
            &Says::when("README", r#"{"additional_context":"STEER-CONTEXT"}"#),
        ),
    ]);
    let wait = "for i in $(seq 200); do [ -e go ] && break; sleep 0.05; done";
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": wait})),
        Reply::done("Noted."),
    ]);
    let mut term = Term::start(&model, &["-y", "--plugin-dir", plugin.path()]);
    term.type_text("wait a little").press(key::ENTER);
    term.wait_for("Running for i in", LONG);
    term.type_text("FORBIDDEN steer").press(key::ENTER);
    term.wait_for("↳ FORBIDDEN steer", LONG);
    term.type_text("also check the README").press(key::ENTER);
    term.wait_for("↳ also check the README", LONG);
    std::fs::write(term.file("go"), "").unwrap();
    term.wait_for("Worked for", LONG);
    let next = said(&model, 1);
    assert!(next.contains("also check the README"), "{next}");
    assert!(next.contains("STEER-CONTEXT"), "{next}");
    assert!(
        !next.contains("FORBIDDEN"),
        "a denied message reached the model:\n{next}"
    );
    assert_eq!(gate.runs(), 3, "the task's prompt and both messages");
}
