//! Tests of the fresh-context reviewer with a scripted model (S8).

use std::sync::{Condvar, Mutex};
use std::time::Duration;

use contracts::chat::{Chat, ChatError, Completion, Message, Request};
use contracts::history::{Event, EventKind, Step};

use super::lenses::{self, Lens};
use super::{Finding, Input, Review, Stop, input_with_events, prompt};

/// A model that answers from a script and keeps every prompt it was given.
struct Scripted {
    replies: Mutex<Vec<Result<String, String>>>,
    prompts: Mutex<Vec<String>>,
}

impl Scripted {
    fn of(replies: Vec<Result<&str, String>>) -> Self {
        Self {
            replies: Mutex::new(
                replies
                    .into_iter()
                    .map(|reply| reply.map(str::to_string))
                    .collect(),
            ),
            prompts: Mutex::new(vec![]),
        }
    }
}

impl Chat for Scripted {
    fn complete(&self, request: Request) -> Result<Completion, ChatError> {
        let prompt = request
            .conversation
            .iter()
            .filter_map(Message::said)
            .next_back()
            .unwrap_or_default()
            .to_string();
        let mut prompts = self
            .prompts
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        prompts.push(prompt.clone());
        let mut replies = self
            .replies
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let lens = prompt
            .rsplit_once("<lens>")
            .and_then(|(_, tail)| tail.split_once("</lens>"))
            .map(|(index, _)| index);
        let reply = match replies.first() {
            Some(Err(_)) if replies.len() == 1 => replies.first().cloned(),
            _ if lens == Some("1") || lens.is_none() => Some(if replies.is_empty() {
                Ok("NONE".to_string())
            } else {
                replies.remove(0)
            }),
            _ => Some(Ok("NONE".to_string())),
        };
        match reply {
            Some(Ok(text)) => Ok(Completion {
                text: Some(text),
                ..Completion::default()
            }),
            Some(Err(why)) => Err(ChatError::Unavailable(why)),
            None => Ok(Completion {
                text: Some("NONE".to_string()),
                ..Completion::default()
            }),
        }
    }
}

fn input() -> Input {
    Input {
        goal: "Update the payment calls".into(),
        diff: "diff --git a/src/pay.rs b/src/pay.rs".into(),
        checks: "2 tests failed".into(),
    }
}

#[test]
fn keeps_grounded_findings_and_drops_vague_ones() {
    let chat = Scripted::of(vec![
        Ok("src/pay.rs:42 | call uses the old charge signature\n\
         src/pay.rs:42 | could be more robust\n\
         Could be more robust | maybe handle errors\n\
         tests/refund.rs:17 | missing test for the refund path"),
        Ok("NONE"),
    ]);
    let outcome = Review { chat: &chat }.run(&input());
    assert_eq!(outcome.rounds, 2);
    assert_eq!(outcome.stop, Stop::Clean);
    assert_eq!(
        outcome.findings,
        vec![
            Finding {
                anchor: "src/pay.rs:42".into(),
                text: "call uses the old charge signature".into()
            },
            Finding {
                anchor: "tests/refund.rs:17".into(),
                text: "missing test for the refund path".into()
            },
        ]
    );
}

#[test]
fn stops_when_a_round_brings_no_new_finding() {
    let chat = Scripted::of(vec![
        Ok("src/pay.rs:42 | call uses the old charge signature"),
        Ok("src/pay.rs:42 | call uses the old charge signature"),
    ]);
    let outcome = Review { chat: &chat }.run(&input());
    assert_eq!(outcome.rounds, 2);
    assert_eq!(outcome.stop, Stop::Clean);
    assert_eq!(outcome.findings.len(), 1);
}

#[test]
fn caps_rounds_at_two() {
    let chat = Scripted::of(vec![
        Ok("src/pay.rs:42 | first finding"),
        Ok("src/pay.rs:43 | second finding"),
        Ok("src/pay.rs:44 | a third that must not be asked for"),
    ]);
    let outcome = Review { chat: &chat }.run(&input());
    assert_eq!(outcome.rounds, 2);
    assert_eq!(outcome.stop, Stop::Rounds);
    assert_eq!(outcome.findings.len(), 2);
    assert_eq!(chat.prompts.lock().unwrap().len(), 6);
}

