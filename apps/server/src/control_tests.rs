//! Tests of the control table, its execution policy and its progress measure, with faked ports.

use std::sync::atomic::{AtomicUsize, Ordering};

use contracts::chat::ToolCall;
use contracts::hooks::{Hooks, Outcome};
use contracts::tool::{ToolError, ToolOutput};
use serde_json::{Value, json};

use super::{Control, State};

/// A check command the app names; a test supplies its own (C2).
fn is_check(call: &ToolCall) -> bool {
    call.arguments
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|command| command.starts_with("cargo test"))
}

fn call(name: &str, arguments: Value) -> ToolCall {
    ToolCall {
        id: "1".into(),
        name: name.into(),
        arguments,
    }
}

fn ok(report: &str) -> ToolOutput {
    ToolOutput {
        report: report.into(),
        ..ToolOutput::default()
    }
}

fn run_report<'a>(report: &'a str, runs: &'a AtomicUsize) -> impl Fn() -> Outcome + 'a {
    move || {
        runs.fetch_add(1, Ordering::SeqCst);
        Ok(ok(report))
    }
}

/// Records how many calls reached the inner hooks, and holds an answer for one more turn.
struct FakeHooks {
    calls: AtomicUsize,
}

impl Hooks for FakeHooks {
    fn call(&self, _: &ToolCall, run: &dyn Fn() -> Outcome) -> Outcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        run()
    }

    fn stop(&self, _: bool) -> Vec<String> {
        vec!["one more turn".into()]
    }
}

/// A hook that refuses one call, as a person denying an effect at the gate does.
struct DenyingHooks;

impl Hooks for DenyingHooks {
    fn call(&self, _: &ToolCall, _: &dyn Fn() -> Outcome) -> Outcome {
        Err(ToolError::Failed("denied by the person".into()))
    }

    fn stop(&self, _: bool) -> Vec<String> {
        vec![]
    }
}

#[test]
fn act_to_finish_is_refused_before_the_tool_runs() {
    let control = Control::new(is_check);
    let policy = control.policy(None);
    let runs = AtomicUsize::new(0);
    assert_eq!(
        policy.call(
            &call("apply_patch", json!({"input": "*** Begin Patch"})),
            &run_report("", &runs)
        ),
        Ok(ok(""))
    );
    assert_eq!(control.state(), State::Act);
    let result = policy.call(
        &call("bash", json!({"command": "gh pr create", "escalate": true})),
        &run_report("", &runs),
    );
    match result {
        Err(ToolError::Failed(why)) => assert!(why.contains("check first"), "{why}"),
        other => panic!("expected the table to refuse the move: {other:?}"),
    }
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    assert_eq!(control.state(), State::Act);
}

#[test]
fn a_baseline_check_is_allowed_before_a_change() {
    let control = Control::new(is_check);
    let runs = AtomicUsize::new(0);
    let result = control.policy(None).call(
        &call("bash", json!({"command": "cargo test"})),
        &run_report("", &runs),
    );
    assert_eq!(result, Ok(ok("")));
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    assert_eq!(control.state(), State::Check);
}

#[test]
fn three_checks_with_the_same_number_send_the_task_back_to_planning() {
    let control = Control::new(is_check);
    let policy = control.policy(None);
    let runs = AtomicUsize::new(0);
    let check = call("bash", json!({"command": "cargo test"}));
    assert_eq!(
        policy.call(
            &call("apply_patch", json!({"input": "*** Begin Patch"})),
            &run_report("", &runs)
        ),
        Ok(ok(""))
    );
    for report in ["12 failing", "5 failing", "5 failing", "5 failing"] {
        assert_eq!(
            policy.call(&check, &run_report(report, &runs)),
            Ok(ok(report))
        );
    }
    assert_eq!(control.state(), State::Plan);
    let notes = control.take_notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains("5") && notes[0].contains("planning"),
        "{}",
        notes[0]
    );
    assert!(control.take_notes().is_empty());
}

