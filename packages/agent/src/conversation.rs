//! The conversation as the agent keeps it: messages that only grow, so every turn reads its whole
//! prefix from the prompt cache, until it comes to its size and some of them go (`gone`). A result
//! too long for one message keeps its head and tail (`cut` where the window bears less). A picture
//! the person attached stays.

use std::collections::HashSet;

use contracts::chat::Message;
use contracts::tool::{Image, Seen};

use crate::history as fit;

mod cut;
mod going;
mod gone;
mod messages;
mod place;
mod told;

pub(crate) use going::Words;
use gone::Gone;
pub(crate) use messages::Messages;
use place::Before;

/// Characters one tool result may take (about 22k tokens). A last resort only: each tool keeps its
/// own output under this (a command's streams), so the model is never told it saw a whole output
/// whose middle was cut here.
const MAX_RESULT: usize = 90_000;
/// Said of a result whose pictures were let go: its words name them still.
const UNSEEN: &str =
    "\n(What this showed is let go, to save room: take it again if you still need it.)";
/// And of one whose host refused them.
const REFUSED: &str = "\n(The model's host refused what this showed, so you do not see it.)";
/// What a call left without a result (a run that ended mid-turn) is answered with.
const UNANSWERED: &str = "The call was not carried out: the run ended first.";

/// The messages, and what is known of them.
#[derive(Debug)]
pub struct Conversation {
    messages: Messages,
    /// Real tokens per estimated one, as the model's last usage measured them: kept from task to
    /// task, so a follow-up's first request is not sized as if nothing were known (an estimate
    /// that runs high would open the history's gate and rewrite a prefix the cache holds).
    ratio: f64,
    /// Real tokens the history's last pass left it at: a pass that could not get down to its
    /// target (what no stage elides came to more) opens again only once the conversation has
    /// grown a pass's headroom past it.
    settled: u64,
    gone: Gone,
    /// What it was before it was summed up, for a rewind.
    before: Option<Before>,
}

impl Conversation {
    pub(crate) fn new(system: &str) -> Self {
        // A system prompt alone leaves no call open.
        Self::of(vec![Message::System(system.to_string())], "")
    }

    /// Real tokens per estimated one, as last measured.
    pub(crate) fn ratio(&self) -> f64 {
        self.ratio
    }

    pub(crate) fn measured(&mut self, ratio: f64) {
        self.ratio = ratio;
    }

    /// Real tokens the history's last pass left the conversation at.
    pub(crate) fn settled(&self) -> u64 {
        self.settled
    }

    pub(crate) fn settle(&mut self, tokens: u64) {
        self.settled = tokens;
    }

    /// Let go of what earlier turns carried back for a model other than `model` (each value
    /// names its own): no provider sends it to another.
    pub(crate) fn for_model(&mut self, model: &str) {
        let another = |message: &Message| match message {
            Message::Assistant { carried, .. } => carried.iter().any(|kept| kept["model"] != model),
            Message::System(_)
            | Message::User(_)
            | Message::ToolResult { .. }
            | Message::Image { .. } => false,
        };
        for at in 0..self.messages().len() {
            if self.messages().get(at).is_some_and(another) {
                self.messages.change(at, |message| {
                    if let Message::Assistant { carried, .. } = message {
                        carried.retain(|kept| kept["model"] == model);
                    }
                });
            }
        }
    }

    /// Let message `at`'s carried go as far as `shed` says it may (see `history`): 1 when it
    /// changed. A value `shed` left null had nothing else, and goes.
    pub(crate) fn shed(&mut self, at: usize, shed: &fit::Shed) -> usize {
        let carries = |message: &Message| matches!(message, Message::Assistant { carried, .. } if !carried.is_empty());
        if !self.messages().get(at).is_some_and(carries) {
            return 0;
        }
        let changed = self.messages.change(at, |message| {
            let mut changed = false;
            if let Message::Assistant { carried, .. } = message {
                for kept in carried.iter_mut() {
                    changed |= shed(kept);
                }
                carried.retain(|kept| !kept.is_null());
            }
            changed
        });
        usize::from(changed == Some(true))
    }

    /// A conversation that goes on from `messages` (another's, as its last request sent them):
    /// the calls they leave open are answered with `unanswered`, as results, not failures.
    pub fn of(messages: Vec<Message>, unanswered: &str) -> Self {
        let mut conversation = Self {
            messages: Messages::of(messages),
            ratio: 1.0,
            settled: 0,
            gone: Gone::default(),
            before: None,
        };
        for id in conversation.open_calls() {
            conversation.push(Message::ToolResult {
                id,
                content: unanswered.to_string(),
                seen: vec![],
                failed: false,
            });
        }
        conversation
    }

    pub fn messages(&self) -> &[Message] {
        self.messages.all()
    }

    /// The messages with their sizes and places.
    pub(crate) fn placed(&self) -> &Messages {
        &self.messages
    }

    /// What the model said in its last turn, beside its calls: empty when it only called.
    pub(crate) fn last_said(&self) -> &str {
        let last = self
            .messages()
            .iter()
            .rev()
            .find_map(|message| match message {
                Message::Assistant { text, .. } => Some(text.as_deref()),
                Message::System(_)
                | Message::User(_)
                | Message::ToolResult { .. }
                | Message::Image { .. } => None,
            });
        last.flatten().unwrap_or_default()
    }

