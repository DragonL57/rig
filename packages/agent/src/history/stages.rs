//! What a trim takes, least valuable first: the reasoning old turns carried back, old outputs but
//! those the app keeps, large arguments; then old steps whole and the model's old words; and of what
//! the person said the middle of what is long, and at the very last their oldest messages.

use contracts::chat::Message;

use super::size::large;
use super::{Frame, Shed, Stage, tokens, worth};
use crate::context::Context;
use crate::conversation::{Conversation, Words};

/// The tokens an old message of the person's keeps, its start and its end, once nothing else is
/// left to take.
const ASKED: u64 = 400;

/// The reasoning old turns carried back, as far as the provider's `shed` lets it go.
pub(super) struct Reasoning {
    pub(super) shed: Box<Shed>,
}

impl Stage for Reasoning {
    fn name(&self) -> &'static str {
        "thoughts"
    }

    fn run(&self, conversation: &mut Conversation, frame: &Frame) -> usize {
        // The model's last turn keeps its reasoning, however far its results pushed it from the
        // end: a provider may take its next request only with it (thinking in a tool loop).
        let last = (conversation.messages().iter())
            .rposition(|message| matches!(message, Message::Assistant { .. }));
        pass(
            conversation,
            frame,
            frame.target,
            |conversation, at| match Some(at) == last {
                true => 0,
                false => conversation.shed(at, &*self.shed),
            },
        )
    }
}

/// Tool outputs, any worth eliding but those the app keeps.
pub(super) struct Outputs;

impl Stage for Outputs {
    fn name(&self) -> &'static str {
        "outputs"
    }

    fn run(&self, conversation: &mut Conversation, frame: &Frame) -> usize {
        elide(conversation, frame, |message| {
            matches!(message, Message::ToolResult { id, content, seen, .. }
                if (worth(content) || !seen.is_empty()) && !frame.kept.contains(id))
        })
    }
}

/// The large arguments of tool calls: what an edit wrote is on disk.
pub(super) struct Arguments;

impl Stage for Arguments {
    fn name(&self) -> &'static str {
        "call arguments"
    }

    fn run(&self, conversation: &mut Conversation, frame: &Frame) -> usize {
        elide(conversation, frame, |message| {
            matches!(message, Message::Assistant { calls, .. }
                if calls.iter().any(|call| large(&call.arguments)))
        })
    }
}

/// Steps whole: in a long session the short commands and what little each printed come to more
/// than the outputs did.
pub(super) struct Steps;

impl Stage for Steps {
    fn name(&self) -> &'static str {
        "steps"
    }

    fn run(&self, conversation: &mut Conversation, frame: &Frame) -> usize {
        fold(conversation, frame, Words::Stay)
    }
}

/// What the model said beside its steps: it says where the work was going, so it goes after them.
pub(super) struct Spoken;

impl Stage for Spoken {
    fn name(&self) -> &'static str {
        "old answers"
    }

    fn run(&self, conversation: &mut Conversation, frame: &Frame) -> usize {
        let before = conversation.messages().len();
        fold(conversation, frame, Words::Go);
        before - conversation.messages().len()
    }
}

/// What is long of what was said to the model (a log pasted, an agent's answer), cut to its start and
/// its end. The goal it is at stays whole.
pub(super) struct Asked;

impl Stage for Asked {
    fn name(&self) -> &'static str {
        "long messages cut"
    }

    fn run(&self, conversation: &mut Conversation, frame: &Frame) -> usize {
        let goal = conversation.placed().goal();
        pass(conversation, frame, frame.theirs, |conversation, at| {
            let message = &conversation.messages()[at];
            let said = matches!(message, Message::User(_)) && !Context::opens(message);
            match said && !goal.contains(&at) && conversation.placed().size_at(at) > 2 * ASKED {
                true => conversation.cut(at, ASKED, frame.desk),
                false => 0,
            }
        })
    }
}

/// What was said to the model before, oldest first, all but the goal it is at: only where the model's
/// own limit is passed with all else gone.
pub(super) struct Theirs;

impl Stage for Theirs {
    fn name(&self) -> &'static str {
        "old messages"
    }

    fn run(&self, conversation: &mut Conversation, frame: &Frame) -> usize {
        if !frame.pressed {
            return 0;
        }
        let before = conversation.messages().len();
        fold(conversation, frame, Words::Theirs);
        before - conversation.messages().len()
    }
}

/// Elide the messages before the frame's tail that a stage `owns`, oldest first, until the
/// frame's target.
fn elide(conversation: &mut Conversation, frame: &Frame, owns: impl Fn(&Message) -> bool) -> usize {
    pass(
        conversation,
        frame,
        frame.target,
        |conversation, at| match conversation.messages().get(at).is_some_and(&owns) {
            true => conversation.elide(at, frame.desk),
            false => 0,
        },
    )
}

/// `act` on each message before the frame's tail, oldest first, until the conversation is down to
/// `target`: how much it did. The size is counted once and kept by what each act took out, not read
/// again from the whole conversation.
fn pass(
    conversation: &mut Conversation,
    frame: &Frame,
    target: u64,
    mut act: impl FnMut(&mut Conversation, usize) -> usize,
) -> usize {
    let mut estimate = conversation.tokens();
    let mut done = 0;
    for at in 0..conversation.placed().index(frame.tail) {
        if frame.real(estimate) <= target {
            break;
        }
        let before = conversation.placed().size_at(at);
        done += act(conversation, at);
        estimate = estimate - before + conversation.placed().size_at(at);
    }
    done
}

/// Take out the oldest steps before the frame's tail, as few as bring the conversation down to where
/// `words` are taken to, and never the newest of them: how many calls went.
fn fold(conversation: &mut Conversation, frame: &Frame, words: Words) -> usize {
    let goal = conversation.placed().goal();
    let takes = |at: usize| match goal.contains(&at) {
        true => 0,
        false => taken(&conversation.messages()[at], frame, words),
    };
    let target = match words {
        Words::Stay | Words::Go => frame.target,
        Words::Theirs => frame.theirs,
    };
    let (mut stays, mut last) = (0, conversation.placed().index(frame.tail));
    while last > 0 && stays + takes(last - 1) <= frame.least {
        last -= 1;
        stays += takes(last);
    }
    let (mut estimate, mut upto) = (conversation.tokens(), 0);
    while upto < last && frame.real(estimate) > target {
        estimate = estimate.saturating_sub(takes(upto));
        upto += 1;
    }
    let upto = conversation.placed().place_of(upto);
    conversation.fold(upto, words, &frame.kept, frame.desk)
}

/// The tokens a fold takes of `message`.
fn taken(message: &Message, frame: &Frame, words: Words) -> u64 {
    match message {
        Message::System(_) => 0,
        Message::User(_) | Message::Image { .. } => match words {
            Words::Stay | Words::Go => 0,
            Words::Theirs if Context::opens(message) => 0,
            Words::Theirs => tokens(message),
        },
        Message::ToolResult { id, .. } if frame.kept.contains(id) => 0,
        Message::ToolResult { .. } => tokens(message),
        Message::Assistant { text, calls, .. } => {
            let stay = calls.iter().filter(|call| frame.kept.contains(&call.id));
            let stay: usize = stay.map(|call| call.arguments.to_string().len()).sum();
            let said = match words {
                Words::Stay => text.as_deref().map_or(0, str::len),
                Words::Go | Words::Theirs => 0,
            };
            tokens(message).saturating_sub((stay + said) as u64 / 4 + 1)
        }
    }
}
