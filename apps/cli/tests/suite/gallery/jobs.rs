//! Work in the background: a command sent there, a monitor, a schedule; the list under the
//! prompt, one stopped, one coming back, and the question on quitting while they run.

use serde_json::json;

use super::{LONG, Scene, until_file};
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn jobs() {
    let mut scene = Scene::new("jobs");
    let job = |arguments| Reply::call("jobs", arguments);
    let model = Model::start(vec![
        Reply::call(
            "bash",
            json!({"command": format!("echo building; {}; echo built", until_file("built")),
                "run_in_background": true}),
        ),
        job(
            json!({"action": "monitor", "name": "deploy-check", "command": "[ -e deployed ]",
            "every": 5}),
        ),
        job(json!({"action": "schedule", "name": "standup", "in": "45m",
            "prompt": "Summarise what changed since this morning."})),
        job(json!({"action": "list"})),
        Reply::done(
            "A build runs in the background, a monitor waits for the deploy, and a \
            reminder is set for 45 minutes from now.",
        ),
        Reply::done("The deploy is out: `deployed` exists."),
        Reply::done("The build ended: it printed `built`."),
    ]);
    let mut term = Term::start(&model, &[]);
    term.type_text("build in the background and watch the deploy")
        .press(key::ENTER);
    term.wait_for("Worked for", LONG);
    scene.shot(&term, "started");
    term.press(key::DOWN);
    scene.shot(&term, "list-entered");
    term.press(key::DOWN);
    scene.shot(&term, "on-a-job");
    term.press(key::ENTER);
    scene.shot(&term, "job-opened");
    term.press(key::ESC).press(key::ESC);
    std::fs::write(term.file("deployed"), "").unwrap();
    term.wait_for("The deploy is out", LONG);
    term.wait_for("Worked for", LONG);
    scene.shot(&term, "monitor-came-back");
    std::fs::write(term.file("built"), "").unwrap();
    term.wait_for("The build ended", LONG);
    scene.shot(&term, "command-came-back");
    term.type_text("/status").press(key::ENTER);
    scene.shot(&term, "status");
    term.press(key::CTRL_D);
    term.wait_for("Exit and stop tasks", LONG);
    scene.shot(&term, "quit-asks");
    term.press(key::ESC);
}
