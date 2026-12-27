//! A task as it works: a question of the model's, an approval, a patch, a command running with
//! a message sent meanwhile, an answer being written, and a failure.

use serde_json::json;

use super::{LONG, Scene, settle, until_file};
use crate::common::model::{Model, Reply, Sent, progress, wrote};
use crate::common::term::{Term, key};

const ANSWER: &str = "\
| File | Change |\n| --- | --- |\n| `calc.py` | `add` adds |\n| `test_calc.py` | a case for negatives |\n\n\
1. Ran the tests: one failed.\n2. Patched `calc.py`.\n3. Ran them again: all pass.\n\n\
```python\ndef add(a, b):\n    return a + b\n```\n";

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn working() {
    let mut scene = Scene::new("working");
    let ask = json!({"questions": [{
        "id": "scope", "header": "Scope", "question": "How far should the fix go?",
        "options": [
            {"label": "Only the bug", "description": "Change `add` and nothing else."},
            {"label": "Bug and tests", "description": "Also add a test for negatives.",
                "preview": "def test_negative():\n    assert add(-2, -3) == -5"},
            {"label": "Rewrite", "description": "Replace the module with a typed one."},
        ],
    }]});
    // The answer's second part is written once this file exists.
    let write = std::env::temp_dir().join(format!("llx-gallery-write-{}", std::process::id()));
    let _ = std::fs::remove_file(&write);
    let model = Model::start(vec![
        Reply::call("ask", ask),
        Reply::call(
            "bash",
            json!({"command": "npm install left-pad", "escalate": true}),
        ),
        Reply::call(
            "bash",
            json!({"command": "git push origin main", "escalate": true}),
        ),
        Reply::create("calc.py", "def add(a, b):\n    return a + b"),
        Reply::call("bash", json!({"command": until_file("go")})),
        Reply::Held("The fix is in.\n\n".into(), write.clone(), ANSWER.into()),
        Reply::Refused(401),
    ]);
    let mut term = Term::start(&model, &[]);
    term.type_text("fix the bug in calc.py").press(key::ENTER);
    term.wait_for("How far should the fix go?", LONG);
    scene.shot(&term, "question");
    term.press(key::DOWN);
    scene.shot(&term, "question-second-option");
    term.press(key::ENTER);
    term.wait_for("don't ask again for npm install *", LONG);
    scene.shot(&term, "approval-of-an-install");
    settle();
    term.press(key::ESC);
    term.wait_for("don't ask again for this command", LONG);
    scene.shot(&term, "approval");
    settle();
    term.press("3");
    scene.shot(&term, "approval-no-and-why");
    term.type_text("do not push; only change the file");
    scene.shot(&term, "approval-why-typed");
    term.press(key::ENTER);
    term.wait_for("Running for i in", LONG);
    scene.shot(&term, "patched-and-running");
    term.type_text("also check the README").press(key::ENTER);
    term.wait_for("↳ also check the README", LONG);
    term.type_text("and then stop").press(key::TAB);
    scene.shot(&term, "steered-and-queued");
    std::fs::write(term.file("go"), "").unwrap();
    term.wait_for("The fix is in.", LONG);
    scene.shot(&term, "answer-being-written");
    std::fs::write(&write, "").unwrap();
    term.wait_for("■", LONG);
    scene.shot(&term, "answered-and-the-queued-task-failed");
}

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn tall_approval() {
    let mut scene = Scene::new("tall-approval");
    let lines: Vec<String> = (1..=60)
        .map(|n| format!("- change {n}: a line of the pull request's description"))
        .collect();
    let command = format!("gh pr create --body \"{}\"", lines.join("\n"));
    let model = Model::start(vec![Reply::call(
        "bash",
        json!({"command": command, "escalate": true}),
    )]);
    let mut term = Term::start(&model, &[]);
    term.type_text("open the pull request").press(key::ENTER);
    term.wait_for("Run this command?", LONG);
    scene.shot(&term, "the-start-stays-and-the-rest-is-above");
    settle();
    term.press("3");
    scene.shot(&term, "no-and-why");
}

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn waiting_for_the_model() {
    let mut scene = Scene::new("waiting-for-the-model");
    let never = std::env::temp_dir().join(format!("llx-gallery-never-{}", std::process::id()));
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": "ls"})),
        Reply::Refused(429),
        Reply::Refused(429),
        Reply::Refused(429),
        Reply::Held(
            "The host answers again. The bug is in `calc.py`: `add` subtracts.\n\n".into(),
            never,
            "Never written.".into(),
        ),
    ]);
    let mut term = Term::start(&model, &["-y"]);
    term.type_text("fix the bug in calc.py").press(key::ENTER);
    term.wait_for("asked again in 4s", LONG);
    scene.shot(&term, "host-busy-asked-again");
    term.wait_for("The host answers again.", LONG);
    term.press(key::ESC);
    term.wait_for("Stopped after", LONG);
    scene.shot(&term, "reply-stopped-while-it-was-written");
}

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn a_conversation_that_came_to_its_size() {
    let mut scene = Scene::new("a-conversation-that-came-to-its-size");
    let read = |n: usize| {
        let rows = format!("seq {} {}", n * 100_000, n * 100_000 + 11_000);
        Reply::call(
            "bash",
            json!({"command": format!("cat report-{n}.txt; {rows}")}),
        )
    };
    let write = std::env::temp_dir().join(format!("llx-gallery-sum-{}", std::process::id()));
    let _ = std::fs::remove_file(&write);
    let rest = "The numbers run without a gap in each of them, from the first row to the last. Nothing \
                was changed. Next: the last report, then the answer. The user wants one line for \
                each report, and no file written. What is not known: whether the reports were \
                made on the same day.";
    let note = Reply::Held(
        "I read the first reports. ".into(),
        write.clone(),
        rest.into(),
    );
    let answer = "The reports hold their numbers in order, with none missing.";
    let model = Model::start(vec![
        Reply::only_for("This conversation has come to the size", note),
        read(1),
        read(2),
        read(3),
        Reply::done(answer),
        read(4),
        read(5),
        read(6),
        Reply::done(answer),
    ]);
    let mut term = Term::start(&model, &["--autocompact", "20k summary"]);
    term.type_text("check the reports").press(key::ENTER);
    term.wait_for("Summing up the conversation so far", LONG);
    scene.shot(&term, "its-model-sums-it-up");
    std::fs::write(&write, "").unwrap();
    term.wait_for("Worked for", LONG);
    scene.shot(&term, "summed-up-and-answered");
    let _ = std::fs::remove_file(write);
    term.type_text("/autocompact 20k trim").press(key::ENTER);
    term.wait_for("from the next request on", LONG);
    term.type_text("and the next three").press(key::ENTER);
    term.wait_for("outputs (", LONG);
    scene.shot(&term, "trimmed");
}

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn a_model_on_this_machine() {
    let mut scene = Scene::new("a-model-on-this-machine");
    let gate = |name: &str| {
        let file = format!("llx-gallery-{name}-{}", std::process::id());
        let file = std::env::temp_dir().join(file);
        let _ = std::fs::remove_file(&file);
        file
    };
    let (read, called, written) = (gate("read"), gate("called"), gate("written"));
    let call = json!({"tool_calls": [{"index": 0, "id": "c1", "type": "function",
        "function": {"name": "bash", "arguments": "{\"command\": \"ls\"}"}}]});
    let answer = "`add` in `calc.py` subtracts: the sign is wrong.\n\n";
    let model = Model::start(vec![
        Reply::Events(vec![
            progress(1480, 896, 2_000),
            Sent::Until(read.clone()),
            wrote(&call, (17, 2_900.1), None),
            Sent::Until(called.clone()),
            wrote(&json!({}), (24, 4_000.0), Some("tool_calls")),
        ]),
        Reply::Events(vec![
            wrote(&json!({"content": answer}), (17, 2_900.1), None),
            Sent::Until(written.clone()),
            wrote(
                &json!({"content": "I made it add."}),
                (143, 24_200.0),
                Some("stop"),
            ),
        ]),
    ]);
    let mut term = Term::with_local(&model);
    term.type_text("/model").press(key::ENTER);
    term.wait_for("Local: box 1", LONG);
    term.press(key::BACK_TAB).press(key::ENTER);
    term.wait_for("Now box", LONG);
    term.type_text("fix the bug in calc.py").press(key::ENTER);
    term.wait_for("Reading 896", LONG);
    scene.shot(&term, "reads-the-prompt");
    std::fs::write(&read, "").unwrap();
    term.wait_for("5.9 tokens/s", LONG);
    scene.shot(&term, "writes-a-call");
    std::fs::write(&called, "").unwrap();
    term.wait_for("the sign is wrong", LONG);
    term.wait_for("5.9 tokens/s", LONG);
    scene.shot(&term, "writes-its-answer");
    std::fs::write(&written, "").unwrap();
    term.wait_for("Worked for", LONG);
    scene.shot(&term, "ended-with-its-speed");
    term.type_text("/model").press(key::ENTER);
    term.wait_for("Local: [box 1]", LONG);
    term.press(key::TAB).press(key::ENTER);
    term.wait_for("This conversation stays lean", LONG);
    scene.shot(&term, "a-hosted-model-in-a-lean-conversation");
    for file in [read, called, written] {
        let _ = std::fs::remove_file(file);
    }
}
