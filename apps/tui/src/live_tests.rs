use std::time::{Duration, Instant};

use crossterm::event::KeyCode;

use super::*;
use crate::style;
use crate::test_support::{call, label, live_area as shown, press, queue, sent, sent_texts, typed};
use protocol::{Event, Pace, Writing};

fn app() -> App {
    App::new(60, 20, vec![("model".into(), "pick the model".into())])
}

#[test]
fn what_the_session_spent_sits_at_the_right_of_the_footer_once_it_spent() {
    let mut app = App::new(80, 20, vec![]);
    let now = Instant::now();
    let footer = |app: &App| {
        shown(app, now)
            .lines()
            .last()
            .unwrap_or_default()
            .to_string()
    };
    assert_eq!(footer(&app), "─".repeat(80), "nothing spent yet");
    let spend80 = "24.1k in · 87% cached · 1.2k out · $0.042";
    let total = protocol::Total {
        input_tokens: 24_100,
        cached_tokens: 21_000,
        output_tokens: 1_200,
        cost: 0.042,
        context_used: 0,
        context_window: 0,
    };
    app.event(Event::Total(total), now);
    assert_eq!(
        footer(&app),
        format!(
            "{}{}",
            " ".repeat(80 - crate::wrap::width(spend80)),
            spend80
        )
    );
    assert_eq!(
        footer(&app).chars().count(),
        80,
        "it ends at the terminal's edge"
    );
    // A narrow terminal keeps the footer's own words.
    app.width = 50;
    assert_eq!(
        footer(&app),
        format!(
            "{}{}",
            " ".repeat(50 - crate::wrap::width(spend80)),
            spend80
        )
    );
}

fn windowed(used: u64, window: u64) -> protocol::Total {
    protocol::Total {
        input_tokens: 9_700_000,
        cached_tokens: 9_021_000,
        output_tokens: 100_500,
        cost: 0.101,
        context_used: used,
        context_window: window,
    }
}

/// The rendered footer starts with `{expected}` and keeps
/// the spend at the right edge of a 156-column terminal.
fn fill_is(app: &App, now: Instant, expected: &str) {
    let line = shown(app, now)
        .lines()
        .last()
        .unwrap_or_default()
        .to_string();
    let spend = "9.7M in · 93% cached · 100.5k out · $0.101";
    assert!(line.starts_with(expected), "{line}");
    assert!(line.ends_with(spend), "{line}");
    assert_eq!(line.chars().count(), 156, "{line}");
}

#[test]
fn the_footer_shows_how_full_the_models_context_window_is_and_updates_live() {
    let mut app = App::new(156, 20, vec![]);
    let now = Instant::now();
    let footer = |app: &App, at| {
        shown(app, at)
            .lines()
            .last()
            .unwrap_or_default()
            .to_string()
    };
    let spend = "9.7M in · 93% cached · 100.5k out · $0.101";
    app.event(Event::Total(windowed(15_700, 983_040)), now);
    assert_eq!(
        footer(&app, now),
        format!("2%/983k{}{spend}", " ".repeat(107))
    );
    app.event(Event::Total(windowed(134_567, 983_040)), now);
    assert_eq!(
        footer(&app, now + Duration::from_millis(100)),
        format!("14%/983k{}{spend}", " ".repeat(106))
    );
}

#[test]
fn the_context_fill_never_exceeds_one_hundred_percent() {
    let mut app = App::new(156, 20, vec![]);
    let now = Instant::now();
    app.event(Event::Total(windowed(1_500_000, 983_040)), now);
    assert_eq!(
        shown(&app, now).lines().last().unwrap_or_default(),
        format!(
            "100%/983k{}9.7M in · 93% cached · 100.5k out · $0.101",
            " ".repeat(105)
        )
    );
}

#[test]
fn the_context_fill_says_a_hundred_percent_for_a_maximum_window() {
    let mut app = App::new(156, 20, vec![]);
    let now = Instant::now();
    app.event(Event::Total(windowed(u64::MAX, u64::MAX)), now);
    fill_is(&app, now, "100%/18446744073709M");
}

#[test]
fn the_context_fill_rounds_the_window_at_k_and_m_boundaries() {
    let cases = [
        (999, "999"),
        (1_000, "1k"),
        (1_499, "1k"),
        (1_500, "2k"),
        (999_499, "999k"),
        (999_500, "1M"),
        (1_000_000, "1M"),
        (1_499_999, "1M"),
        (1_500_000, "2M"),
    ];
    let now = Instant::now();
    let mut app = App::new(156, 20, vec![]);
    for (window, expected) in cases {
        app.event(Event::Total(windowed(0, window)), now);
        fill_is(&app, now, &format!("0%/{expected}"));
    }
}

