use std::sync::Mutex;

use contracts::chat::ToolCall;
use serde_json::json;

use super::*;
use crate::history::{Desk, Shelf};

/// A desk with a shelf in memory, its text for a test to read as the model would, where a call is
/// known by its command, and one that writes a file changes it.
pub(crate) fn desk() -> (Desk, &'static Mutex<String>) {
    let kept: &'static Mutex<String> = Box::leak(Box::default());
    let shelve = move |shelf: Option<&Shelf>, text: &str| {
        let mut kept = kept.lock().unwrap();
        assert_eq!(shelf.map_or(0, |shelf| shelf.lines), kept.lines().count());
        kept.push_str(text);
        Some(Shelf {
            file: "/tmp/shelf".into(),
            lines: kept.lines().count(),
        })
    };
    let changes = |call: &ToolCall| {
        let written = call.arguments["command"].as_str().unwrap_or_default();
        let file = written.strip_prefix("write ").map(str::to_string);
        file.into_iter().collect()
    };
    let titles = |call: &ToolCall| {
        let command = call.arguments["command"].as_str().unwrap_or_default();
        command.to_string()
    };
    let desk = Desk {
        shelve: Box::new(shelve),
        changes: Box::new(changes),
        titles: Box::new(titles),
    };
    (desk, kept)
}

fn call(id: &str, command: &str) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: "shell".into(),
        arguments: json!({ "command": command }),
    }
}

fn step(conversation: &mut Conversation, words: &str, id: &str, command: &str, report: &str) {
    conversation.push(Message::Assistant {
        text: Some(words.into()).filter(|words: &String| !words.is_empty()),
        calls: vec![call(id, command)],
        carried: vec![json!({"model": "sol", "item": {"type": "reasoning"}})],
    });
    conversation.result(id, report);
}

/// Two goals, three steps in the first and one in the second. The places: the rules 0, the context 1,
/// the first goal 2, its steps 3, 5 and 7 (each with its result after it), the second goal 9, its
/// step 10.
fn working() -> Conversation {
    let mut conversation = Conversation::new("rules");
    conversation.push(Message::User("<context>\nhere\n</context>".into()));
    conversation.push(Message::User("Goal: fix it".into()));
    step(
        &mut conversation,
        "I look first.",
        "a",
        "cat a.rs",
        "fn a() {}",
    );
    step(&mut conversation, "", "b", "cat RULES.md", "never push");
    step(&mut conversation, "Now I mend.", "c", "make c.o", "built");
    conversation.push(Message::User("Goal: and the tests".into()));
    step(&mut conversation, "On to them.", "d", "make test", "passed");
    conversation
}

/// Each message in a word or two.
fn told(conversation: &Conversation) -> Vec<String> {
    let calls = |calls: &[ToolCall]| {
        let ids: Vec<&str> = calls.iter().map(|call| call.id.as_str()).collect();
        ids.join("+")
    };
    (conversation.messages().iter())
        .map(|message| match message {
            Message::System(text) | Message::User(text) => text.clone(),
            Message::Assistant {
                text, calls: made, ..
            } => {
                format!("{} [{}]", text.as_deref().unwrap_or("-"), calls(made))
            }
            Message::ToolResult { id, content, .. } => format!("{id}: {content}"),
            Message::Image { caption, .. } => caption.clone(),
        })
        .collect()
}

#[test]
fn steps_go_whole_and_what_was_said_stays() {
    let (desk, kept) = desk();
    let mut conversation = working();
    let went = conversation.fold(9, Words::Stay, &HashSet::new(), &desk);
    assert_eq!(went, 3);
    assert_eq!(
        told(&conversation),
        [
            "rules",
            "<context>\nhere\n</context>",
            "Goal: fix it",
            // One after another, the model's words read as one message.
            "I look first.\n\nNow I mend. []",
            "Goal: and the tests",
            "On to them. [d]",
            "d: passed",
        ]
    );
    // Nothing they carried back is sent without the calls it was for.
    assert!(
        matches!(&conversation.messages()[3], Message::Assistant { carried, .. } if carried.is_empty())
    );
    let kept = kept.lock().unwrap();
    assert!(
        kept.contains("cat a.rs") && kept.contains("fn a() {}"),
        "{kept}"
    );
    assert!(!kept.contains("make test"), "{kept}");
}

#[test]
fn a_step_never_goes_in_half() {
    let (desk, _) = desk();
    let mut conversation = working();
    // Up to the middle of the second step: its result is asked to stay, so its call does.
    conversation.fold(6, Words::Stay, &HashSet::new(), &desk);
    let left = told(&conversation);
    assert_eq!(left[3..5], ["I look first. []", "- [b]"], "{left:?}");
}