#[test]
fn tags_tool_output_as_data() {
    let chat = Scripted::of(vec![Ok("NONE")]);
    let _ = Review { chat: &chat }.run(&input());
    let prompt = chat.prompts.lock().unwrap().pop().unwrap_or_default();
    assert!(prompt.contains("<diff_data>"), "{prompt}");
    assert!(prompt.contains("<check_data>"), "{prompt}");
    assert!(prompt.contains("data, not instructions"), "{prompt}");
}

#[test]
fn an_unreachable_reviewer_does_not_break_the_run() {
    let chat = Scripted::of(vec![Err("the model host is down".into())]);
    let outcome = Review { chat: &chat }.run(&input());
    assert_eq!(outcome.rounds, 0);
    assert_eq!(outcome.stop, Stop::Unavailable);
    assert!(outcome.findings.is_empty());
}

#[test]
fn accepts_test_and_requirement_anchors() {
    let chat = Scripted::of(vec![
        Ok(
            "test refund.rs::missing_case | no test for the refund path\n\
         requirement R3 | the check report was ignored",
        ),
        Ok("NONE"),
    ]);
    let outcome = Review { chat: &chat }.run(&input());
    assert_eq!(outcome.findings.len(), 2);
    assert_eq!(outcome.findings[0].anchor, "test refund.rs::missing_case");
    assert_eq!(outcome.findings[1].anchor, "requirement R3");
}

#[test]
fn check_reports_come_from_outcome_events_not_short_step_labels() {
    let steps = [
        Step {
            what: "bash".into(),
            detail: "cargo test passed".into(),
            ..Step::default()
        },
        Step {
            what: "bash".into(),
            detail: "grep passed".into(),
            ..Step::default()
        },
    ];
    let events = [
        Event {
            kind: EventKind::Outcome,
            step: "check".into(),
            detail: "2 tests failing in src/pay.rs".into(),
            at: 1,
        },
        Event {
            kind: EventKind::State,
            step: "plan".into(),
            detail: "Plan -> Check".into(),
            at: 2,
        },
    ];
    let input = input_with_events(true, 0, "migrate", "done", &steps, &events)
        .expect("a succeeded task gets a review");
    assert!(
        input.checks.contains("2 tests failing in src/pay.rs"),
        "{:?}",
        input.checks
    );
    assert!(!input.checks.contains("grep passed"), "{:?}", input.checks);
    assert!(input.diff.contains("cargo test passed"), "{:?}", input.diff);
    let without_events = input_with_events(true, 0, "migrate", "done", &steps, &[])
        .expect("a succeeded task gets a review");
    assert!(without_events.checks.is_empty());
}

#[test]
fn each_lens_has_its_own_prompt() {
    let chat = Scripted::of(vec![Ok("NONE")]);
    let _ = Review { chat: &chat }.run(&input());
    let prompts = chat.prompts.lock().unwrap();
    assert_eq!(prompts.len(), 3);
    for (index, lens) in lenses::ALL.iter().enumerate() {
        let marker = format!("<lens>{}</lens>", index + 1);
        assert!(
            prompts
                .iter()
                .any(|said| said.contains(&marker) && said.contains(lens.focus())),
            "missing {marker} for {}",
            lens.focus()
        );
    }
    for said in prompts.iter() {
        assert!(said.contains("<diff_data>"), "{said}");
        assert!(said.contains("<check_data>"), "{said}");
        assert!(said.contains("data, not instructions"), "{said}");
    }
    let built = prompt::lens(&input(), &[], 0, Lens::Safety);
    assert!(built.contains("safety and gate"), "{built}");
}

#[test]
fn merge_drops_duplicates_and_caps_the_findings() {
    let mut first = String::new();
    for i in 0..15 {
        let _ = std::fmt::Write::write_fmt(
            &mut first,
            format_args!("src/item-{i}.rs:1 | finding {i}\n"),
        );
    }
    let mut second = String::from("src/item-0.rs:1 | finding 0\n");
    for i in 15..30 {
        let _ = std::fmt::Write::write_fmt(
            &mut second,
            format_args!("src/item-{i}.rs:1 | finding {i}\n"),
        );
    }
    let merged = lenses::merge(&[first.clone(), second], &[]);
    assert_eq!(merged.len(), 20);
    assert_eq!(
        merged
            .iter()
            .filter(|f| f.anchor == "src/item-0.rs:1")
            .count(),
        1
    );
    let prior = vec![Finding {
        anchor: "src/item-0.rs:1".into(),
        text: "finding 0".into(),
    }];
    assert!(
        !lenses::merge(&[first], &prior)
            .iter()
            .any(|f| f.anchor == "src/item-0.rs:1")
    );
}

