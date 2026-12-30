//! Tests for the journal's append-only event lines and the resume lookup.

use std::fmt::Write;
use std::path::PathBuf;

use contracts::history::{Event, EventKind, Record, Session, Turn};

use super::*;

/// A directory of its own for one test, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "rig-journal-{}-{name}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn header(id: &str) -> String {
    format!(r#"{{"type":"session","id":"{id}","created":1,"workspace":"/work"}}"#)
}

fn event(kind: EventKind, step: &str, detail: &str, at: u64) -> String {
    serde_json::to_string(&Line::Event(Cow::Borrowed(&Event {
        kind,
        step: step.into(),
        detail: detail.into(),
        at,
    })))
    .unwrap()
}

#[test]
fn a_resumed_session_carries_its_events_and_ignores_a_crash_cut_line() {
    let old = format!(
        "{}\n{}{}\n",
        header("abc"),
        r#"{"type":"turn","goal":"migrate","answer":"Done.","status":"done","at":2,"steps":[]}"#,
        ""
    );
    let mut text = old;
    write!(
        text,
        "{}\n{}\n{}\n{}\n{}\n",
        event(EventKind::State, "plan", "five steps", 3),
        event(EventKind::Turn, "edit", "checkout.rs", 4),
        event(EventKind::Outcome, "tests", "5 failing", 5),
        event(EventKind::Approval, "open-pr", "person approved", 6),
        event(EventKind::Lesson, "setting", "renamed to fee_v2", 7),
    )
    .unwrap();
    text.push_str(r#"{"type":"event","kind":"state","ste"#);

    let session = read("abc", &text).unwrap();
    assert_eq!(session.turns.len(), 1, "the old task still reads");
    assert_eq!(session.updated, 2, "a turn still sets the time");
    assert_eq!(
        session.events.iter().map(|e| e.kind).collect::<Vec<_>>(),
        vec![
            EventKind::State,
            EventKind::Turn,
            EventKind::Outcome,
            EventKind::Approval,
            EventKind::Lesson,
        ]
    );
    assert!(session.recorded("open-pr"));
    assert!(!session.recorded("merge"));
    assert_eq!(session.lessons(), ["renamed to fee_v2"]);
}

#[test]
fn an_event_appended_by_the_writer_is_read_back_without_changing_old_lines() {
    let scratch = Scratch::new("append");
    let path = scratch.0.join("abc.jsonl");
    let mut session = Session {
        id: "abc".into(),
        created: 1,
        ..Session::default()
    };
    let journal = Journal::hold(path.clone(), &session).unwrap();
    let before = std::fs::read_to_string(&path).unwrap();
    let turn = Turn {
        goal: "migrate".into(),
        answer: "Done.".into(),
        status: "done".into(),
        at: 2,
        steps: vec![],
    };
    journal.turn(&turn).unwrap();
    let first = Event {
        kind: EventKind::State,
        step: "check".into(),
        detail: "12 failing".into(),
        at: 3,
    };
    journal.event(&first).unwrap();
    let second = Event {
        kind: EventKind::Approval,
        step: "open-pr".into(),
        detail: "approved".into(),
        at: 4,
    };
    journal.event(&second).unwrap();
    drop(journal);

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.starts_with(&before), "old lines are never rewritten");
    let loaded = read(&session.id, &after).unwrap();
    assert_eq!(loaded.events, [first, second]);
    session.record_event(Event {
        kind: EventKind::Outcome,
        step: "check".into(),
        detail: "0 failing".into(),
        at: 5,
    });
    assert!(session.recorded("check"));
}