#[test]
fn what_is_still_in_force_stays_with_its_call_and_the_models_words_may_go() {
    let (desk, _) = desk();
    let mut conversation = working();
    conversation.fold(9, Words::Go, &HashSet::from(["b".to_string()]), &desk);
    assert_eq!(
        told(&conversation)[2..],
        [
            "Goal: fix it",
            "- [b]",
            "b: never push",
            "Goal: and the tests",
            "On to them. [d]",
            "d: passed",
        ]
    );
}

#[test]
fn what_went_is_told_once_with_its_names_and_its_file() {
    let (desk, _) = desk();
    let mut conversation = working();
    conversation.fold(5, Words::Stay, &HashSet::new(), &desk);
    conversation.tell_gone(5, 100);
    // As a pass does: it is told anew, of what goes now too.
    conversation.untell();
    conversation.fold(9, Words::Stay, &HashSet::new(), &desk);
    conversation.tell_gone(9, 100);
    let left = told(&conversation);
    let notes: Vec<&String> = left
        .iter()
        .filter(|m| m.starts_with("<taken_out>"))
        .collect();
    let [note] = notes[..] else {
        panic!("one note: {left:?}")
    };
    assert!(note.contains("3 calls"), "{note}");
    assert!(note.contains("/tmp/shelf"), "{note}");
    assert!(note.contains("RULES.md") && !note.contains("cat"), "{note}");
    // Before the steps that stay, after what went.
    assert_eq!(left.iter().position(|m| m == note), Some(4), "{left:?}");
}

/// What a model must know to look an old output up: that it was there, and where it is now.
#[test]
fn each_long_output_that_went_is_told_by_its_command_with_the_lines_it_is_at() {
    let (desk, kept) = desk();
    let mut conversation = working();
    let report = |word: &str| format!("{word}\n").repeat(100);
    step(
        &mut conversation,
        "",
        "e",
        "sh probe.sh",
        &report("one shard"),
    );
    step(
        &mut conversation,
        "",
        "f",
        "cat day.log",
        &report("one line"),
    );
    // The first of the two is put away before its call goes, as a trim does.
    conversation.elide(13, &desk);
    let end = conversation.place();
    conversation.fold(end, Words::Stay, &HashSet::new(), &desk);
    conversation.tell_gone(end, 400);
    let note = told(&conversation).pop().unwrap();
    let kept = kept.lock().unwrap();
    for (command, first) in [("sh probe.sh", "one shard"), ("cat day.log", "one line")] {
        let line = note.lines().find(|line| line.contains(command));
        let line = line.unwrap_or_else(|| panic!("{command}: {note}"));
        let lines = line.rsplit(' ').next().unwrap().split_once('-').unwrap();
        let [from, to]: [usize; 2] = [lines.0, lines.1].map(|line| line.parse().unwrap());
        assert_eq!(to - from, 99, "{line}");
        assert_eq!(kept.lines().nth(from - 1), Some(first), "{line}");
        assert_eq!(kept.lines().nth(to - 1), Some(first), "{line}");
        // And found by a search for the command as well.
        assert!(
            kept.lines().nth(from - 2).unwrap().contains(command),
            "{kept}"
        );
    }
    // A short one is only on the shelf, and the latest is told first.
    assert!(!note.contains("make c.o"), "{note}");
    assert!(note.find("day.log") < note.find("probe.sh"), "{note}");
}

#[test]
fn an_output_put_away_and_then_taken_out_is_kept_and_counted_once() {
    let (desk, kept) = desk();
    let mut conversation = working();
    step(
        &mut conversation,
        "",
        "e",
        "cat long",
        &"a_long_name\n".repeat(100),
    );
    conversation.elide(13, &desk);
    let end = conversation.place();
    conversation.fold(end, Words::Stay, &HashSet::new(), &desk);
    conversation.tell_gone(end, 100);
    let note = told(&conversation).pop().unwrap();
    assert!(
        note.contains("5 calls with what they returned went out"),
        "{note}"
    );
    assert!(
        note.contains("a_long_name") && !note.contains("Names met in it: /tmp/shelf"),
        "{note}"
    );
    assert_eq!(
        kept.lock()
            .unwrap()
            .matches("#### returned: cat long")
            .count(),
        1
    );
}

