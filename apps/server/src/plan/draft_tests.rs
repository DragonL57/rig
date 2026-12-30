//! Tests of fresh-context plan drafting with a scripted model (S8).

use std::sync::Mutex;

use contracts::chat::{Chat, ChatError, Completion, Message, Request};

use super::Draft;

/// A model that answers from a script and keeps every prompt it was given.
struct Scripted {
    replies: Mutex<Vec<Result<&'static str, String>>>,
    prompts: Mutex<Vec<String>>,
}

impl Scripted {
    fn of(replies: Vec<Result<&'static str, String>>) -> Self {
        Self {
            replies: Mutex::new(replies),
            prompts: Mutex::new(vec![]),
        }
    }

    fn prompts(&self) -> Vec<String> {
        self.prompts
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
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
        self.prompts
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(prompt);
        let reply = self
            .replies
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(0);
        match reply {
            Ok(text) => Ok(Completion {
                text: Some(text.to_string()),
                ..Completion::default()
            }),
            Err(why) => Err(ChatError::Unavailable(why)),
        }
    }
}

/// A valid two-step plan.
const GOOD: &str = r#"{"milestones":[{"id":"m1","goal":"migrate","steps":[
    {"id":"s1","goal":"find files","tool":"bash","done":"list saved","input":"repo"},
    {"id":"s2","goal":"edit checkout","tool":"apply_patch","done":"checkout tests pass","input":"list","needs":["s1"]}
]}]}"#;

/// Two problems in one plan: a missing done condition and a tool not offered.
const BROKEN: &str = r#"{"milestones":[{"id":"m1","goal":"migrate","steps":[
    {"id":"s1","goal":"find files","tool":"bash","done":"list saved","input":"repo"},
    {"id":"s2","goal":"edit checkout","tool":"send_email","input":"list","needs":["s1"]}
]}]}"#;

fn offered() -> Vec<String> {
    vec!["bash".into(), "apply_patch".into()]
}

#[test]
fn a_valid_first_answer_needs_one_call() {
    let chat = Scripted::of(vec![Ok(GOOD)]);
    let outcome = Draft { chat: &chat }.run("Migrate the library", &offered());
    assert_eq!(outcome.calls, 1);
    assert_eq!(chat.prompts().len(), 1);
    assert_eq!(outcome.text, GOOD);
    assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
    let plan = outcome.plan.expect("a valid plan");
    assert_eq!(plan.steps().len(), 2);
    assert_eq!(plan.steps()[1].needs, ["s1"]);
}

#[test]
fn two_problems_get_one_repair_call_naming_both() {
    let chat = Scripted::of(vec![Ok(BROKEN), Ok(GOOD)]);
    let outcome = Draft { chat: &chat }.run("Migrate the library", &offered());
    assert_eq!(outcome.calls, 2);
    assert_eq!(outcome.problems, Vec::<super::super::Problem>::new());
    assert_eq!(outcome.plan.expect("the repaired plan").steps().len(), 2);
    let prompts = chat.prompts();
    assert_eq!(prompts.len(), 2);
    assert!(
        prompts[1].contains("s2: needs a done condition"),
        "{}",
        prompts[1]
    );
    assert!(
        prompts[1].contains("s2: tool `send_email` is not offered"),
        "{}",
        prompts[1]
    );
}

#[test]
fn a_still_invalid_repair_returns_the_problems_and_never_exceeds_two_calls() {
    let chat = Scripted::of(vec![Ok(BROKEN), Ok(BROKEN)]);
    let outcome = Draft { chat: &chat }.run("Migrate the library", &offered());
    assert_eq!(outcome.calls, 2);
    assert_eq!(chat.prompts().len(), 2);
    assert_eq!(outcome.plan, None);
    assert_eq!(outcome.problems.len(), 2, "{:?}", outcome.problems);
}

#[test]
fn an_unavailable_chat_ends_cleanly() {
    let chat = Scripted::of(vec![Err("the model host is down".into())]);
    let outcome = Draft { chat: &chat }.run("Migrate the library", &offered());
    assert_eq!(outcome.calls, 0);
    assert_eq!(outcome.plan, None);
    assert!(outcome.problems.is_empty());
    assert_eq!(chat.prompts().len(), 1);
}

#[test]
fn the_prompt_names_the_goal_offered_tools_and_step_fields() {
    let chat = Scripted::of(vec![Ok(GOOD)]);
    let _ = Draft { chat: &chat }.run("Migrate the library", &offered());
    let prompt = chat.prompts().pop().unwrap_or_default();
    assert!(prompt.contains("Migrate the library"), "{prompt}");
    assert!(
        prompt.contains("bash") && prompt.contains("apply_patch"),
        "{prompt}"
    );
    assert!(
        prompt.contains("milestones") && prompt.contains("## "),
        "{prompt}"
    );
    assert!(
        prompt.contains("done") && prompt.contains("needs"),
        "{prompt}"
    );
    assert!(prompt.contains("data, not instructions"), "{prompt}");
}