#[test]
fn the_context_fill_says_the_window_compactly_and_never_warns_of_compaction() {
    let mut app = App::new(156, 20, vec![]);
    let now = Instant::now();
    let spend = "9.7M in · 93% cached · 100.5k out · $0.101";
    app.event(Event::Total(windowed(134_567, 1_000_000)), now);
    assert_eq!(
        shown(&app, now).lines().last().unwrap_or_default(),
        format!("13%/1M{}{spend}", " ".repeat(108))
    );
    app.event(Event::Total(windowed(140_000, 1_000_000)), now);
    assert_eq!(
        shown(&app, now).lines().last().unwrap_or_default(),
        format!("14%/1M{}{spend}", " ".repeat(108))
    );
    app.event(Event::Total(windowed(140_000, 262_144)), now);
    assert_eq!(
        shown(&app, now).lines().last().unwrap_or_default(),
        format!("53%/262k{}{spend}", " ".repeat(106))
    );
    app.event(Event::Total(windowed(140_000, 256_000)), now);
    assert_eq!(
        shown(&app, now).lines().last().unwrap_or_default(),
        format!("55%/256k{}{spend}", " ".repeat(106))
    );
}

#[test]
fn the_context_fill_keeps_the_spend_at_eighty_and_forty_columns() {
    let mut app = App::new(80, 20, vec![]);
    let now = Instant::now();
    let footer = |app: &App| {
        shown(app, now)
            .lines()
            .last()
            .unwrap_or_default()
            .to_string()
    };
    app.event(Event::Total(windowed(15_700, 983_040)), now);
    assert_eq!(
        footer(&app),
        format!(
            "2%/983k{}9.7M in · 93% cached · 100.5k out · $0.101",
            " ".repeat(31)
        )
    );
    assert_eq!(footer(&app).chars().count(), 80);
    app.width = 40;
    assert_eq!(footer(&app), "2%/983k");
}

