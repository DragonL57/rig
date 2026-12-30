//! The lean way to ask (K10): what a model on the person's machine is told before their words, and
//! who else is asked so, read in the requests the binary sends.

use std::time::Duration;

use serde_json::{Value, json};

use crate::common::home::{Home, text};
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

const LONG: Duration = Duration::from_secs(20);
/// Characters a session's first request holds before the person's words, at most: about 1,500
/// tokens.
const LEAN: usize = 6_000;

/// The text of each of a request's messages.
fn texts(request: &Value) -> Vec<String> {
    let messages = request["messages"].as_array().unwrap().iter();
    messages
        .map(|message| match message["content"].as_str() {
            Some(text) => text.to_string(),
            // In parts, where a cache mark is on it.
            None => (message["content"][0]["text"].as_str().unwrap_or_default()).to_string(),
        })
        .collect()
}

fn tools(request: &Value) -> Vec<&str> {
    let tools = request["tools"].as_array().unwrap().iter();
    tools
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect()
}

/// What a request holds before the person's first words, in characters: its rules, its context
/// and its tools.
fn before_the_goal(request: &Value) -> usize {
    let texts = texts(request);
    let goal = texts.iter().position(|text| text.starts_with("Goal: "));
    let told = texts[..goal.unwrap()]
        .iter()
        .map(|text| text.chars().count());
    told.sum::<usize>() + request["tools"].to_string().chars().count()
}

/// The `Mode:` line of a request's context: what runs without asking, what is refused.
fn mode(request: &Value) -> String {
    let told = texts(request).join("\n");
    let line = told.lines().find(|line| line.starts_with("Mode: "));
    line.unwrap().to_string()
}

/// The requests of `rig exec` with `args`, its settings naming the model as a server on this
/// machine (`box`), and `more` in them.
fn exec(args: &[&str], more: &Value) -> Vec<Value> {
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": "echo hi"})),
        Reply::done("Done."),
    ]);
    let home = Home::new();
    let mut settings = json!({"local": [{"name": "box", "url": model.base}]});
    for (name, value) in more.as_object().unwrap() {
        settings[name] = value.clone();
    }
    home.with_settings(&settings);
    let out = home.exec(&model, &[&["exec"], args, &["go"]].concat(), "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    model.requests()
}

#[test]
fn a_model_on_this_machine_is_asked_the_lean_way_and_any_other_in_full() {
    let (lean, full) = (
        exec(&["--provider", "box"], &json!({})),
        exec(&[], &json!({})),
    );
    assert_eq!(tools(&lean[0]), ["bash", "apply_patch"]);
    assert_eq!(
        tools(&full[0]),
        ["bash", "apply_patch", "agents", "jobs", "web_search"],
        "the hosted one"
    );
    let (small, whole) = (before_the_goal(&lean[0]), before_the_goal(&full[0]));
    println!("exec: {small} characters lean, {whole} in full");
    assert!(small < LEAN, "{small}");
    // What keeps a run safe is said in the same words.
    assert_eq!(mode(&lean[0]), mode(&full[0]));
    let escalate = |request: &Value| {
        request["tools"][0]["function"]["parameters"]["properties"]["escalate"].clone()
    };
    assert_eq!(escalate(&lean[0]), escalate(&full[0]));
    // Nothing speaks of jobs or agents it does not have, and the work is not asked to be split.
    let sent = lean[1].to_string();
    for word in ["background", "`jobs`", "`agents`", "split"] {
        assert!(!sent.contains(word), "{word}: {sent}");
    }
    assert!(full[1].to_string().contains("run_in_background"));
}

#[test]
fn human_writing_is_taught_in_full_and_not_in_the_lean_way() {
    let (lean, full) = (
        exec(&["--provider", "box"], &json!({})),
        exec(&[], &json!({})),
    );
    let full_rules = &texts(&full[0])[0];
    let lean_rules = &texts(&lean[0])[0];
    assert!(full_rules.contains("# Human Writing"), "{full_rules}");
    assert!(!lean_rules.contains("# Human Writing"), "{lean_rules}");
    // A lean conversation is told no drawn forms (K10), and stays within its size.
    let sent = lean[0].to_string();
    assert!(!sent.contains("[!"), "{sent}");
    assert!(
        before_the_goal(&lean[0]) < LEAN,
        "{}",
        before_the_goal(&lean[0])
    );
}

