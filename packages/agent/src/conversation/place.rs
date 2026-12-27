//! A conversation taken back to a place, whatever went out of it since, and asked something that is
//! not kept.

use contracts::chat::Message;

use super::Conversation;

/// The conversation as it was before it was summed up, and the place the summary stands before.
#[derive(Debug)]
pub(super) struct Before {
    pub(super) upto: usize,
    pub(super) whole: Box<Conversation>,
}

impl Conversation {
    /// Where the next message will stand: what a rewind to before it names, whatever goes out of the
    /// conversation meanwhile.
    pub fn place(&self) -> usize {
        self.messages.next()
    }

    /// The conversation as it was before message `to` was said ([`Conversation::place`]).
    pub fn rewind(&mut self, to: usize) {
        // A summary of what came later too tells what is to be undone: the conversation it was made
        // of comes back, with the shelf as long as it is by now.
        while let Some(before) = self.before.take_if(|before| to < before.upto) {
            let shelf = self.gone.shelf.take();
            *self = *before.whole;
            self.gone.shelf = shelf;
        }
        self.messages.before(to);
        // What the last pass left is no measure of a conversation taken back.
        self.settled = 0;
    }

    /// What `answer` makes of the conversation with `question` at its end, which is not kept.
    pub(crate) fn aside<T>(&mut self, question: String, answer: impl FnOnce(&[Message]) -> T) -> T {
        let place = self.place();
        self.messages.push(Message::User(question));
        let answered = answer(self.messages());
        self.messages.before(place);
        answered
    }
}
