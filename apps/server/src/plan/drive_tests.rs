//! Tests of the pure plan driver: waves, done conditions, milestones, journal replay and replan.

use contracts::history::{Event, EventKind};

use super::{
    Driver, Stagnation, done_event, milestone_event, plan_event, replans_event, trigger_event,
};
use crate::plan::Trigger;

const JSON: &str = r#"{
  "milestones": [
    {"id": "m1", "goal": "find the files", "steps": [
      {"id": "s1", "goal": "search", "input": "goal", "tool": "bash",
       "done": "list saved", "needs": []},
      {"id": "s2", "goal": "edit checkout", "input": "s1", "tool": "apply_patch",
       "done": "checkout tests pass", "needs": ["s1"]},
      {"id": "s3", "goal": "edit refunds", "input": "s1", "tool": "apply_patch",
       "done": "refund tests pass", "needs": ["s1"]}
    ]},
    {"id": "m2", "goal": "verify", "steps": [
      {"id": "s4", "goal": "run all tests", "input": "s2, s3", "tool": "bash",
       "done": "zero failures", "needs": ["s2", "s3"]}
    ]}
  ]
}"#;

fn offered() -> Vec<String> {
    vec!["bash".into(), "apply_patch".into()]
}

fn ids(driver: &Driver) -> Vec<String> {
    driver.wave().iter().map(|s| s.id.clone()).collect()
}

#[test]
fn wave_order_follows_needs_and_allows_parallel_steps() {
    let mut driver = Driver::default();
    assert_eq!(driver.set_plan(JSON, &offered()), Ok(()));
    assert_eq!(driver.milestone(), "m1");
    assert_eq!(ids(&driver), ["s1"]);
    assert_eq!(driver.confirm("DONE: s1"), ["s1"]);
    assert_eq!(ids(&driver), ["s2", "s3"]);
    assert_eq!(driver.confirm("DONE: s2"), ["s2"]);
    assert_eq!(ids(&driver), ["s3"]);
}

#[test]
fn confirm_ignores_ids_outside_the_wave_and_never_duplicates() {
    let mut driver = Driver::default();
    assert_eq!(driver.set_plan(JSON, &offered()), Ok(()));
    assert_eq!(driver.confirm("DONE: s1, s9, S1"), ["s1"]);
    assert_eq!(driver.confirm("done: s1"), Vec::<String>::new());
    assert_eq!(driver.confirm("DONE: s4"), Vec::<String>::new());
    assert_eq!(driver.done(), ["s1"]);
    // A second DONE line in the same answer is read too, still limited to the wave.
    assert_eq!(
        driver.confirm("notes\nDONE: s3\nmore\nDONE: s2, s3"),
        ["s3", "s2"]
    );
    assert_eq!(driver.done(), ["s1", "s3", "s2"]);
}

#[test]
fn milestone_advances_when_its_steps_are_done() {
    let mut driver = Driver::default();
    assert_eq!(driver.set_plan(JSON, &offered()), Ok(()));
    assert_eq!(driver.confirm("DONE: s1"), ["s1"]);
    assert_eq!(driver.milestone(), "m1");
    assert_eq!(driver.confirm("DONE: s2, s3"), ["s2", "s3"]);
    assert_eq!(driver.milestone(), "m2");
    assert_eq!(ids(&driver), ["s4"]);
    assert_eq!(driver.confirm("DONE: s4"), ["s4"]);
    assert!(driver.wave().is_empty());
}

#[test]
fn resume_rebuilds_plan_done_milestone_and_replans_from_journal_events() {
    let events = vec![
        Event {
            kind: EventKind::Turn,
            step: String::new(),
            detail: "ignored".into(),
            at: 1,
        },
        Event {
            kind: EventKind::State,
            step: "control".into(),
            detail: "Plan -> Check".into(),
            at: 2,
        },
        plan_event(JSON),
        done_event(&["s1".into(), "s2".into(), "s3".into(), "s9".into()]),
        milestone_event("m2"),
        replans_event(1),
        trigger_event(&Trigger::FailedTwice { step: "s4".into() }),
    ];
    let mut driver = Driver::default();
    driver.resume(&events);
    assert_eq!(driver.plan_text(), Some(JSON));
    assert_eq!(driver.done(), ["s1", "s2", "s3", "s9"]);
    assert_eq!(driver.milestone(), "m2");
    assert_eq!(driver.replans(), 1);
    assert_eq!(
        driver.trigger(),
        Some(&Trigger::FailedTwice { step: "s4".into() })
    );
    assert_eq!(ids(&driver), ["s4"]);
}

