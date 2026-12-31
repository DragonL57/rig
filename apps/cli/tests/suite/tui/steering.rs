//! A message sent while the task works reaches it at its next step.

use serde_json::json;

use super::{LONG, until_file};
use crate::common::model::{Model, Reply, said};
use crate::common::term::{Term, key};

#[test]
fn a_message_sent_while_a_command_runs_reaches_the_task() {
    // The command runs until the test lets it end (at most 10 s), so the message is sent while
    // it runs however slowly the keys are typed.
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": until_file("go")})),
        Reply::done("Noted."),
    ]);
    let mut term = Term::start(&model, &[]);
    term.type_text("wait a little").press(key::ENTER);
    term.wait_for("Running for i in", LONG);
    term.type_text("also check the README").press(key::ENTER);
    term.wait_for("↳ also check the README", LONG);
    std::fs::write(term.file("go"), "").unwrap();
    term.wait_for("Worked for", LONG);
    let next = said(&model, 1);
    assert!(
        next.contains("also check the README"),
        "steered into the task:\n{next}"
    );
}

#[test]
fn a_message_sent_while_the_parts_of_a_job_are_written_is_read_at_once_and_they_go_on() {
    let part = |name: &str| json!({"name": name, "files": [format!("{name}.txt")], "check": format!("test -s {name}.txt")});
    let split = json!({
        "action": "split", "task": "write it", "parts": [part("ash"), part("birch")], "then": "cat *.txt",
    });
    let of = |name: &str, reply| Reply::only_for(&format!("You are `{name}`,"), reply);
    let model = Model::start(vec![
        Reply::call("agents", split),
        of("ash", Reply::create("ash.txt", "x")),
        // The second is at it until the test lets it end.
        of(
            "birch",
            Reply::call("bash", json!({"command": until_file("go")})),
        ),
        of("birch", Reply::create("birch.txt", "x")),
        Reply::only_for("The person wrote to you", Reply::done("I read it.")),
        Reply::only_for("agent=\\\"birch\\\"", Reply::done("Both are written.")),
    ]);
    let mut term = Term::start(&model, &[]);
    term.type_text("write two files").press(key::ENTER);
    term.wait_for("Agent \"ash\" finished", LONG);
    term.wait_for("Running for i in", LONG);
    term.type_text("keep them short").press(key::ENTER);
    term.wait_for("I read it.", LONG);
    std::fs::write(term.file("go"), "").unwrap();
    term.wait_for("Both are written.", LONG);
    let requests = model.requests();
    let of_main = |at: usize| {
        let main = |request: &&serde_json::Value| !request.to_string().contains("You are `");
        requests.iter().filter(main).nth(at).unwrap().to_string()
    };
    let told = of_main(1);
    assert!(told.contains("keep them short"), "{told}");
    assert!(
        told.contains("Its check passes: `test -s ash.txt`"),
        "what came is not lost: {told}"
    );
    assert!(
        told.contains("`birch` has not answered") && told.contains("`cat *.txt` was not run"),
        "{told}"
    );
    // Its answer came by itself, once it was done.
    assert!(
        of_main(2).contains("Its check passes: `test -s birch.txt`"),
        "{}",
        of_main(2)
    );
}