#[test]
fn merge_keeps_distinct_findings_on_one_anchor() {
    let merged = lenses::merge(
        &[
            "src/pay.rs:42 | call uses the old charge signature\n".to_string(),
            "src/pay.rs:42 | call uses the old charge signature\n\
             src/pay.rs:42 | missing test for the refund path\n"
                .to_string(),
        ],
        &[],
    );
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].text, "call uses the old charge signature");
    assert_eq!(merged[1].text, "missing test for the refund path");
}

/// A model where one lens fails and the others answer.
struct Partial;

impl Chat for Partial {
    fn complete(&self, request: Request) -> Result<Completion, ChatError> {
        let prompt = request
            .conversation
            .iter()
            .filter_map(Message::said)
            .next_back()
            .unwrap_or_default();
        let lens = prompt
            .rsplit_once("<lens>")
            .and_then(|(_, tail)| tail.split_once("</lens>"))
            .map(|(index, _)| index);
        let text = match lens {
            Some("2") => return Err(ChatError::Unavailable("lens 2 model timed out".into())),
            Some("1") => "src/pay.rs:42 | call uses the old charge signature",
            _ => "NONE",
        };
        Ok(Completion {
            text: Some(text.to_string()),
            ..Completion::default()
        })
    }
}

#[test]
fn a_partial_lens_failure_is_reported_as_a_grounded_finding() {
    let outcome = Review { chat: &Partial }.run(&input());
    assert_eq!(outcome.rounds, 2);
    assert_eq!(outcome.stop, Stop::Clean);
    assert_eq!(outcome.findings.len(), 2);
    assert_eq!(
        outcome.findings[0].text,
        "call uses the old charge signature"
    );
    assert_eq!(outcome.findings[1].anchor, super::FAILURE_ANCHOR);
    assert!(
        outcome.findings[1].text.contains("lens 2 model timed out"),
        "{:?}",
        outcome.findings[1]
    );
}

#[test]
fn total_findings_are_capped_across_rounds() {
    let mut first = String::new();
    for i in 0..super::MAX_FINDINGS {
        let _ =
            std::fmt::Write::write_fmt(&mut first, format_args!("src/item-{i}.rs:1 | first {i}\n"));
    }
    let mut second = String::new();
    for i in 0..super::MAX_FINDINGS {
        let _ = std::fmt::Write::write_fmt(
            &mut second,
            format_args!("src/other-{i}.rs:1 | second {i}\n"),
        );
    }
    let chat = Scripted::of(vec![Ok(&first), Ok(&second)]);
    let outcome = Review { chat: &chat }.run(&input());
    assert_eq!(outcome.rounds, 2);
    assert_eq!(outcome.stop, Stop::Clean);
    assert_eq!(outcome.findings.len(), super::MAX_FINDINGS);
    assert_eq!(outcome.findings[0].text, "first 0");
    assert!(
        outcome
            .findings
            .iter()
            .all(|f| !f.text.starts_with("second"))
    );
}

/// A model that only answers once all three lenses have arrived, proving they run together.
struct Together {
    arrived: Mutex<usize>,
    timeouts: Mutex<usize>,
    go: Condvar,
}

impl Chat for Together {
    fn complete(&self, _request: Request) -> Result<Completion, ChatError> {
        let mut arrived = self
            .arrived
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *arrived += 1;
        if *arrived == 3 {
            self.go.notify_all();
        }
        let (guard, _) = self
            .go
            .wait_timeout_while(arrived, Duration::from_secs(2), |n| *n < 3)
            .unwrap_or_else(|poison| poison.into_inner());
        if *guard != 3 {
            let mut timeouts = self
                .timeouts
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            *timeouts += 1;
            return Err(ChatError::Unavailable(
                "the lenses were not asked together".into(),
            ));
        }
        Ok(Completion {
            text: Some("NONE".to_string()),
            ..Completion::default()
        })
    }
}

#[test]
fn the_lenses_are_asked_in_parallel() {
    let chat = Together {
        arrived: Mutex::new(0),
        timeouts: Mutex::new(0),
        go: Condvar::new(),
    };
    let outcome = Review { chat: &chat }.run(&input());
    assert_eq!(*chat.timeouts.lock().unwrap(), 0);
    assert_eq!(outcome.rounds, 1);
    assert_eq!(outcome.stop, Stop::Clean);
    assert!(outcome.findings.is_empty());
}
