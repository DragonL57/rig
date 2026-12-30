//! Quitting at the empty prompt: Ctrl-D, or Ctrl-C twice, leaves no prompt row behind.

use std::time::Duration;

use crate::common::eventually;
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test gives a late row the time to be drawn: there is no event to wait on"
)]
fn quitting_leaves_no_prompt_row_on_the_screen() {
    for keys in [&[key::CTRL_D][..], &[key::CTRL_C, key::CTRL_C]] {
        let model = Model::start(vec![]);
        let mut term = Term::start(&model, &[]);
        for pressed in keys {
            term.press(pressed);
        }
        let gone = || (!term.screen().contains('❯')).then_some(());
        let _ = eventually(Duration::from_secs(5), Duration::from_millis(50), gone);
        std::thread::sleep(Duration::from_millis(300));
        let screen = term.screen();
        assert!(!screen.contains('❯'), "{keys:?} left:\n{screen}");
    }
}

#[test]
fn killed_or_hung_up_on_it_gives_the_terminal_back() {
    for signal in [libc::SIGTERM, libc::SIGHUP] {
        let model = Model::start(vec![]);
        let mut term = Term::start(&model, &[]);
        assert!(!term.cooked(), "the interface has the terminal raw");
        term.signal(signal);
        assert!(
            term.exited(super::LONG).is_some(),
            "signal {signal} did not end it"
        );
        assert!(term.cooked(), "signal {signal} left the terminal raw");
    }
}

/// A stray press and release on the second cell of a wide character once copied one character with
/// nothing highlighted, trapping Ctrl-C in a copy loop.
#[test]
fn a_stray_click_on_a_wide_character_does_not_steal_ctrl_c() {
    let model = Model::start(vec![Reply::done("Here is 中a in the answer.")]);
    let mut term = Term::start(&model, &[]);
    term.type_text("write an answer").press(key::ENTER);
    let screen = term.wait_for("Worked for", super::LONG);
    // SGR coordinates are one-based; the second display cell of `中` is one past its first.
    let click = screen
        .lines()
        .enumerate()
        .find_map(|(row, line)| line.find('中').map(|col| (col + 2, row + 1)));
    assert!(
        click.is_some(),
        "the wide character is on screen:\n{screen}"
    );
    if let Some((col, row)) = click {
        term.press(&format!("\x1b[<0;{col};{row}M\x1b[<0;{col};{row}m"));
    }
    assert!(!term.has_inverse(), "a stray click selects nothing");
    term.press(key::CTRL_C).press(key::CTRL_C);
    assert!(
        term.exited(super::LONG).is_some(),
        "Ctrl-C quit after the stray click:\n{}",
        term.screen()
    );
    assert!(
        !term.screen().contains("Copied the selection"),
        "no phantom character was copied:\n{}",
        term.screen()
    );
}

/// Ctrl-C clears a draft first, and a second Ctrl-C confirms the quit.
#[test]
fn ctrl_c_clears_a_draft_then_a_second_confirms_quit() {
    let model = Model::start(vec![]);
    let mut term = Term::start(&model, &[]);
    term.type_text("a draft to clear");
    term.press(key::CTRL_C);
    let screen = term.wait_for("ctrl-c again to quit", super::LONG);
    assert!(
        !screen.contains("a draft to clear"),
        "the draft was cleared:\n{screen}"
    );
    assert!(
        screen.contains('❯'),
        "rig has not quit on the first Ctrl-C:\n{screen}"
    );
    term.press(key::CTRL_C);
    assert!(term.exited(super::LONG).is_some(), "the second Ctrl-C quit");
}

/// A drag across blank cells selects no characters and must not trap Ctrl-C.
#[test]
fn a_blank_drag_does_not_steal_ctrl_c() {
    let model = Model::start(vec![Reply::done("First paragraph.\n\nSecond paragraph.")]);
    let mut term = Term::start(&model, &[]);
    term.type_text("write two paragraphs").press(key::ENTER);
    let screen = term.wait_for("Worked for", super::LONG);
    let rows: Vec<&str> = screen.lines().collect();
    let blank = rows
        .iter()
        .position(|line| line.contains("First paragraph."))
        .and_then(|first| {
            (rows
                .get(first + 2)
                .is_some_and(|line| line.contains("Second paragraph.")))
            .then(|| u16::try_from(first + 2).ok())
            .flatten()
        });
    assert!(blank.is_some(), "the separator row is on screen:\n{screen}");
    if let Some(row) = blank {
        term.press(&format!(
            "\x1b[<0;1;{row}M\x1b[<32;10;{row}M\x1b[<0;10;{row}m"
        ));
    }
    assert!(!term.has_inverse(), "no blank cells are highlighted");
    term.press(key::CTRL_C).press(key::CTRL_C);
    assert!(
        term.exited(super::LONG).is_some(),
        "Ctrl-C quit after the blank drag:\n{}",
        term.screen()
    );
    assert!(
        !term.screen().contains("Copied the selection"),
        "nothing was copied:\n{}",
        term.screen()
    );
}