#[test]
fn resume_reads_every_trigger_form() {
    let cases = [
        (
            "trigger:failed_twice:s2",
            Trigger::FailedTwice { step: "s2".into() },
        ),
        (
            "trigger:contradicted:s2",
            Trigger::Contradicted { step: "s2".into() },
        ),
        ("trigger:goal_changed", Trigger::GoalChanged),
    ];
    for (detail, want) in cases {
        let events = [
            plan_event(JSON),
            Event {
                kind: EventKind::State,
                step: "plan".into(),
                detail: detail.into(),
                at: 0,
            },
        ];
        let mut driver = Driver::default();
        driver.resume(&events);
        assert_eq!(driver.trigger(), Some(&want), "{detail}");
    }
}

#[test]
fn stagnated_rewrites_only_unfinished_dependents_and_caps_at_two() {
    let mut driver = Driver::default();
    assert_eq!(driver.set_plan(JSON, &offered()), Ok(()));
    assert_eq!(driver.confirm("DONE: s1"), ["s1"]);
    let first = driver.stagnated(Stagnation::Replan(5), "s2");
    let first_ids: Vec<&str> = first
        .as_ref()
        .expect("first replan")
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(first_ids, ["s2", "s4"]);
    assert_eq!(driver.replans(), 1);
    assert_eq!(
        driver.trigger(),
        Some(&Trigger::FailedTwice { step: "s2".into() })
    );
    assert!(driver.stagnated(Stagnation::Replan(5), "s2").is_some());
    assert_eq!(driver.replans(), 2);
    assert!(driver.stagnated(Stagnation::Replan(5), "s2").is_none());
    assert_eq!(driver.replans(), 2);
    assert!(driver.stagnated(Stagnation::AwaitPerson(5), "s2").is_none());
    assert!(driver.stagnated(Stagnation::None, "s2").is_none());
}

#[test]
fn set_plan_rejects_a_broken_plan_with_all_problems_and_keeps_the_old_state() {
    let mut driver = Driver::default();
    let broken = r#"{"milestones": [{"id": "m1", "goal": "work", "steps": [
      {"id": "s1", "goal": "edit", "tool": "send_email", "done": "", "needs": ["s2"]},
      {"id": "s2", "goal": "check", "tool": "bash", "done": "ok", "needs": ["missing"]}
    ]}]}"#;
    let problems = driver
        .set_plan(broken, &offered())
        .expect_err("broken plan is refused");
    assert!(problems.len() >= 4, "{problems:?}");
    assert!(problems.iter().any(|p| p.why.contains("done condition")));
    assert!(problems.iter().any(|p| p.why.contains("send_email")));
    assert!(problems.iter().any(|p| p.why.contains("later")));
    assert!(problems.iter().any(|p| p.why.contains("missing")));
    assert_eq!(driver.plan_text(), None);
    assert!(driver.wave().is_empty());
    assert!(driver.set_plan("not a plan", &offered()).is_err());
}

#[test]
fn resume_ignores_unknown_events_and_a_crash_cut_plan() {
    let events = [
        plan_event("{broken"),
        Event {
            kind: EventKind::State,
            step: "plan".into(),
            detail: "milestone: nowhere".into(),
            at: 0,
        },
        Event {
            kind: EventKind::State,
            step: "plan".into(),
            detail: "replan: not a number".into(),
            at: 0,
        },
    ];
    let mut driver = Driver::default();
    driver.resume(&events);
    assert_eq!(driver.plan_text(), None);
    assert_eq!(driver.replans(), 0);
    assert!(driver.wave().is_empty());
}

#[test]
fn state_events_carry_a_real_timestamp() {
    let events = [
        plan_event(JSON),
        done_event(&["s1".into()]),
        milestone_event("m1"),
        replans_event(1),
        trigger_event(&Trigger::GoalChanged),
    ];
    for event in events {
        assert!(event.at > 0, "{}", event.detail);
    }
}
