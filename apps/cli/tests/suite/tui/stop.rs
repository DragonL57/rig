//! Stopping the task the session shows: its own stop, known by the session's id.

use serde_json::json;

use super::{LONG, until_file};
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

#[test]
fn esc_stops_the_task_running() {
    // The command would run for 10 s: only the stop ends it sooner.
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": until_file("go")})),
        Reply::done("Done."),
    ]);
    let mut term = Term::start(&model, &["-y"]);
    term.type_text("wait a little").press(key::ENTER);
    term.wait_for("Running for i in", LONG);
    term.press(key::ESC);
    term.wait_for("Stopped after", LONG);
}

#[test]
fn esc_stops_a_reply_the_model_is_writing_and_the_model_knows_what_it_had_said() {
    // The rest of the reply is never written: only the stop ends the task.
    let never = std::env::temp_dir().join(format!("rig-never-{}", std::process::id()));
    let model = Model::start(vec![
        Reply::Held(
            "I will change a.rs first.\n\n".into(),
            never,
            "Then b.rs.".into(),
        ),
        Reply::done("The other one, then."),
    ]);
    let mut term = Term::start(&model, &[]);
    term.type_text("fix it").press(key::ENTER);
    term.wait_for("I will change a.rs first.", LONG);
    term.press(key::ESC);
    let screen = term.wait_for("Stopped after", LONG);
    assert_eq!(screen.matches("I will change a.rs").count(), 1, "{screen}");
    term.type_text("no, the other file").press(key::ENTER);
    term.wait_for("The other one, then.", LONG);
    let sent = model.requests()[1]["messages"].to_string();
    assert!(sent.contains("I will change a.rs first."), "{sent}");
    assert!(sent.contains("Your reply above was stopped"), "{sent}");
}
