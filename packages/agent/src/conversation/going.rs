//! What goes out of a conversation that came to its size (C10): an output or an argument put away for
//! a pointer, a step taken out whole, the model's words after them, all of it summed up, and at the
//! very last what the person said before. The rules, the context and the goal the model is at stay.

use std::collections::HashSet;
use std::fmt::Write as _;

use contracts::chat::Message;

use super::gone::{Gone, WROTE, title};
use super::place::Before;
use super::{Conversation, cut};
use crate::history::{Desk, argument, is_pointer, worth};

/// Which words go with the steps they were said beside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Words {
    Stay,
    /// The model's.
    Go,
    /// The person's too, and the rest of what was said to the model.
    Theirs,
}

impl Conversation {
    /// The large arguments of the model's last calls put away for pointers: how many were.
    pub(crate) fn elide_last_given(&mut self, desk: &Desk) -> usize {
        let turn = |message: &Message| matches!(message, Message::Assistant { .. });
        let last = self.messages().iter().rposition(turn);
        last.map_or(0, |at| self.elide(at, desk))
    }

    /// Message `at`'s output, or its calls' large arguments, put away for pointers (see `history`);
    /// how many were.
    pub(crate) fn elide(&mut self, at: usize, desk: &Desk) -> usize {
        let place = self.messages.place_of(at);
        let failed = failed(self.messages().get(at..).unwrap_or_default());
        let titled = titled(self.messages(), at, desk);
        let gone = &mut self.gone;
        let went = self.messages.change(at, |message| match message {
            Message::ToolResult {
                id, content, seen, ..
            } => {
                *content = gone.put_away(place, (id, &titled), content, desk);
                seen.clear();
                1
            }
            Message::Assistant { calls, .. } => {
                let mut went = 0;
                for call in calls {
                    gone.did(call, failed.contains(&call.id), desk);
                    let head = title(call, desk);
                    for text in cut::texts(&mut call.arguments).filter(|text| worth(text)) {
                        let shelved = gone.take((place, WROTE), &head, text, desk);
                        let read = shelved.map(|shelved| shelved.read(0, None));
                        *text = argument(text.chars().count(), read.as_deref());
                        went += 1;
                    }
                }
                went
            }
            Message::System(_) | Message::User(_) | Message::Image { .. } => 0,
        });
        went.unwrap_or(0)
    }

    /// Take out the steps before place `upto`: each call with what it returned, but those of `kept`,
    /// and the `words` that are to go. How many calls went.
    pub(crate) fn fold(
        &mut self,
        upto: usize,
        words: Words,
        kept: &HashSet<String>,
        desk: &Desk,
    ) -> usize {
        let placed = &self.messages;
        let (opening, end) = (placed.opening(), placed.step_at(placed.index(upto)));
        let goal = placed.goal();
        let calls = self.gone.calls.len();
        let failed = failed(placed.all());
        for (at, (mut message, place)) in self.messages.take().enumerate() {
            let folded = (opening..end).contains(&at) && !goal.contains(&at);
            let taken = (words, kept, &failed);
            if folded && !self.gone.strip(&mut message, place, taken, desk) {
                continue;
            }
            // Words left with no calls between them read as one message.
            let last = self.messages().len().saturating_sub(1);
            if folded
                && let Some(more) = words_alone(&mut message)
                && self.messages.change(last, |said| {
                    words_alone(said).map(|said| write!(said, "\n\n{more}"))
                }) == Some(Some(Ok(())))
            {
                continue;
            }
            self.messages.keep(message, place);
        }
        self.gone.calls.len() - calls
    }