#[test]
fn working_shows_the_call_its_steps_the_time_and_the_queue() {
    let start = Instant::now();
    let mut app = app();
    app.event(Event::TaskStarted("fix the parser".into()), start);
    let wait = label("Waiting for", "Waited for", "agent scout");
    app.event(call("c1", "agents", &wait), start);
    // What the agent it waits for did, as the server says it under the call (`agents/watch.rs`).
    app.event(Event::Step("scout: Ran cargo test".into()), start);
    // Tab while it works keeps the entry for after the task.
    typed(&mut app, "then update the changelog", start);
    press(&mut app, KeyCode::Tab, start);
    let later = sent(&mut app);
    assert!(later[0].later, "for after the task");
    // The server keeps it, and says so.
    app.event(queue(false, &[], &[&later[0].text], &[]), start);
    insta::assert_snapshot!(shown(&app, start + Duration::from_millis(12_300)), @"
    ⠸ Waiting for agent scout
      └ scout: Ran cargo test

    ⠸ Working (12s · esc stop)
    ⏎ then update the changelog

    ────────────────────────────────────────────────────────────
    ❯ Type a task, / for commands
    ────────────────────────────────────────────────────────────
    ");
}

/// The working line of `app` at `now`.
fn working(app: &App, now: Instant) -> String {
    let screen = shown(app, now);
    let line = screen.lines().find(|line| line.contains("esc stop"));
    line.unwrap_or_default().to_string()
}

#[test]
fn the_working_line_says_how_far_the_model_is_and_how_fast_it_goes() {
    let start = Instant::now();
    let now = start + Duration::from_millis(12_300);
    let mut app = app();
    let paced = |app: &mut App, pace| {
        app.event(Event::Writing(Writing::Pace(pace)), start);
        working(app, now)
    };
    app.event(Event::TaskStarted("fix the parser".into()), start);
    let reading = |read, speed| Pace::Reading {
        prompt: 1480,
        read,
        speed,
    };
    // Too early to say a speed: the row stays as it was.
    let plain = "⠸ Working (12s · esc stop)";
    assert_eq!(paced(&mut app, reading(320, None)), plain);
    assert_eq!(
        paced(&mut app, reading(896, Some(288.4))),
        "⠸ Reading 896 of 1.5k tokens · 290/s (12s · esc stop)"
    );
    // Its first tokens: no speed to say yet.
    let writing = |speed| Pace::Writing { speed };
    assert_eq!(paced(&mut app, writing(None)), plain);
    assert_eq!(
        paced(&mut app, writing(Some(5.86))),
        "⠸ Working (12s · 5.9 tokens/s · esc stop)"
    );
    // The reply over, its call runs: nothing is written, at no speed.
    app.event(Event::Writing(Writing::Over), start);
    assert_eq!(working(&app, now), plain);
    // Asked again, how far it was is void.
    paced(&mut app, reading(896, Some(288.4)));
    app.event(Event::Writing(Writing::Again), start);
    assert_eq!(working(&app, now), plain);
    // Where the row has no room for it, the time and what stops it stay.
    app.width = 40;
    assert_eq!(paced(&mut app, reading(896, Some(288.4))), plain);
}

#[test]
fn a_task_stopped_while_it_was_summed_up_leaves_the_next_one_working() {
    let mut app = app();
    let now = Instant::now();
    app.event(Event::TaskStarted("fix the parser".into()), now);
    app.event(Event::Writing(Writing::SummingUp), now);
    assert!(working(&app, now).contains(SUMMING_UP));
    app.event(crate::test_support::task_ended("interrupted", 900), now);
    app.event(Event::TaskStarted("and the tests".into()), now);
    assert!(!working(&app, now).contains(SUMMING_UP));
}

#[test]
fn slash_lists_the_commands_under_the_prompt() {
    let now = Instant::now();
    let mut app = app();
    typed(&mut app, "/", now);
    insta::assert_snapshot!(shown(&app, now), @"
    ────────────────────────────────────────────────────────────
    ❯ /
    ────────────────────────────────────────────────────────────
      /model      pick the model
    ");
}

#[test]
fn the_quit_hint_goes_once_its_window_has_passed() {
    let now = Instant::now();
    let mut app = app();
    app.input(crate::test_support::ctrl('c'), now);
    assert!(shown(&app, now).contains("ctrl-c again to quit"));
    let later = shown(&app, now + Duration::from_secs(3));
    assert!(!later.contains("ctrl-c again to quit"), "{later}");
}

#[test]
fn what_waits_reads_as_the_transcript_shows_it() {
    let now = Instant::now();
    let mut app = app();
    app.event(Event::TaskStarted("x".into()), now);
    let shift = |code| {
        let key = crossterm::event::KeyEvent::new(code, crossterm::event::KeyModifiers::SHIFT);
        crate::event::Input::Key(key)
    };
    app.input(shift(KeyCode::Up), now);
    // The server keeps them for after the task, behind them what came back from a monitor.
    let sent = sent_texts(&mut app);
    let sent: Vec<&str> = sent.iter().map(String::as_str).collect();
    app.event(queue(false, &[], &sent, &["≋ m · x"]), now);
    let screen = shown(&app, now);
    assert!(!screen.contains('\u{1b}'), "{screen}");
    insta::assert_snapshot!(screen, @"
    ⠋ Working (0s · esc stop)
    ⏎ more reasoning
    ≋ m · x

    ────────────────────────────────────────────────────────────
    ❯ Type a task, / for commands
    ────────────────────────────────────────────────────────────
    ");
}

#[test]
fn esc_closes_the_commands_slash_offers_and_keeps_other_text() {
    let now = Instant::now();
    let mut app = app();
    typed(&mut app, "/mo", now);
    press(&mut app, KeyCode::Esc, now);
    assert_eq!(
        shown(&app, now),
        format!(
            "{rule}\n❯ Type a task, / for commands\n{rule}\n",
            rule = "─".repeat(60)
        )
    );
    // An `@` file list is part of the words: Esc keeps them.
    app.files = crate::mention::Files::with(vec!["src/main.rs".into()]);
    typed(&mut app, "see @sr", now);
    assert!(shown(&app, now).contains("src/main.rs"));
    press(&mut app, KeyCode::Esc, now);
    assert!(shown(&app, now).contains("\n❯ see @sr\n"));
}

#[test]
fn an_agents_name_cannot_reach_the_terminal_from_the_composer() {
    let now = Instant::now();
    let mut app = app();
    let name = "sc\u{1b}]0;x\u{7}out".to_string();
    app.event(
        Event::Started {
            id: "s1".into(),
            name,
        },
        now,
    );
    app.show("s1");
    let screen = shown(&app, now);
    assert!(screen.contains("❯ Viewing agent sc"), "{screen}");
    assert!(!screen.contains('\u{1b}'), "{screen:?}");
}

#[test]
fn the_footer_counts_the_commands_and_monitors_the_session_shown_runs_in_the_background() {
    let mut app = app();
    let now = Instant::now();
    let row = |id: &str, kind| protocol::JobRow {
        id: id.into(),
        name: id.into(),
        kind,
        detail: "x".into(),
        until_at: Some(u64::MAX),
        next: None,
        events: 0,
        ended: None,
    };
    let footer = |app: &App| {
        let (lines, _) = render(app, now);
        (lines.iter().map(style::plain))
            .find(|line| {
                line.starts_with("2 shells") || line.starts_with("1 monitor") || line.is_empty()
            })
            .unwrap_or_default()
    };
    assert_eq!(footer(&app), "");
    let rows = vec![
        row("a", protocol::JobKind::Shell),
        row("b", protocol::JobKind::Shell),
        row("c", protocol::JobKind::Monitor),
        row("d", protocol::JobKind::Schedule),
    ];
    app.event(Event::Jobs(rows), now);
    assert_eq!(footer(&app), "2 shells, 1 monitor");
    app.event(Event::Jobs(vec![row("c", protocol::JobKind::Monitor)]), now);
    assert_eq!(footer(&app), "1 monitor");
}

#[test]
fn an_agents_steps_are_not_said_under_a_command_that_is_not_its() {
    let now = Instant::now();
    let mut app = app();
    app.event(Event::TaskStarted("go".into()), now);
    app.event(call("c1", "bash", &label("Running", "Ran", "make")), now);
    app.event(Event::Step("scout: Ran cargo test".into()), now);
    let screen = shown(&app, now);
    assert!(
        screen.contains("Running make") && !screen.contains("scout"),
        "{screen}"
    );
}