#[test]
fn the_flag_decides_over_the_settings_and_they_over_the_model() {
    let is_lean = |args: &[&str], more: Value| tools(&exec(args, &more)[0]).len() == 2;
    let here = |args: &[&'static str]| [&["--provider", "box"], args].concat();
    // A hosted model, told to.
    assert!(is_lean(&["--lean", "-y"], json!({})), "alone: always");
    assert!(is_lean(&["--lean", "always"], json!({"lean": "never"})));
    assert!(is_lean(&[], json!({"lean": "always"})));
    assert!(!is_lean(&["--lean=auto"], json!({"lean": "always"})));
    // One on this machine, told not to.
    assert!(!is_lean(&here(&["--lean", "never"]), json!({})));
    assert!(!is_lean(&here(&[]), json!({"lean": "never"})));
    // A word it does not know is no choice.
    assert!(is_lean(&here(&[]), json!({"lean": "sometimes"})));
}

#[test]
fn a_command_past_its_time_is_killed_where_nothing_keeps_jobs() {
    let model = Model::start(vec![
        Reply::call(
            "bash",
            json!({"command": "echo begun; sleep 30", "timeout_ms": 300}),
        ),
        Reply::done("Done."),
    ]);
    let home = Home::new();
    let out = home.exec(&model, &["exec", "--lean=always", "go"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let result = texts(&model.requests()[1]).pop().unwrap();
    assert!(
        result.contains("begun") && result.contains("Timed out after"),
        "{result}"
    );
}

/// `/model` to the server on this machine, from the hosted model.
fn to_this_machine(term: &mut Term) -> String {
    term.type_text("/model").press(key::ENTER);
    term.wait_for("Local: box 1", LONG);
    term.press(key::BACK_TAB).press(key::ENTER);
    term.wait_for("Now box · local-model", LONG)
}

#[test]
fn a_session_begun_with_a_model_on_this_machine_is_lean_with_a_person_to_ask() {
    let model = Model::start(vec![Reply::done("Done.")]);
    let mut term = Term::with_local(&model);
    // No conversation yet: nothing it keeps, and nothing to say.
    let screen = to_this_machine(&mut term);
    assert!(!screen.contains("This conversation keeps"), "{screen}");
    term.type_text("fix the parser").press(key::ENTER);
    term.wait_for("Worked for", LONG);
    let first = &model.requests()[0];
    assert_eq!(tools(first), ["bash", "apply_patch", "ask"]);
    let small = before_the_goal(first);
    println!("a session: {small} characters lean");
    assert!(small < LEAN, "{small}");
    assert!(model.titled().is_empty(), "{:?}", model.titled());
    // Back to a hosted model in the middle: it stays as it began, and says so.
    term.type_text("/model").press(key::ENTER);
    term.wait_for("Local: [box 1]", LONG);
    term.press(key::TAB).press(key::ENTER);
    term.wait_for("This conversation stays lean; a new one", LONG);
}

#[test]
fn a_conversation_keeps_the_way_it_was_asked_whatever_model_it_goes_on_with() {
    let model = Model::start(vec![Reply::done("One."), Reply::done("Two.")]);
    let mut term = Term::with_local(&model);
    term.type_text("first").press(key::ENTER);
    term.wait_for("Worked for", LONG);
    to_this_machine(&mut term);
    term.wait_for("This conversation keeps its full rules and tools", LONG);
    term.type_text("second").press(key::ENTER);
    term.wait_for("Two.", LONG);
    let requests = model.requests();
    assert_eq!(requests[1]["model"], "local-model");
    // The start of the prompt is what the cache holds (C4).
    assert_eq!(texts(&requests[0])[0], texts(&requests[1])[0]);
    assert_eq!(requests[0]["tools"], requests[1]["tools"]);
    let full = before_the_goal(&requests[0]);
    println!("a session: {full} characters in full");
}
