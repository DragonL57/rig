//! Agents the main one starts: the list under the prompt, an agent's own view, one stopped, one
//! that answers.

use serde_json::json;

use super::{LONG, Scene, until_file};
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn agents() {
    let mut scene = Scene::new("agents");
    // Each reply goes to the request that holds its word: the main agent's task, or the task
    // of one of its agents, which start fresh and so hold nothing of the main one's.
    let main = |reply| Reply::only_for("zzmain", reply);
    let spawn = |name: &str, task: &str| {
        let arguments = json!({"action": "spawn", "task": task, "name": name, "context": "fresh"});
        Reply::call("agents", arguments)
    };
    let model = Model::start(vec![
        main(spawn(
            "scout",
            "zzscout: read the build's log and say what failed",
        )),
        main(spawn(
            "tests",
            "zztests: run the tests and report the failures",
        )),
        main(Reply::call("bash", json!({"command": until_file("go")}))),
        Reply::only_for(
            "zzscout",
            Reply::call("bash", json!({"command": until_file("a")})),
        ),
        Reply::only_for("zztests", Reply::call("bash", json!({"command": "ls -la"}))),
        Reply::only_for(
            "zztests",
            Reply::call("bash", json!({"command": until_file("b")})),
        ),
        Reply::only_for(
            "zztests",
            Reply::done("Two tests fail: `test_add` and `test_div`, both in `calc.py`."),
        ),
        main(Reply::done(
            "The tests agent found two failures in `calc.py`; scout was stopped.",
        )),
    ]);
    let mut term = Term::start(&model, &[]);
    term.type_text("zzmain start two agents and wait")
        .press(key::ENTER);
    term.wait_for("tests", LONG);
    term.wait_for("Running for i in", LONG);
    scene.shot(&term, "list-under-prompt");
    term.press(key::DOWN);
    scene.shot(&term, "list-entered");
    term.press(key::DOWN);
    scene.shot(&term, "on-an-agent");
    term.press(key::ENTER);
    term.wait_for("◆ agent scout", LONG);
    scene.shot(&term, "agent-view");
    term.press(key::LEFT);
    term.wait_for("zzmain start two agents", LONG);
    term.press(key::DOWN)
        .press(key::DOWN)
        .press(key::DOWN)
        .press(key::ENTER);
    term.wait_for("◆ agent tests", LONG);
    scene.shot(&term, "second-agent-view");
    term.press(key::LEFT);
    term.wait_for("zzmain start two agents", LONG);
    term.press(key::DOWN).press(key::DOWN).press("x");
    term.wait_for("Agent \"scout\" was stopped", LONG);
    scene.shot(&term, "one-stopped");
    std::fs::write(term.file("b"), "").unwrap();
    term.wait_for("Agent \"tests\" finished", LONG);
    scene.shot(&term, "one-answered");
    std::fs::write(term.file("go"), "").unwrap();
    term.wait_for("Worked for", LONG);
    scene.shot(&term, "task-done");
    term.press(key::ESC).press(key::LEFT);
    term.wait_for("Sessions in this project", LONG);
    scene.shot(&term, "sessions-list");
}
