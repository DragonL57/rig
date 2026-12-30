//! Scrolling the transcript in the interface's own viewport, while work runs and while idle.

use std::time::Duration;

use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

use super::LONG;

/// SGR mouse wheel up (button 64) and down (button 65), as a terminal reports them.
const WHEEL_UP: &str = "\x1b[<64;5;5M";
const WHEEL_DOWN: &str = "\x1b[<65;5;5M";
/// The terminal rows above the live area in an 80 by 20 window (the answer's viewport).
const CONTENT: usize = 14;
/// A drag from the first content cell to the last cell of row 13, as SGR mouse events.
const DRAG: &str = "\x1b[<0;1;1M\x1b[<32;80;14M\x1b[<0;80;14m";

/// Which cells are in reverse video, by row and column.
///
/// The gallery's picture draws a background rectangle for every cell whose pen has a paper
/// colour. No span in this test's answer sets a background, so those rectangles are exactly the
/// reverse-video cells; reading the picture keeps the test on the harness's public surface.
fn inverse_cells(term: &Term) -> Vec<Vec<bool>> {
    let svg = term.svg();
    let mut cells = vec![vec![false; 80]; 20];
    let number = |rect: &str, name: &str| -> Option<f64> {
        let from = rect.find(&format!("{name}=\""))? + name.len() + 2;
        let to = rect.get(from..)?.find('"')? + from;
        rect.get(from..to)?.parse().ok()
    };
    for rect in svg.split("<rect ") {
        if !rect.contains(r#"height="20""#) || !rect.contains("fill=") {
            continue;
        }
        let (Some(x), Some(y), Some(width)) =
            (number(rect, "x"), number(rect, "y"), number(rect, "width"))
        else {
            continue;
        };
        // The picture writes whole cell counts as decimals.
        let cell = |value: f64| -> usize { value.round().to_string().parse().unwrap_or(0) };
        let row = cell((y - 16.0) / 20.0);
        let col = cell((x - 16.0) / 8.43);
        let run = cell(width / 8.43);
        if let Some(row) = cells.get_mut(row) {
            for at in col..col.saturating_add(run).min(row.len()) {
                row[at] = true;
            }
        }
    }
    cells
}

#[test]
fn scrolling_up_and_down_works_once_the_task_is_idle() {
    let answer: Vec<String> = (1..=60)
        .map(|n| format!("Paragraph {n} of the answer."))
        .collect();
    let answer = answer.join("\n\n");
    let model = Model::start(vec![Reply::done(&answer)]);
    let mut term = Term::sized(&model, &[], (80, 20));
    term.type_text("write a long answer").press(key::ENTER);
    term.wait_for("Paragraph 60 of the answer.", LONG);
    let screen = term.wait_for("Worked for", LONG);
    assert!(
        !screen.contains("Paragraph 1 of the answer."),
        "the top is off screen: {screen}"
    );

    term.press(&WHEEL_UP.repeat(50));
    let screen = term.wait_for("Paragraph 1 of the answer.", Duration::from_secs(3));
    assert!(
        !screen.contains("Paragraph 60 of the answer."),
        "scrolled up, the bottom is off screen: {screen}"
    );

    term.press(&WHEEL_DOWN.repeat(50));
    let screen = term.wait_for("Paragraph 60 of the answer.", Duration::from_secs(3));
    assert!(
        !screen.contains("Paragraph 1 of the answer."),
        "scrolled back down, the top is off screen: {screen}"
    );

    term.press(&WHEEL_UP.repeat(50));
    let screen = term.wait_for("Paragraph 1 of the answer.", Duration::from_secs(3));
    assert!(
        !screen.contains("Paragraph 60 of the answer."),
        "scrolling up again works: {screen}"
    );

    // Typing while scrolled up redraws the live area without jumping to the bottom.
    term.type_text("a draft");
    let screen = term.screen();
    assert!(
        screen.contains("Paragraph 1 of the answer.") && screen.contains("a draft"),
        "the viewport stays while the composer changes: {screen}"
    );
    assert!(
        !screen.contains("Paragraph 60 of the answer."),
        "typing does not auto-scroll: {screen}"
    );

    // Copying a selection while scrolled up keeps the transcript whole.
    let row = screen
        .lines()
        .position(|line| line.contains("Paragraph 1 of the answer."))
        .unwrap()
        + 1;
    let start = screen
        .lines()
        .nth(row - 1)
        .unwrap()
        .find("Paragraph")
        .unwrap();
    term.press(&format!(
        "\x1b[<0;{};{row}M\x1b[<32;{};{row}M\x1b[<0;{};{row}m",
        start + 1,
        start + 10,
        start + 10
    ));
    assert!(term.has_inverse(), "the selection is highlighted");
    term.press(key::CTRL_C);
    term.press(&WHEEL_DOWN.repeat(50));
    let screen = term.wait_for("Copied the selection", Duration::from_secs(3));
    assert!(
        screen.contains("Paragraph 60 of the answer."),
        "the bottom is still there after copying: {screen}"
    );
    assert!(
        !screen.contains("Paragraph 1 of the answer."),
        "the bottom is still there after copying: {screen}"
    );
    term.press(&WHEEL_UP.repeat(50));
    let screen = term.wait_for("Paragraph 1 of the answer.", Duration::from_secs(3));
    assert!(
        !screen.contains("Paragraph 60 of the answer."),
        "the top can be reached after copying: {screen}"
    );
}

