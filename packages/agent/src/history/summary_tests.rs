use std::collections::HashSet;
use std::sync::Mutex;

use contracts::chat::{Message, ToolCall};
use serde_json::json;

use super::*;
use crate::history::Desk;

/// A model that answers from a script, and what it was asked last, each time.
struct Scripted(Mutex<Vec<Told>>, Mutex<Vec<String>>);

impl Scripted {
    fn new(mut answers: Vec<Told>) -> Self {
        answers.reverse();
        Self(Mutex::new(answers), Mutex::default())
    }
}

impl Teller for Scripted {
    fn tell(&self, asked: &[Message]) -> Told {
        let Some(Message::User(question)) = asked.last() else {
            panic!("the question is the last: {asked:?}")
        };
        self.1.lock().unwrap().push(question.clone());
        self.0.lock().unwrap().pop().expect("not asked again")
    }
}

fn note() -> Told {
    Told::Words("The parser is mended, its tests pass. Next: the printer. ".repeat(6))
}

/// A goal, two steps before place 6 and one after.
fn worked() -> Conversation {
    let mut conversation = Conversation::new("rules");
    conversation.push(Message::User("Goal: mend it".into()));
    for id in ["a", "b", "c"] {
        conversation.push(Message::Assistant {
            text: None,
            calls: vec![ToolCall {
                id: id.into(),
                name: "shell".into(),
                arguments: json!({"command": format!("cat {id}")}),
            }],
            carried: vec![],
        });
        conversation.result(id, "text");
    }
    conversation
}

/// `model` asked to sum up all but the last step: how many calls went, and the conversation after.
fn summed(model: &Scripted) -> (usize, Conversation) {
    let desk = Desk::default();
    let frame = Frame {
        target: 0,
        theirs: 0,
        ratio: 1.0,
        tail: 6,
        kept: HashSet::new(),
        least: 0,
        pressed: false,
        desk: &desk,
    };
    let mut conversation = worked();
    let went = run(&mut conversation, &frame, model, 100);
    conversation.tell_gone(6, 0);
    (went, conversation)
}

#[test]
fn the_note_stands_for_what_went_and_the_question_is_not_kept() {
    let model = Scripted::new(vec![note()]);
    let (went, conversation) = summed(&model);
    assert_eq!(went, 2);
    let messages = conversation.messages();
    assert_eq!(messages.len(), 5);
    assert!(matches!(&messages[2], Message::User(said)
        if said.starts_with("<summary>\nThe parser is mended") && said.contains("</summary>")));
    let asked = model.1.into_inner().unwrap();
    assert!(asked[0].contains("at most 100 words"), "{asked:?}");
}

#[test]
fn a_model_that_answers_what_waited_or_calls_a_tool_is_asked_once_more() {
    for first in [Told::Words("13 lines say so.".into()), Told::Nothing] {
        let model = Scripted::new(vec![first, note()]);
        assert_eq!(summed(&model).0, 2);
        let asked = model.1.into_inner().unwrap();
        assert!(
            asked[1].contains("replied to this once already"),
            "{asked:?}"
        );
    }
}

#[test]
fn where_no_note_comes_the_conversation_stays_as_it_was() {
    for answers in [
        vec![Told::Nothing, Told::Words("No.".into())],
        vec![Told::Unreached],
    ] {
        let (went, conversation) = summed(&Scripted::new(answers));
        assert_eq!(went, 0);
        assert_eq!(conversation.messages(), worked().messages());
    }
}

#[test]
fn a_summary_takes_less_of_a_small_window() {
    assert_eq!(words(13_000), 325);
    assert_eq!(words(1_000), FEWEST_WORDS);
    assert_eq!(words(900_000), MOST_WORDS);
}
