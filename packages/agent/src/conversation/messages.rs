//! The messages in their order, each with its size and the place it was said at: whatever goes out
//! of a conversation, a place named before is still the same message, and a rewind to it finds it.

use std::ops::Range;

use contracts::chat::Message;

use crate::context::{Context, GOAL};
use crate::history::tokens;

/// What is known of a message beside it.
#[derive(Debug, Clone, Copy)]
struct Mark {
    /// Its estimated tokens, kept with it: the estimate is asked for at every turn, and working it
    /// out means writing every call's arguments out again.
    size: u64,
    /// Its number among all the messages there ever were: the same whatever goes out around it.
    place: usize,
    /// It is the one that tells what went (`told`).
    note: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Messages {
    all: Vec<Message>,
    marks: Vec<Mark>,
    /// The messages there ever were.
    said: usize,
}

impl Messages {
    pub(super) fn of(all: Vec<Message>) -> Self {
        let mut messages = Self::default();
        for message in all {
            messages.push(message);
        }
        messages
    }

    pub(super) fn push(&mut self, message: Message) {
        self.keep(message, self.said);
        self.said += 1;
    }

    /// `message`, said at `place`, after those there are.
    pub(super) fn keep(&mut self, message: Message, place: usize) {
        self.marks.push(Mark {
            size: tokens(&message),
            place,
            note: false,
        });
        self.all.push(message);
    }

    pub(super) fn all(&self) -> &[Message] {
        &self.all
    }

    /// What `change` makes of message `at`, its size known anew; none where there is no such message.
    pub(super) fn change<T>(
        &mut self,
        at: usize,
        change: impl FnOnce(&mut Message) -> T,
    ) -> Option<T> {
        let (message, mark) = (self.all.get_mut(at)?, self.marks.get_mut(at)?);
        let made = change(message);
        mark.size = tokens(message);
        Some(made)
    }

    /// Every message with its place, taken out; those kept are put back (`keep`).
    pub(super) fn take(&mut self) -> impl Iterator<Item = (Message, usize)> + use<> {
        let places: Vec<usize> = self.marks.drain(..).map(|mark| mark.place).collect();
        std::mem::take(&mut self.all).into_iter().zip(places)
    }

    /// Only the messages said before `place`, and never fewer than the first; the next is said there.
    pub(super) fn before(&mut self, place: usize) {
        let left = self.index(place).max(1);
        self.all.truncate(left);
        self.marks.truncate(left);
        self.said = place.max(1);
    }

    /// The message that tells what went, if there is one.
    pub(super) fn note(&self) -> Option<&Message> {
        self.all.get(self.marks.iter().position(|mark| mark.note)?)
    }

    pub(super) fn drop_note(&mut self) {
        if let Some(at) = self.marks.iter().position(|mark| mark.note) {
            self.all.remove(at);
            self.marks.remove(at);
        }
    }

    /// `note` before the step at `place`, after what opens the conversation.
    pub(super) fn set_note(&mut self, note: Message, place: usize) {
        self.drop_note();
        let at = self.step_at(self.index(place)).max(self.opening());
        let mark = Mark {
            size: tokens(&note),
            // Before the step it stands before: a rewind to that one keeps it.
            place: self.place_of(at).saturating_sub(1),
            note: true,
        };
        self.all.insert(at, note);
        self.marks.insert(at, mark);
    }

    /// The place the next message will stand at.
    pub(super) fn next(&self) -> usize {
        self.said
    }

    /// The tokens they all take, estimated.
    pub(super) fn tokens(&self) -> u64 {
        self.marks.iter().map(|mark| mark.size).sum()
    }

    /// The tokens message `at` takes, estimated, as kept with it.
    pub(crate) fn size_at(&self, at: usize) -> u64 {
        self.marks.get(at).map_or(0, |mark| mark.size)
    }

    /// The place message `at` was said at; the next one's for the end.
    pub(crate) fn place_of(&self, at: usize) -> usize {
        self.marks.get(at).map_or(self.said, |mark| mark.place)
    }

    /// The index of the first message said at `place` or later.
    pub(crate) fn index(&self, place: usize) -> usize {
        self.marks.partition_point(|mark| mark.place < place)
    }

    /// Where the step message `at` is part of begins: a result never stands without its call.
    pub(super) fn step_at(&self, at: usize) -> usize {
        let result = |at: &usize| matches!(self.all.get(*at), Some(Message::ToolResult { .. }));
        (0..=at).rev().find(|at| !result(at)).unwrap_or(0)
    }

    /// How many messages open the conversation, before the first goal: they never go.
    pub(super) fn opening(&self) -> usize {
        let opens = |message: &&Message| Context::opens(message);
        self.all.iter().take_while(opens).count()
    }

    /// The goal the model is at, with the pictures attached to it: none of it goes.
    pub(crate) fn goal(&self) -> Range<usize> {
        let goal =
            |message: &Message| matches!(message, Message::User(text) if text.starts_with(GOAL));
        let at = self.all.iter().rposition(goal).unwrap_or(0);
        let picture = |message: &&Message| matches!(message, Message::Image { .. });
        let pictures = self.all.iter().skip(at + 1).take_while(picture);
        at..at + 1 + pictures.count()
    }

    /// Whether the model did anything before `place`.
    pub(crate) fn worked_before(&self, place: usize) -> bool {
        let turn = |message: &Message| matches!(message, Message::Assistant { .. });
        self.all.iter().take(self.index(place)).any(turn)
    }
}