#[test]
fn dragging_across_wrapped_paragraphs_highlights_and_copies_every_selected_row() {
    let answer: Vec<String> = (1..=24)
        .map(|n| {
            format!(
                "**Paragraph {n}.** The `answer_line_{n}` wraps across several columns of the \
                 transcript and keeps going until the row is full."
            )
        })
        .collect();
    let answer = answer.join("\n\n");
    let model = Model::start(vec![Reply::done(&answer)]);
    let mut term = Term::sized(&model, &[], (80, 20));
    term.type_text("write a long answer").press(key::ENTER);
    term.wait_for("Paragraph 24.", LONG);
    let screen = term.wait_for("Worked for", LONG);
    assert!(
        !screen.contains("Paragraph 1."),
        "the top is off screen: {screen}"
    );
    // A draft shows that copying did not act like Ctrl-C on the prompt.
    term.type_text("a draft");
    let screen = term.screen();
    let visible: Vec<&str> = screen.lines().take(CONTENT).collect();
    let visible_chars: usize = visible.iter().map(|line| line.chars().count()).sum();

    term.press(DRAG);
    let inverse = inverse_cells(&term);
    let mut missing = vec![];
    for (row, text) in visible.iter().enumerate().take(CONTENT - 1) {
        for (col, c) in text.chars().enumerate() {
            if !c.is_whitespace()
                && !inverse
                    .get(row)
                    .is_some_and(|r| r.get(col).copied() == Some(true))
            {
                missing.push((row, col, c));
            }
        }
    }
    for (col, c) in visible
        .get(CONTENT - 1)
        .unwrap_or(&"")
        .chars()
        .enumerate()
        .take(79)
    {
        if !c.is_whitespace()
            && !inverse
                .get(CONTENT - 1)
                .is_some_and(|r| r.get(col).copied() == Some(true))
        {
            missing.push((CONTENT - 1, col, c));
        }
    }
    assert!(
        missing.is_empty(),
        "every selected cell must be highlighted; missing {} of them, starting with {missing:?}:\n{screen}",
        missing.len()
    );
    assert!(
        inverse
            .iter()
            .skip(CONTENT)
            .all(|row| row.iter().all(|c| !c)),
        "the live area must not be highlighted"
    );

    term.press(key::CTRL_C);
    let screen = term.wait_for("Copied the selection", Duration::from_secs(3));
    let count: usize = screen
        .lines()
        .find(|line| line.contains("Copied the selection"))
        .and_then(|line| line.split('(').nth(1))
        .and_then(|line| line.split(" characters").next())
        .and_then(|line| line.parse().ok())
        .unwrap_or(0);
    assert!(
        count >= visible_chars.saturating_sub(2),
        "the whole selection was copied ({count} characters, {visible_chars} visible):\n{screen}"
    );
    assert!(screen.contains("a draft"), "the draft was kept: {screen}");
    assert!(
        !screen.contains("ctrl-c again to quit"),
        "Ctrl-C copied instead of stopping: {screen}"
    );

    term.press(key::ESC);
    assert!(!term.has_inverse(), "Esc clears the selection");
    term.press(DRAG);
    assert!(term.has_inverse(), "a second drag selects again");
    term.press("\x1b[<0;1;2M\x1b[<0;1;2m");
    assert!(
        !term.has_inverse(),
        "clicking elsewhere clears the selection"
    );
}
