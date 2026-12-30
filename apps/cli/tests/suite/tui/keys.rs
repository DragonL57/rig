//! The terminal's keys: read as they come, by a thread that sleeps until they do, and handed to
//! the person's editor while it runs.

use super::LONG;
use crate::common::model::{Model, Reply, said};
use crate::common::term::{Term, key};

/// The key reader waits on the terminal, not on a clock (ARCHITECTURE.md R9): while nobody types,
/// its thread does not wake. Its wakes are counted by the system (Linux's `/proc`).
#[cfg(target_os = "linux")]
#[test]
fn the_key_reader_sleeps_while_nobody_types() {
    let model = Model::start(vec![]);
    let term = Term::start(&model, &[]);
    let tasks = std::path::PathBuf::from(format!("/proc/{}/task", term.pid()));
    let named = |task: &std::path::PathBuf| {
        std::fs::read_to_string(task.join("comm")).is_ok_and(|name| name.trim() == "rig-keys")
    };
    let reader = (std::fs::read_dir(tasks).unwrap().flatten())
        .map(|task| task.path())
        .find(named)
        .expect("the key reader's thread");
    let woken = || {
        let status = std::fs::read_to_string(reader.join("status")).unwrap();
        let line = status
            .lines()
            .find_map(|l| l.strip_prefix("voluntary_ctxt_switches:"));
        line.unwrap().trim().parse::<u64>().unwrap()
    };
    let before = woken();
    #[expect(
        clippy::disallowed_methods,
        reason = "the idle time whose wakes are counted"
    )]
    std::thread::sleep(std::time::Duration::from_secs(1));
    let woke = woken() - before;
    assert!(
        woke <= 2,
        "the key reader woke {woke} times in an idle second"
    );
}

/// Ctrl+G hands the terminal to `$EDITOR`: what is typed while it runs is the editor's, and what
/// it saved comes back to the composer.
#[test]
fn the_editor_has_the_keys_while_it_runs() {
    let model = Model::start(vec![]);
    let place = std::env::temp_dir().join(format!("rig-editor-{}", std::process::id()));
    std::fs::create_dir_all(&place).unwrap();
    let editor = place.join("editor.sh");
    let script =
        "#!/bin/sh\nprintf 'EDITING\\n'\nIFS= read -r line\nprintf '%s' \"$line\" > \"$1\"\n";
    std::fs::write(&editor, script).unwrap();
    let mode = <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o755);
    std::fs::set_permissions(&editor, mode).unwrap();
    let mut term = Term::spawn(&model, &[], &[("VISUAL", editor.to_str().unwrap())]);
    term.wait_for("❯", LONG);
    term.press(key::CTRL_G);
    term.wait_for("EDITING", LONG);
    term.type_text("from the editor").press(key::ENTER);
    term.wait_for("❯ from the editor", LONG);
    let _ = std::fs::remove_dir_all(place);
}

/// Handing the terminal to `$EDITOR` clears it, but not the transcript: what was answered still
/// belongs to the session and must be drawn again when the editor gives the keys back.
#[test]
fn the_editor_keeps_the_transcript_on_screen() {
    let model = Model::start(vec![Reply::done("The earlier answer stays.")]);
    let place = std::env::temp_dir().join(format!("rig-editor-keep-{}", std::process::id()));
    std::fs::create_dir_all(&place).unwrap();
    let editor = place.join("editor.sh");
    std::fs::write(
        &editor,
        "#!/bin/sh\nprintf 'EDITING\\n'\nIFS= read -r line\nprintf '%s' \"$line\" > \"$1\"\n",
    )
    .unwrap();
    let mode = <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o755);
    std::fs::set_permissions(&editor, mode).unwrap();
    let mut term = Term::spawn(&model, &[], &[("VISUAL", editor.to_str().unwrap())]);
    term.type_text("ask something").press(key::ENTER);
    term.wait_for("The earlier answer stays.", LONG);
    term.press(key::CTRL_G);
    term.wait_for("EDITING", LONG);
    term.type_text("from the editor").press(key::ENTER);
    let screen = term.wait_for("❯ from the editor", LONG);
    assert!(
        screen.contains("The earlier answer stays."),
        "the transcript survived Ctrl+G: {screen}"
    );
    let _ = std::fs::remove_dir_all(place);
}

/// Notepad ends its lines with a carriage return and a line feed: the prompt takes them as lines.
#[test]
fn what_an_editor_saved_with_windows_line_endings_is_plain_lines_in_the_prompt() {
    let model = Model::start(vec![Reply::done("Read.")]);
    let place = std::env::temp_dir().join(format!("rig-editor-crlf-{}", std::process::id()));
    std::fs::create_dir_all(&place).unwrap();
    let editor = place.join("editor.sh");
    std::fs::write(&editor, "#!/bin/sh\nprintf 'one\\r\\ntwo\\r\\n' > \"$1\"\n").unwrap();
    let mode = <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o755);
    std::fs::set_permissions(&editor, mode).unwrap();
    let mut term = Term::spawn(&model, &[], &[("VISUAL", editor.to_str().unwrap())]);
    term.wait_for("❯", LONG);
    term.press(key::CTRL_G);
    term.wait_for("❯ one", LONG);
    term.press(key::ENTER);
    term.wait_for("Worked for", LONG);
    let sent = model.requests()[0].to_string();
    assert!(
        sent.contains(r"one\ntwo") && !sent.contains(r"\r"),
        "{sent}"
    );
    let _ = std::fs::remove_dir_all(place);
}

#[test]
fn a_file_dropped_before_the_words_is_sent_as_its_path() {
    // The bug: the path in the mark's place read as a command, and no task ran.
    let model = Model::start(vec![Reply::done("Summed up.")]);
    let mut term = Term::start(&model, &[]);
    let file = term.file("notes.md");
    std::fs::write(&file, "notes").unwrap();
    // A terminal ends the path it writes with a space.
    term.press(&format!("\x1b[200~{} \x1b[201~", file.display()));
    term.wait_for("[file: notes.md]", LONG);
    term.type_text("summarise this").press(key::ENTER);
    term.wait_for("Summed up.", LONG);
    let asked = said(&model, 0);
    assert!(
        asked.contains(&format!("{} summarise this", file.display())),
        "{asked}"
    );
}
