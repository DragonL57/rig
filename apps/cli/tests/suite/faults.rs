//! A model's host in a bad spell, as a person's task meets it: busy for a while, or answering
//! with nothing. The task goes on, and says what it waits for.

use serde_json::json;

use crate::common::home::{Home, text};
use crate::common::model::{Model, Reply};

#[test]
fn a_busy_host_is_asked_again_and_what_the_task_waits_for_is_said() {
    let home = Home::new();
    let model = Model::start(vec![
        Reply::Refused(503),
        Reply::Refused(429),
        Reply::done("Done."),
    ]);
    let out = home.exec(&model, &["exec", "x"], "");
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!(text(&out.stdout).trim(), "Done.");
    assert!(said.contains("answered 503"), "{said}");
    assert!(said.contains("asked again in 2s"), "{said}");
}

#[test]
fn a_reply_with_nothing_in_it_does_not_end_the_task_as_done() {
    let home = Home::new();
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": "echo one"})),
        Reply::Text(String::new()),
        Reply::done("One, as asked."),
    ]);
    let out = home.exec(&model, &["exec", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout).trim(), "One, as asked.");
    // Always nothing: a failure that says so, never an empty answer taken for one.
    let model = Model::start((0..9).map(|_| Reply::Text(String::new())).collect());
    let out = home.exec(&model, &["exec", "x"], "");
    assert_ne!(out.status.code(), Some(0));
    let said = text(&out.stderr);
    assert!(said.contains("had nothing in them"), "{said}");
    assert_eq!(model.requests().len(), 4);
}