    /// Put `account`, the model's own of the work, in the place of what came before place `upto` but
    /// for what the person said and what is `kept`; of a longer one its start and its end, `most`
    /// tokens. How many calls went.
    pub(crate) fn sum_up(
        &mut self,
        upto: usize,
        (account, most): (&str, u64),
        kept: &HashSet<String>,
        desk: &Desk,
    ) -> usize {
        let start = self.messages.step_at(self.messages.index(upto));
        let upto = self.messages.place_of(start);
        let whole = Self {
            messages: self.messages.clone(),
            gone: self.gone.clone(),
            before: self.before.take(),
            ratio: self.ratio,
            settled: self.settled,
        };
        self.before = Some(Before {
            upto,
            whole: Box::new(whole),
        });
        self.untell();
        let went = self.fold(upto, Words::Go, kept, desk);
        let account = account.trim();
        self.gone.account = if account.len() as u64 / 4 <= most {
            account.to_string()
        } else {
            let shelved = (self.gone).take((upto, WROTE), "summed up", account, desk);
            cut::fitted(account, most, shelved.as_ref())
        };
        went
    }
}

impl Gone {
    /// Take out of `message` what a fold takes; whether anything of it is left.
    fn strip(
        &mut self,
        message: &mut Message,
        place: usize,
        (words, kept, failed): (Words, &HashSet<String>, &HashSet<String>),
        desk: &Desk,
    ) -> bool {
        match message {
            Message::System(_) => true,
            Message::User(text) | Message::Image { caption: text, .. } => {
                let goes = words == Words::Theirs;
                if goes {
                    self.take((place, WROTE), "the user said", text, desk);
                    self.said += 1;
                }
                !goes
            }
            Message::ToolResult { id, .. } if kept.contains(id) => true,
            Message::ToolResult { id, content, .. } => {
                self.output(place, id, content, desk);
                false
            }
            Message::Assistant {
                text,
                calls,
                carried,
            } => {
                let made = calls.len();
                for call in calls.iter_mut().filter(|call| !kept.contains(&call.id)) {
                    self.did(call, failed.contains(&call.id), desk);
                    let given: Vec<&str> = cut::texts(&mut call.arguments)
                        .map(|text| text.as_str())
                        .filter(|text| !is_pointer(text))
                        .collect();
                    let given = given.join("\n");
                    self.call(place, call, &given, desk);
                }
                calls.retain(|call| kept.contains(&call.id));
                // What a turn carried back is for all its calls: no host takes it without them.
                if calls.len() < made {
                    carried.clear();
                }
                if words != Words::Stay
                    && let Some(said) = text.take()
                {
                    self.take((place, WROTE), "said", &said, desk);
                }
                text.is_some() || !calls.is_empty()
            }
        }
    }
}

/// The title of the call whose output message `at` of `messages` is.
pub(super) fn titled(messages: &[Message], at: usize, desk: &Desk) -> String {
    let Some(Message::ToolResult { id, .. }) = messages.get(at) else {
        return String::new();
    };
    let made = (messages.iter().take(at).rev()).find_map(|message| match message {
        Message::Assistant { calls, .. } => calls.iter().find(|call| call.id == *id),
        Message::System(_)
        | Message::User(_)
        | Message::ToolResult { .. }
        | Message::Image { .. } => None,
    });
    made.map_or_else(String::new, |call| title(call, desk))
}

/// The ids of the calls of `messages` that did nothing useful.
fn failed(messages: &[Message]) -> HashSet<String> {
    let ids = messages.iter().filter_map(|message| match message {
        Message::ToolResult {
            id, failed: true, ..
        } => Some(id.clone()),
        Message::ToolResult { failed: false, .. }
        | Message::System(_)
        | Message::User(_)
        | Message::Assistant { .. }
        | Message::Image { .. } => None,
    });
    ids.collect()
}

/// The words of a turn of the model's that made no call.
fn words_alone(message: &mut Message) -> Option<&mut String> {
    if let Message::Assistant {
        text: Some(text),
        calls,
        ..
    } = message
        && calls.is_empty()
    {
        return Some(text);
    }
    None
}

#[cfg(test)]
#[path = "going_tests.rs"]
mod tests;