#[test]
fn a_place_named_before_is_the_same_message_after_what_went() {
    let (desk, _) = desk();
    let mut conversation = working();
    // Before the second goal, and at the end.
    let (second, end) = (9, conversation.place());
    conversation.fold(end, Words::Stay, &HashSet::new(), &desk);
    conversation.tell_gone(end, 100);
    conversation.push(Message::User("Goal: third".into()));
    conversation.rewind(end);
    assert!(
        told(&conversation)
            .iter()
            .any(|m| m == "Goal: and the tests")
    );
    assert!(!told(&conversation).iter().any(|m| m == "Goal: third"));
    conversation.rewind(second);
    let left = told(&conversation);
    assert_eq!(
        left.last().unwrap(),
        "I look first.\n\nNow I mend. []",
        "{left:?}"
    );
}

#[test]
fn a_conversation_summed_up_goes_back_whole_to_before_what_the_note_covers() {
    let (desk, _) = desk();
    let mut conversation = working();
    let whole = told(&conversation);
    conversation.sum_up(9, ("I fixed it.", 100), &HashSet::new(), &desk);
    conversation.tell_gone(9, 100);
    let left = told(&conversation);
    assert!(left.iter().any(|m| m.contains("I fixed it.")), "{left:?}");
    assert!(
        !left.iter().any(|m| m.contains("I look first.")),
        "{left:?}"
    );
    // After the note: it stays. Before what it covers: the note would tell what came later.
    conversation.push(Message::User("Goal: third".into()));
    conversation.rewind(9);
    assert!(
        told(&conversation)
            .iter()
            .any(|m| m.contains("I fixed it."))
    );
    conversation.rewind(5);
    assert_eq!(told(&conversation), whole[..5]);
}

#[test]
fn a_result_no_request_has_carried_is_cut_to_what_the_window_bears() {
    let (desk, kept) = desk();
    let mut conversation = working();
    let long: Vec<String> = (0..2_000).map(|n| format!("line {n}")).collect();
    let long = long.join("\n");
    step(&mut conversation, "", "e", "cat long", &long);
    assert_eq!(conversation.cut_fresh([1_000, 2_000], &desk), 1);
    let left = told(&conversation);
    let cut = left.last().unwrap();
    assert!(cut.len() < 4_400, "{}", cut.len());
    assert!(
        cut.starts_with("e: line 0\n") && cut.trim_end().ends_with("line 1999"),
        "{cut}"
    );
    assert!(cut.contains("sed -n '"), "{cut}");
    assert!(kept.lock().unwrap().contains("line 1000\n"));
    // One that fits is left as it is, and so is one a request has carried.
    assert_eq!(conversation.cut_fresh([1_000, 2_000], &desk), 0);
    step(&mut conversation, "", "f", "ls", "short");
    assert_eq!(conversation.cut_fresh([1_000, 2_000], &desk), 0);
}

#[test]
fn several_results_of_one_step_share_what_there_is() {
    let (desk, _) = desk();
    let mut conversation = working();
    conversation.push(Message::Assistant {
        text: None,
        calls: vec![call("e", "cat e"), call("f", "cat f"), call("g", "ls")],
        carried: vec![],
    });
    conversation.result("e", &"e line\n".repeat(600));
    conversation.result("f", &"f line\n".repeat(600));
    conversation.result("g", "small");
    // Each is under the most one may take, 1,100 tokens; all of them are over the 1,200 they share.
    assert_eq!(conversation.cut_fresh([1_100, 1_200], &desk), 2);
    let sizes: Vec<u64> = (13..16)
        .map(|at| conversation.placed().size_at(at))
        .collect();
    assert!(sizes.iter().sum::<u64>() <= 1_300, "{sizes:?}");
    assert_eq!(told(&conversation)[15], "g: small");
}

#[test]
fn the_files_its_calls_changed_are_told_but_not_those_of_a_call_that_failed() {
    let (desk, _) = desk();
    let mut conversation = working();
    step(&mut conversation, "", "e", "write src/a.rs", "ok");
    step(&mut conversation, "", "f", "write src/b.rs", "ok");
    step(&mut conversation, "", "g", "write src/a.rs", "ok");
    conversation.push(Message::Assistant {
        text: None,
        calls: vec![call("h", "write src/c.rs")],
        carried: vec![],
    });
    conversation.failure("h", "no such folder");
    let end = conversation.place();
    conversation.fold(end, Words::Stay, &HashSet::new(), &desk);
    conversation.tell_gone(end, 100);
    let note = told(&conversation).pop().unwrap();
    assert!(
        note.contains("\nFiles changed in it: src/a.rs, src/b.rs\n"),
        "{note}"
    );
}