#[test]
fn a_second_stall_reaches_await_person_and_stops_all_calls() {
    let control = Control::new(is_check);
    let policy = control.policy(None);
    let runs = AtomicUsize::new(0);
    let check = call("bash", json!({"command": "cargo test"}));
    let change = call("apply_patch", json!({"input": "*** Begin Patch"}));
    assert_eq!(policy.call(&change, &run_report("", &runs)), Ok(ok("")));
    for report in ["12 failing", "5 failing", "5 failing", "5 failing"] {
        assert_eq!(
            policy.call(&check, &run_report(report, &runs)),
            Ok(ok(report))
        );
    }
    assert_eq!(control.state(), State::Plan);
    assert_eq!(policy.call(&change, &run_report("", &runs)), Ok(ok("")));
    for _ in 0..3 {
        assert_eq!(
            policy.call(&check, &run_report("5 failing", &runs)),
            Ok(ok("5 failing"))
        );
    }
    assert!(control.awaiting());
    let notes = control.take_notes();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes[1].contains("tried") && notes[1].contains("saw") && notes[1].contains("need"),
        "{}",
        notes[1]
    );
    let before = runs.load(Ordering::SeqCst);
    assert!(matches!(
        policy.call(
            &call("bash", json!({"command": "echo hi"})),
            &run_report("", &runs)
        ),
        Err(ToolError::Failed(_))
    ));
    assert_eq!(runs.load(Ordering::SeqCst), before);
}

#[test]
fn inner_hooks_compose_and_stop_is_left_alone() {
    let control = Control::new(is_check);
    let inner = FakeHooks {
        calls: AtomicUsize::new(0),
    };
    let policy = control.policy(Some(&inner));
    let runs = AtomicUsize::new(0);
    let check = call("bash", json!({"command": "cargo test"}));
    assert_eq!(
        policy.call(&check, &run_report("2 failing", &runs)),
        Ok(ok("2 failing"))
    );
    assert_eq!(inner.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        policy.call(
            &call("apply_patch", json!({"input": "x"})),
            &run_report("", &runs)
        ),
        Ok(ok(""))
    );
    assert_eq!(inner.calls.load(Ordering::SeqCst), 2);
    assert_eq!(policy.stop(false), vec!["one more turn".to_string()]);
    assert_eq!(control.state(), State::Act);
}

#[test]
fn events_record_the_transitions_and_rebuild_the_state_on_resume() {
    use contracts::history::{Event, EventKind};

    let control = Control::new(is_check);
    let policy = control.policy(None);
    let runs = AtomicUsize::new(0);
    assert_eq!(
        policy.call(
            &call("apply_patch", json!({"input": "x"})),
            &run_report("", &runs)
        ),
        Ok(ok(""))
    );
    assert_eq!(
        policy.call(
            &call("bash", json!({"command": "cargo test"})),
            &run_report("5 failing", &runs)
        ),
        Ok(ok("5 failing"))
    );
    let events = control.take_events();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].kind, EventKind::State);
    assert_eq!(events[1].kind, EventKind::State);
    assert_eq!(events[2].kind, EventKind::Outcome);

    let resumed = Control::new(is_check);
    let mut more = vec![
        Event {
            kind: EventKind::State,
            step: "apply_patch".into(),
            detail: "Plan -> Act".into(),
            at: 1,
        },
        Event {
            kind: EventKind::State,
            step: "bash".into(),
            detail: "Act -> Check".into(),
            at: 2,
        },
    ];
    more.extend(events);
    resumed.resume(&more);
    assert_eq!(resumed.state(), State::Check);
    assert!(control.take_events().is_empty());
}

#[test]
fn number_reads_the_jobs_measure_of_progress() {
    use super::progress::number;
    assert_eq!(
        number("test result: FAILED. 12 failing, 88 passing"),
        Some(12)
    );
    assert_eq!(number("5 tests failed in refund.rs"), Some(5));
    assert_eq!(number("3 remaining | 2 open"), Some(3));
    assert_eq!(number("progress=7 after review"), Some(7));
    assert_eq!(number("progress: 9"), Some(9));
    assert_eq!(number("all tests passed"), None);
}