    pub(crate) fn push(&mut self, message: Message) {
        self.messages.push(message);
    }

    /// Answer every tool call left without a result, so the conversation can go on: a model
    /// refuses one whose calls are not all answered.
    pub(crate) fn close_open_calls(&mut self) {
        for id in self.open_calls() {
            self.failure(&id, UNANSWERED);
        }
    }

    /// The calls with no result yet: the answered ids gathered in one pass, then each call's
    /// looked up.
    fn open_calls(&self) -> Vec<String> {
        let mut answered = HashSet::new();
        let mut calls = vec![];
        for message in self.messages() {
            match message {
                Message::Assistant { calls: made, .. } => calls.extend(made),
                Message::ToolResult { id, .. } => {
                    answered.insert(id.as_str());
                }
                Message::System(_) | Message::User(_) | Message::Image { .. } => {}
            }
        }
        (calls.into_iter())
            .filter(|call| !answered.contains(call.id.as_str()))
            .map(|call| call.id.clone())
            .collect()
    }

    /// A tool's result for the call `id`: its report.
    pub(crate) fn result(&mut self, id: &str, report: &str) {
        self.push(Message::ToolResult {
            id: id.to_string(),
            content: shortened(report),
            seen: vec![],
            failed: false,
        });
    }

    /// `more` said at the end of the last call's result, which no request has carried yet.
    pub(crate) fn add_to_result(&mut self, more: &str) {
        self.change_result(|content, _| content.push_str(more));
    }

    /// What the last call's result showed, beside its words.
    pub(crate) fn see(&mut self, shown: Vec<Seen>) {
        self.change_result(|_, seen| *seen = shown);
    }

    /// The last message changed by `change`, where it is a call's result: its words and what it showed.
    fn change_result(&mut self, change: impl FnOnce(&mut String, &mut Vec<Seen>)) {
        let last = self.messages().len().saturating_sub(1);
        self.messages.change(last, |message| {
            if let Message::ToolResult { content, seen, .. } = message {
                change(content, seen);
            }
        });
    }

    /// Let go of what the oldest results showed once there are more than `most` pictures and
    /// documents, or their bytes come to more than `heaviest`, until half of either is left: how
    /// many went. What the last result showed stays.
    pub(crate) fn lighten(&mut self, most: usize, heaviest: usize) -> usize {
        let size = |message: &Message| {
            let bytes = message.seen().iter().map(|it| it.media.data().len());
            (message.seen().len(), bytes.sum::<usize>())
        };
        let sizes: Vec<(usize, usize)> = self.messages().iter().map(size).collect();
        let mut held = (sizes.iter()).fold((0, 0), |all, one| (all.0 + one.0, all.1 + one.1));
        let all = held.0;
        if held.0 <= most && held.1 <= heaviest {
            return 0;
        }
        let last = sizes.iter().rposition(|(count, _)| *count > 0);
        for (at, (count, bytes)) in sizes.into_iter().enumerate() {
            if (held.0 <= most / 2 && held.1 <= heaviest / 2) || Some(at) == last {
                break;
            }
            self.unsee(at, UNSEEN);
            held = (held.0 - count, held.1 - bytes);
        }
        all - held.0
    }

    /// Let go of what every result showed, its host refusing it: how many went.
    pub(crate) fn blind(&mut self) -> usize {
        (0..self.messages().len())
            .map(|at| self.unsee(at, REFUSED))
            .sum()
    }

    /// Message `at` without what it showed, if it showed any, its words saying `why`: how many went.
    fn unsee(&mut self, at: usize, why: &str) -> usize {
        let shows = |message: &Message| !message.seen().is_empty();
        if !self.messages().get(at).is_some_and(shows) {
            return 0;
        }
        let went = self.messages.change(at, |message| match message {
            Message::ToolResult { seen, content, .. } => {
                content.push_str(why);
                std::mem::take(seen).len()
            }
            Message::System(_)
            | Message::User(_)
            | Message::Assistant { .. }
            | Message::Image { .. } => 0,
        });
        went.unwrap_or(0)
    }

    /// A picture the person attached to their message, named as they named it.
    pub(crate) fn attach(&mut self, name: &str, image: Image) {
        let caption = format!(
            "The person attached {name} ({}x{}).",
            image.width, image.height
        );
        // Kept for good: it is what the person asked about.
        self.push(Message::Image { caption, image });
    }

    /// The tokens the conversation takes, estimated.
    pub(crate) fn tokens(&self) -> u64 {
        self.messages.tokens()
    }

    /// A call that did nothing useful, and why.
    pub(crate) fn failure(&mut self, id: &str, why: &str) {
        self.push(Message::ToolResult {
            id: id.to_string(),
            content: shortened(why),
            seen: vec![],
            failed: true,
        });
    }
}

/// `text` within `MAX_RESULT` characters: its head and tail, and how much was cut between them.
fn shortened(text: &str) -> String {
    let count = text.chars().count();
    if count <= MAX_RESULT {
        return text.to_string();
    }
    let keep = MAX_RESULT / 2;
    let head: String = text.chars().take(keep).collect();
    let tail: String = text.chars().skip(count - keep).collect();
    format!("{head}\n… {} characters cut …\n{tail}", count - 2 * keep)
}

#[cfg(test)]
#[path = "conversation_tests.rs"]
mod tests;
