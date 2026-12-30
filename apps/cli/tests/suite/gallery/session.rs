//! The session around the tasks: the first screen, the commands, the pickers, another session,
//! a rewind, and the same screens in a narrow terminal.

use super::{LONG, Scene};
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn session() {
    let mut scene = Scene::new("session");
    let model = Model::titling(
        vec![
            Reply::done("`calc.py` holds one function, `add`."),
            Reply::done("Yes: one test."),
        ],
        "What calc.py holds",
    );
    let mut term = Term::start(&model, &[]);
    scene.shot(&term, "first-screen");
    term.type_text("/");
    scene.shot(&term, "commands");
    term.type_text("mo");
    scene.shot(&term, "commands-narrowed");
    term.press(key::ESC).press(key::CTRL_C);
    term.type_text("what does calc.py hold?").press(key::ENTER);
    term.wait_for("Worked for", LONG);
    term.type_text("is it tested?").press(key::ENTER);
    term.wait_for("Yes: one test.", LONG);
    term.wait_for("Worked for", LONG);
    scene.shot(&term, "two-tasks");
    // (the command, what it shows, the picture, whether it opens a list Esc closes)
    for (command, shown, name, list) in [
        ("/status", "workspace", "status", false),
        ("/usage", "by model", "usage", false),
        ("/mode", "plan", "modes", false),
        ("/diff", "", "diff", false),
        ("/model", "Search", "model-picker", true),
        ("/login", "Search", "login", true),
        ("/autocompact", "enter apply", "autocompact", true),
    ] {
        term.type_text(command).press(key::ENTER);
        term.wait_for(shown, LONG);
        scene.shot(&term, name);
        if list {
            term.press(key::ESC);
            term.wait_for("Type a task", LONG);
        }
    }
    term.press(key::BACK_TAB);
    term.wait_for("plan mode", LONG);
    scene.shot(&term, "plan-mode");
    term.press(key::ESC).press(key::ESC);
    term.wait_for("Rewind the conversation to before", LONG);
    scene.shot(&term, "rewind");
    term.press(key::ESC);
    term.type_text("/new").press(key::ENTER);
    term.press(key::LEFT);
    term.wait_for("Sessions in this project", LONG);
    scene.shot(&term, "sessions");
    term.press(key::ESC);
    term.type_text("/help").press(key::ENTER);
    term.wait_for("Keys", LONG);
    scene.shot(&term, "help");
    term.type_text("/nope").press(key::ENTER);
    term.wait_for("unknown command", LONG);
    term.type_text(
        "a long line typed into the prompt, which goes on past the edge of the \
        terminal and wraps under itself, as a pasted paragraph does",
    );
    scene.shot(&term, "unknown-command-and-a-long-entry");
    term.press(key::CTRL_C);
    term.wait_for("again to quit", LONG);
    scene.shot(&term, "ctrl-c-once");
}

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn many_sessions() {
    let mut scene = Scene::new("many-sessions");
    let mut term = Term::after(&Model::start(vec![]), 32);
    term.press(key::LEFT);
    term.wait_for("Earlier", LONG);
    scene.shot(&term, "sessions");
    for _ in 0..20 {
        term.press(key::DOWN);
    }
    term.wait_for("… 12 older sessions", LONG);
    scene.shot(&term, "sessions-end");
}

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn narrow() {
    let mut scene = Scene::new("narrow");
    for (cols, name) in [(80, "80"), (60, "60"), (40, "40")] {
        let model = Model::start(vec![Reply::done(
            "Done.\n\n| File | Purpose | Note |\n| --- | --- | --- |\n\
             | `calc.py` | the `add` helper | fixed today, it subtracted |\n\
             | `test_calc.py` | its test | passes now |\n\n- one\n  - nested under one\n- two",
        )]);
        let mut term = Term::sized(&model, &[], (cols, 36));
        scene.shot(&term, &format!("{name}-first-screen"));
        term.type_text("list the files with a note on each")
            .press(key::ENTER);
        term.wait_for("Worked for", LONG);
        scene.shot(&term, &format!("{name}-answer"));
        term.type_text("/usage").press(key::ENTER);
        term.wait_for("dearest", LONG);
        scene.shot(&term, &format!("{name}-usage"));
        term.type_text("/");
        scene.shot(&term, &format!("{name}-commands"));
        term.press(key::ESC).press(key::CTRL_C);
        term.type_text("/autocompact").press(key::ENTER);
        term.wait_for("enter apply", LONG);
        term.press(key::RIGHT).press(key::RIGHT);
        scene.shot(&term, &format!("{name}-autocompact"));
    }
}

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn context_fill() {
    let mut scene = Scene::new("context-fill");
    for (cols, name) in [(156, "wide"), (80, "80")] {
        let model = Model::start(vec![Reply::done("Done.")]);
        let mut term = Term::sized(&model, &[], (cols, 24));
        term.type_text("what does calc.py hold?").press(key::ENTER);
        term.wait_for("%/1M", LONG);
        term.wait_for("Worked for", LONG);
        scene.shot(&term, name);
    }
}

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn selection() {
    let mut scene = Scene::new("selection");
    let model = Model::start(vec![Reply::done(
        "**Hash maps** hash each key.\n\n| Key | Bucket |\n| --- | --- |\n| `a` | 3 |\n",
    )]);
    let mut term = Term::start(&model, &[]);
    term.type_text("explain hash maps").press(key::ENTER);
    let screen = term.wait_for("Bucket", LONG);
    let row = screen
        .lines()
        .position(|line| line.contains("Hash maps hash each key."))
        .unwrap()
        + 1;
    let drag = format!("\x1b[<0;1;{row}M\x1b[<32;24;{row}M\x1b[<0;24;{row}m");
    term.press(&drag);
    scene.shot(&term, "selected");
    term.press(key::CTRL_C);
    term.wait_for("Copied the selection", LONG);
    scene.shot(&term, "copied");
}