#[test]
fn an_escalated_check_command_is_finish_not_check() {
    use super::Action;
    let control = Control::new(is_check);
    let policy = control.policy(None);
    let runs = AtomicUsize::new(0);
    let escalated = call(
        "bash",
        json!({"command": "cargo test && gh pr create", "escalate": true}),
    );
    assert_eq!(Action::of(&escalated, &is_check), Action::Finish);
    assert_eq!(
        policy.call(
            &call("bash", json!({"command": "cargo test"})),
            &run_report("", &runs)
        ),
        Ok(ok(""))
    );
    assert_eq!(control.state(), State::Check);
    assert_eq!(policy.call(&escalated, &run_report("", &runs)), Ok(ok("")));
    assert_eq!(control.state(), State::Done);
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[test]
fn a_denied_transition_does_not_commit_the_state() {
    let control = Control::new(is_check);
    let runs = AtomicUsize::new(0);
    assert_eq!(
        control.policy(None).call(
            &call("bash", json!({"command": "cargo test"})),
            &run_report("", &runs)
        ),
        Ok(ok(""))
    );
    let denying = DenyingHooks;
    let policy = control.policy(Some(&denying));
    let escalated = call("bash", json!({"command": "gh pr create", "escalate": true}));
    assert!(matches!(
        policy.call(&escalated, &run_report("", &runs)),
        Err(ToolError::Failed(_))
    ));
    assert_eq!(control.state(), State::Check);
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    let events = control.take_events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].detail, "Plan -> Check");
    let allowing = control.policy(None);
    assert_eq!(
        allowing.call(
            &call("bash", json!({"command": "cargo test"})),
            &run_report("0 failing", &runs)
        ),
        Ok(ok("0 failing"))
    );
    assert_eq!(control.state(), State::Check);
}

#[test]
fn resuming_the_same_events_twice_does_not_double_count() {
    use contracts::history::{Event, EventKind};
    let events: Vec<Event> = (0..3)
        .map(|at| Event {
            kind: EventKind::Outcome,
            step: "check".into(),
            detail: "progress 5".into(),
            at,
        })
        .collect();
    let control = Control::new(is_check);
    control.resume(&events);
    control.resume(&events);
    // Six outcomes would be two episodes (`AwaitPerson`), three are one (`Replan`).
    assert_eq!(
        control.take_stagnation(),
        Some(crate::plan::Stagnation::Replan(5))
    );
    assert!(!control.awaiting());
}

#[test]
fn a_long_check_report_keeps_its_measured_number_on_resume() {
    use contracts::history::EventKind;
    let control = Control::new(is_check);
    let policy = control.policy(None);
    let runs = AtomicUsize::new(0);
    let check = call("bash", json!({"command": "cargo test"}));
    let long = format!("{} 5 failing", "x".repeat(400));
    for _ in 0..3 {
        assert_eq!(
            policy.call(&check, &run_report(&long, &runs)),
            Ok(ok(&long))
        );
    }
    assert_eq!(control.state(), State::Plan);
    let events = control.take_events();
    let outcomes: Vec<_> = events
        .iter()
        .filter(|e| e.kind == EventKind::Outcome)
        .collect();
    assert_eq!(outcomes.len(), 3);
    assert!(
        outcomes.iter().all(|e| e.detail == "progress 5"),
        "{outcomes:?}"
    );
    let resumed = Control::new(is_check);
    resumed.resume(&events);
    assert_eq!(
        resumed.take_stagnation(),
        Some(crate::plan::Stagnation::Replan(5))
    );
}

#[test]
fn notes_clone_leaves_the_pending_notes_in_place() {
    let control = Control::new(is_check);
    let policy = control.policy(None);
    let runs = AtomicUsize::new(0);
    let check = call("bash", json!({"command": "cargo test"}));
    for _ in 0..3 {
        assert_eq!(
            policy.call(&check, &run_report("5 failing", &runs)),
            Ok(ok("5 failing"))
        );
    }
    let notes = control.notes_clone();
    assert_eq!(notes.len(), 1);
    assert_eq!(control.notes_clone(), notes);
    assert_eq!(control.take_notes(), notes);
    assert!(control.take_notes().is_empty());
}
