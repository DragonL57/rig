//! What the prompt does as it is typed in: files after `@`, an earlier entry searched for, words
//! selected, pastes, what a command printed folded and opened, several questions at once, and
//! another session's question.

use serde_json::json;

use super::{LONG, Scene, settle, until_file};
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn typing() {
    let mut scene = Scene::new("typing");
    let model = Model::start(vec![
        Reply::done("It adds two numbers."),
        Reply::done("One test."),
    ]);
    let mut term = Term::start(&model, &[]);
    for name in ["calc.py", "test_calc.py", "README.md"] {
        std::fs::write(term.file(name), "").unwrap();
    }
    term.type_text("what does calc.py do?").press(key::ENTER);
    term.wait_for("Worked for", LONG);
    term.type_text("how is it tested?").press(key::ENTER);
    term.wait_for("One test.", LONG);
    term.type_text("look at @ca");
    term.wait_for("test_calc.py", LONG);
    scene.shot(&term, "files");
    term.press(key::TAB);
    scene.shot(&term, "file-chosen");
    term.press(key::SELECT_WORD);
    scene.shot(&term, "word-selected");
    term.press(key::CTRL_C);
    term.type_text("calc").press(key::CTRL_R);
    scene.shot(&term, "earlier-entry-searched");
    term.press(key::CTRL_C);
    term.type_text("run ");
    term.press("\x1b[200~cargo test -p tui\x1b[201~");
    scene.shot(&term, "pasted-short");
    term.press(key::CTRL_C);
    let lines = "a pasted line\n".repeat(40);
    // In one write, as a terminal hands a paste over.
    term.press(&format!("\x1b[200~{lines}\x1b[201~"));
    scene.shot(&term, "pasted-long");
    // Not `/copy`: it would write into the clipboard of whoever draws the gallery.
}

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn output() {
    let mut scene = Scene::new("output");
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": "seq -f 'test %g ... ok' 24"})),
        Reply::done("All 24 pass."),
    ]);
    let mut term = Term::start(&model, &[]);
    term.type_text("run the tests").press(key::ENTER);
    term.wait_for("All 24 pass.", LONG);
    scene.shot(&term, "folded");
    term.press(key::CTRL_O);
    term.wait_for("test 12 ... ok", LONG);
    scene.shot(&term, "opened");
}

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn asking() {
    let mut scene = Scene::new("asking");
    let option =
        |label: &str, description: &str| json!({"label": label, "description": description});
    let ask = json!({"questions": [
        {"id": "db", "header": "Storage", "question": "Where does it keep its rows?",
            "options": [
                option("SQLite", "One file, `app.db`, beside the binary."),
                option("Postgres", "A server; the address in `DATABASE_URL`."),
            ]},
        {"id": "parts", "header": "Parts", "question": "Which parts does `api` need?",
            "multiple": true,
            "options": [
                option("Sign-in", "Accounts and sessions."),
                option("Search", "Over titles and text."),
                option("Export", "To CSV."),
            ]},
    ]});
    let model = Model::start(vec![
        Reply::only_for(
            "zzfirst",
            Reply::call("bash", json!({"command": until_file("go")})),
        ),
        Reply::only_for("zzfirst", Reply::call("ask", ask)),
        Reply::only_for("zzfirst", Reply::done("SQLite, with sign-in and search.")),
        Reply::only_for("zzsecond", Reply::done("Nothing to do here.")),
    ]);
    let mut term = Term::start(&model, &[]);
    term.type_text("zzfirst plan the service").press(key::ENTER);
    term.wait_for("Running for i in", LONG);
    term.type_text("/new").press(key::ENTER);
    term.wait_for("Type a task", LONG);
    term.type_text("zzsecond look around").press(key::ENTER);
    term.wait_for("Nothing to do here.", LONG);
    scene.shot(&term, "another-session-works");
    std::fs::write(term.file("go"), "").unwrap();
    term.wait_for("Where does it keep", LONG);
    scene.shot(&term, "another-session-asks");
    settle();
    term.press(key::ENTER);
    term.wait_for("Which parts", LONG);
    settle();
    term.press(" ").press(key::DOWN).press(" ");
    scene.shot(&term, "several-chosen");
    term.press(key::ENTER);
    term.wait_for("finished", LONG);
    scene.shot(&term, "another-session-finished");
    term.press(key::LEFT);
    term.wait_for("Sessions in this project", LONG);
    scene.shot(&term, "sessions");
}
