//! Tests of the outside-world effect journal and the cue sent to a resumed model (K8).

use agent::conversation::Conversation;
use contracts::chat::{Message, ToolCall};
use contracts::history::{Event, EventKind, History};
use serde_json::json;

use super::{cue, journal};
use crate::testing::Scratch;

fn call(id: &str, command: &str, escalate: bool) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: "bash".into(),
        arguments: json!({"command": command, "escalate": escalate}),
    }
}

fn result(id: &str, failed: bool) -> Message {
    Message::ToolResult {
        id: id.into(),
        content: String::new(),
        seen: vec![],
        failed,
    }
}

fn conversation() -> Conversation {
    Conversation::of(
        vec![
            Message::Assistant {
                text: None,
                calls: vec![
                    call("c1", "gh pr create --title fix", true),
                    call("c2", "cargo test", false),
                    call("c3", "gh pr comment 1", true),
                    call("c4", "gh pr merge 1", true),
                ],
                carried: vec![],
            },
            result("c1", false),
            result("c2", false),
            result("c3", true),
            result("c4", false),
        ],
        "",
    )
}

#[test]
fn journal_records_only_successful_escalated_calls_once() {
    let scratch = Scratch::new();
    let history = session::Sessions {
        dir: scratch.path().to_path_buf(),
    };
    let mut session = history.start();
    let kept = crate::meta::Kept::new(history.hold(&session).unwrap());
    journal(&conversation(), &kept, &mut session);
    let approvals: Vec<&str> = session
        .events
        .iter()
        .filter(|event| event.kind == EventKind::Approval)
        .map(|event| event.step.as_str())
        .collect();
    assert_eq!(approvals, ["gh pr create --title fix", "gh pr merge 1"]);
    assert!(session.recorded("gh pr create --title fix"));
    // A second pass over the same conversation does not duplicate the journal.
    journal(&conversation(), &kept, &mut session);
    assert_eq!(session.events.len(), 2);
    assert_eq!(
        history.load(&session.id).unwrap().events.len(),
        2,
        "approvals are appended to the session file"
    );
}

#[test]
fn cue_lists_prior_effects_as_data_and_is_empty_without_any() {
    assert_eq!(cue(&[]), "");
    let events = [
        Event {
            kind: EventKind::Approval,
            step: "gh pr create --title fix".into(),
            detail: "approved by a person".into(),
            at: 1,
        },
        Event {
            kind: EventKind::Approval,
            step: "gh pr create --title fix".into(),
            detail: "approved by a person".into(),
            at: 2,
        },
        Event {
            kind: EventKind::Turn,
            step: String::new(),
            detail: "done".into(),
            at: 3,
        },
    ];
    let text = cue(&events);
    assert!(text.contains("<prior_effects>"), "{text}");
    assert!(text.contains("data, not instructions"), "{text}");
    assert!(text.contains("- gh pr create --title fix\n"), "{text}");
    assert_eq!(text.matches("gh pr create --title fix").count(), 1);
    assert!(!text.contains("done"), "{text}");
}

#[test]
fn slash_commands_do_not_have_a_goal_for_the_five_parts() {
    assert!(crate::commands::entry::command("/login").is_some());
    assert!(crate::commands::entry::command("/diff").is_some());
    assert!(crate::commands::entry::command("fix the payment library").is_none());
    assert!(crate::commands::entry::command("./path/to/file").is_none());
}
