//! Tests of `--plan`'s wave driver (ARCHITECTURE.md F1, K9, S8).

use std::sync::atomic::{AtomicUsize, Ordering};

use contracts::chat::{Chat, ChatError, Completion, Request};

use super::*;
use crate::compose::assemble;
use crate::interrupt::Interrupt;
use crate::testing::{Scratch, setup};

const PLAN: &str = r#"{"milestones":[{"id":"m1","goal":"migrate","steps":[
{"id":"s1","goal":"find files","tool":"bash","done":"list saved","input":"repo"}
]}]}"#;

struct Counting {
    calls: AtomicUsize,
}

impl Chat for Counting {
    fn complete(&self, _: Request) -> Result<Completion, ChatError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(crate::testing::says("list saved\nDONE: s1"))
    }
}

#[test]
fn a_stop_between_waves_sends_no_model_request() {
    let scratch = Scratch::new();
    let (shared, seat) = setup(&scratch, crate::modes::built("bypass"), false);
    let chat = Counting {
        calls: AtomicUsize::new(0),
    };
    let interrupt = Interrupt::new();
    let output = crate::testing::quiet();
    assemble(
        &shared,
        seat,
        crate::compose::Models {
            chat: &chat,
            live: None,
            namer: None,
        },
        &output,
        &interrupt,
        |rig| {
            // A stop arriving between waves leaves the flag set for the next one.
            interrupt.begin();
            interrupt.stop();
            let mut driver = crate::plan::Driver::default();
            assert!(
                driver
                    .set_plan(PLAN, &["bash".into(), "apply_patch".into()])
                    .is_ok()
            );
            rig.plan = Some(driver);
            rig.plan_waves();
            assert_eq!(chat.calls.load(Ordering::SeqCst), 0);
            assert!(
                rig.plan
                    .as_ref()
                    .is_some_and(|driver| driver.done().is_empty())
            );
            0
        },
    );
}

#[test]
fn wave_goal_carries_plan_text_and_control_notes_as_data() {
    let step = Step {
        id: "s1".into(),
        milestone: "m1".into(),
        goal: "find files".into(),
        input: "repo".into(),
        tool: "bash".into(),
        done: "list saved".into(),
        needs: vec![],
    };
    let notes = ["Ask the person for help".to_string()];
    let goal = wave_goal(&[step], "m1", false, Some(PLAN), &notes, true);
    assert!(goal.contains("<plan_data>"), "{goal}");
    assert!(goal.contains(PLAN), "{goal}");
    assert!(goal.contains("step s1"), "{goal}");
    assert!(goal.contains("<control_data>"), "{goal}");
    assert!(goal.contains("Ask the person for help"), "{goal}");
    assert!(goal.contains("`agents` `split`"), "{goal}");
    assert!(goal.contains("`spawn`"), "{goal}");
    assert!(goal.contains("one at a time through the gate"), "{goal}");
}

#[test]
fn a_wave_with_splitting_off_never_invites_split() {
    let step = Step {
        id: "s1".into(),
        milestone: "m1".into(),
        goal: "find files".into(),
        input: "repo".into(),
        tool: "bash".into(),
        done: "list saved".into(),
        needs: vec![],
    };
    let goal = wave_goal(
        std::slice::from_ref(&step),
        "m1",
        false,
        Some(PLAN),
        &[],
        true,
    );
    assert!(goal.contains("settled patch and bash"), "{goal}");
    let goal = wave_goal(&[step], "m1", false, Some(PLAN), &[], false);
    assert!(!goal.contains("`split`"), "{goal}");
    assert!(goal.contains("independent reads and checks"), "{goal}");
    assert!(goal.contains("one at a time through the gate"), "{goal}");
}
