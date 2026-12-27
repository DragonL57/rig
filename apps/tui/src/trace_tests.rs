use std::path::Path;

use protocol::{End, Event};

use super::*;
use crate::test_support::{self, done, ran, result, task_ended};

/// A call of `bash` running `command`, and its result: it printed nothing.
fn call(command: &str) -> [Event; 2] {
    let label = ran(command);
    let outcome = done("Exit code: 0\nWall time: 1.0 seconds\nOutput:");
    [
        test_support::call("c1", "bash", &label),
        result("c1", "bash", &label, outcome),
    ]
}

fn drawn(trace: &mut Trace, events: &[Event]) -> String {
    events.iter().map(|event| trace.draw(event)).collect()
}

#[test]
fn a_person_reads_each_call_once_done_then_how_the_task_ended() {
    let [call, result] = call("cargo test");
    let end = Event::TaskEnded(End {
        status: "done".into(),
        millis: 10,
        turns: 0,
        speed: None,
        cost: 0.0,
    });
    let spend = Event::Note("session  1-ab\n".into());
    let trace = drawn(&mut Trace::new(false, 100), &[call, result, end, spend]);
    insta::assert_snapshot!(trace, @"
    • Ran cargo test
      └ (no output)

    ─ Worked for 0.0s · 0 turns · $0.0000 ──────────────────────────────────────────────────────────────
    session  1-ab
    ");
}

#[test]
fn the_steps_under_a_call_are_drawn_with_it_and_only_with_it() {
    let [call, result] = call("ls");
    let events = [
        Event::Step("left from before".into()),
        call,
        Event::Step("a: Ran cargo build".into()),
        result,
        Event::Answer("Built.".into()),
        Event::Error("the model is gone".into()),
    ];
    let trace = drawn(&mut Trace::new(false, 100), &events);
    insta::assert_snapshot!(trace, @"
    • Ran ls
      · a: Ran cargo build
      └ (no output)

    Built.
    ■ the model is gone
    ");
}

#[test]
fn a_turn_for_v_is_a_quiet_line_and_what_the_trace_does_not_show_adds_nothing() {
    let mut trace = Trace::new(false, 100);
    let turn = Event::Note("  · m/x · 12,345 in · 67 out · $0.0123 · 1.5s".into());
    assert_eq!(
        trace.draw(&turn),
        "  · m/x · 12,345 in · 67 out · $0.0123 · 1.5s\n"
    );
    for event in [
        Event::Spent(10),
        Event::TaskStarted("x".into()),
        Event::Quit,
    ] {
        assert_eq!(trace.draw(&event), "");
    }
}

#[test]
fn colour_is_drawn_as_the_terminal_reads_it() {
    let [call, result] = call("echo hi");
    let trace = drawn(&mut Trace::new(true, 100), &[call, result]);
    assert_eq!(
        trace,
        "\u{1b}[32m• \u{1b}[0m\u{1b}[1mRan\u{1b}[0m echo hi\n\
         \u{1b}[2m  └ \u{1b}[0m\u{1b}[2m(no output)\u{1b}[0m\n"
    );
}

#[test]
fn the_answer_at_a_terminal_comes_after_a_blank_row_as_the_model_wrote_it_drawn() {
    // The tests' stdout is no terminal: no colour.
    let answer = Trace::new(false, 40).answer();
    assert_eq!(answer("All **good**."), "\nAll good.\n");
}

#[test]
fn a_call_is_read_from_the_project_without_its_own_cd_there() {
    // The bug: the session left out a call's `cd` into the project, the trace wrote it whole,
    // rows of an absolute path before the command.
    let events = call("cd /home/me/project && cat /home/me/project/src/a.rs");
    let mut trace = Trace::new(false, 100).within(Path::new("/home/me/project"));
    let drawn = drawn(&mut trace, &events);
    assert!(drawn.starts_with("• Ran cat src/a.rs\n"), "{drawn}");
}

#[test]
fn an_answer_drawn_first_is_a_blank_row_from_how_the_task_ended() {
    // No call came before: the answer on stdout is the first thing drawn.
    let mut trace = Trace::new(false, 40);
    let answer = trace.answer();
    let end = task_ended("done", 10);
    let shown = answer("Four.") + &trace.draw(&end);
    insta::assert_snapshot!(shown, @"

    Four.

    ─ Worked for 0.0s · 1 turn · $0.0000 ───
    ");
}

#[test]
fn a_step_of_an_agents_cannot_redraw_the_terminal() {
    let [call, result] = call("ls");
    let step = Event::Step("a: Ran echo \u{1b}[2J\u{1b}]0;theirs\u{7}".into());
    let trace = drawn(&mut Trace::new(false, 100), &[call, step, result]);
    assert!(trace.contains("a: Ran echo "), "{trace:?}");
    assert!(!trace.contains(['\u{1b}', '\u{7}']), "{trace:?}");
}

#[test]
fn an_agents_step_is_read_from_the_project_as_a_call_is() {
    // The bug: the call under it read `cat src/a.rs`, the agent's step the whole path, cut at the
    // width before the command itself.
    let [call, result] = call("ls");
    let step = "scout: Ran cd /home/me/project && cat /home/me/project/src/a.rs";
    let events = [call, Event::Step(step.into()), result];
    let mut trace = Trace::new(false, 40).within(Path::new("/home/me/project"));
    let drawn = drawn(&mut trace, &events);
    assert!(drawn.contains("  · scout: Ran cat src/a.rs\n"), "{drawn}");
}
