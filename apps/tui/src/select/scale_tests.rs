use std::time::Instant;

use crossterm::event::KeyCode;
use protocol::{Asked, Reply};

use crate::app::App;
use crate::test_support::{Term, key, replies};

fn sizes(width: usize, marked: usize) -> App {
    let stop = |label: &str| (label.to_string(), format!("Compacts at {label} tokens"));
    let stops = [
        "auto", "50k", "100k", "150k", "200k", "300k", "400k", "500k", "600k", "700k", "800k",
        "900k", "most",
    ];
    let mut app = App::new(width, 40, vec![]);
    let asked = Asked::Scale {
        title: "Auto-compact".into(),
        notes: vec!["What it is.".into()],
        stops: stops.map(stop).to_vec(),
        marked: Some(marked),
        ways: [
            ("trim", "Old outputs go first."),
            ("summary", "The model sums up."),
        ]
        .map(|(name, does)| (name.to_string(), does.to_string()))
        .to_vec(),
        way: Some(0),
    };
    app.asked(1, "", asked, Instant::now());
    app
}

fn press(app: &mut App, codes: &[KeyCode]) {
    for code in codes {
        app.input(key(*code), Instant::now());
    }
}

fn screen(app: &mut App) -> String {
    Term::new(app).draw(app, Instant::now())
}

/// The column of the scale's marker, and the columns the word `stop` takes under it.
fn marker(shown: &str, stop: &str) -> (usize, std::ops::Range<usize>) {
    let rows: Vec<&str> = shown.lines().collect();
    let at = rows.iter().position(|row| row.contains('▲')).unwrap();
    let before = |row: &str, needle: &str| row.split(needle).next().unwrap().chars().count();
    let start = before(rows[at + 1], stop);
    (before(rows[at], "▲"), start..start + stop.len())
}

#[test]
fn arrows_move_the_marker_along_the_scale_and_stop_at_its_ends() {
    let mut app = sizes(90, 0);
    let shown = screen(&mut app);
    assert!(shown.contains("What it is."), "{shown}");
    assert!(shown.contains("Compacts at auto tokens"), "{shown}");
    assert!(
        shown.contains("←→ window · ↑↓ way · enter apply · esc cancel"),
        "{shown}"
    );
    press(&mut app, &[KeyCode::Left]);
    assert!(screen(&mut app).contains("Compacts at auto tokens"));
    press(&mut app, &[KeyCode::Right; 4]);
    let shown = screen(&mut app);
    assert!(shown.contains("Compacts at 200k tokens"), "{shown}");
    let (at, word) = marker(&shown, "200k");
    assert!(word.contains(&at), "{at} not over {word:?}\n{shown}");
    press(&mut app, &[KeyCode::End, KeyCode::Right]);
    let shown = screen(&mut app);
    assert!(shown.contains("Compacts at most tokens"), "{shown}");
}

#[test]
fn a_digit_picks_nothing_and_a_letter_searches_nothing() {
    let mut app = sizes(90, 2);
    press(&mut app, &[KeyCode::Char('1'), KeyCode::Char('a')]);
    let shown = screen(&mut app);
    assert!(shown.contains("Compacts at 100k tokens"), "{shown}");
    assert!(!shown.contains("Search"), "{shown}");
}

#[test]
fn a_terminal_too_narrow_for_the_scale_shows_the_size_alone() {
    let mut app = sizes(40, 0);
    press(&mut app, &[KeyCode::Right]);
    let shown = screen(&mut app);
    assert!(shown.contains("← Compacts at 50k tokens →"), "{shown}");
    assert!(!shown.contains('▲'), "{shown}");
}

/// The rows of the screen that hold `needle`, without what stands before them.
fn row<'a>(shown: &'a str, needle: &str) -> &'a str {
    let mut rows = shown.lines().filter(|row| row.contains(needle));
    rows.next()
        .unwrap_or_else(|| panic!("no {needle}\n{shown}"))
        .trim_end()
}

#[test]
fn every_way_is_shown_with_what_it_does_and_the_one_taken_is_marked() {
    let mut app = sizes(90, 2);
    let shown = screen(&mut app);
    assert_eq!(
        row(&shown, "Old outputs go first."),
        "  ❯ trim     Old outputs go first."
    );
    assert_eq!(
        row(&shown, "The model sums up."),
        "    summary  The model sums up."
    );
    // Up and down take another, and stop at the ends, as in any list; the size stays.
    press(&mut app, &[KeyCode::Up, KeyCode::Down, KeyCode::Down]);
    let shown = screen(&mut app);
    assert_eq!(
        row(&shown, "Old outputs go first."),
        "    trim     Old outputs go first."
    );
    assert_eq!(
        row(&shown, "The model sums up."),
        "  ❯ summary  The model sums up."
    );
    assert!(shown.contains("Compacts at 100k tokens"), "{shown}");
    press(&mut app, &[KeyCode::Up]);
    assert!(row(&screen(&mut app), "trim").starts_with("  ❯ trim"));
    // Tab goes round them, and enter takes the stop with the way.
    press(
        &mut app,
        &[KeyCode::BackTab, KeyCode::Right, KeyCode::Enter],
    );
    assert_eq!(replies(&mut app), [(1, Reply::Adjusted(Some((3, 1))))]);
}

#[test]
fn in_a_narrow_terminal_what_a_way_does_goes_on_under_itself() {
    let mut app = sizes(24, 0);
    let shown = screen(&mut app);
    let rows: Vec<&str> = shown.lines().map(str::trim_end).collect();
    let at = rows
        .iter()
        .position(|row| row.starts_with("  ❯ trim"))
        .unwrap();
    assert_eq!(rows[at], "  ❯ trim     Old outputs");
    assert_eq!(rows[at + 1], "             go first.");
}
