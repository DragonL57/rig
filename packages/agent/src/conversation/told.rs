//! The one message that stands for all that went out of a conversation (C10): the model's own account
//! of it where it gave one, how much went and where its whole text is, the files changed, the long
//! outputs by their commands with the lines each is at, and the names met in it.

use std::collections::HashSet;
use std::fmt::Write as _;

use contracts::chat::Message;

use super::gone::Gone;
use super::{Conversation, cut};
use crate::history::names::names;

/// Of the room there is to say what went, one part in so many is the most its files take, and its
/// outputs; the names have the rest.
const PART: u64 = 5;

impl Gone {
    /// What is said of all that went, with at most `most` tokens of its files, its outputs and those of
    /// its names that are not `held`.
    fn told(&self, held: &HashSet<&str>, now: usize, most: u64) -> String {
        let mut told = String::new();
        if !self.account.is_empty() {
            let _ = writeln!(
                told,
                "<summary>\n{}\n</summary>\nThe summary is your own, written as what it covers was \
                 taken out. It says what you held true then: check what you rely on.",
                self.account
            );
        }
        let _ = write!(
            told,
            "<taken_out>\nTo save context, {} went out of this conversation up to here.",
            self.went()
        );
        if let Some(shelf) = &self.shelf {
            let _ = write!(
                told,
                " None of it is lost: the whole text is in {}. What you do not find here, search for \
                 there (`rg -n`) before you run a command for it again, guess it or answer that it \
                 is not known.",
                shelf.file
            );
        }
        let (mut held, mut left) = (held.clone(), most);
        held.extend(names(&self.account));
        let files = self.files(most / PART);
        let outputs = self.outputs(most / PART);
        for (what, said) in [
            ("Files changed in it: ", &files),
            (
                "Long outputs in it, the latest first, each with its lines there:",
                &outputs,
            ),
        ] {
            if !said.is_empty() {
                let _ = write!(told, "\n{what}{said}");
                held.extend(names(said));
                left = left.saturating_sub(said.len() as u64 / 4);
            }
        }
        let names = self.names.told(&held, now, left);
        if !names.is_empty() {
            let _ = write!(told, "\nNames met in it: {names}");
        }
        told.push_str("\n</taken_out>");
        told
    }

    /// How much went, in words.
    fn went(&self) -> String {
        let went = [
            (self.calls.len(), "calls with what they returned"),
            (self.outputs.len(), "outputs of calls"),
            (self.said, "messages of the user's"),
        ];
        let went = went.iter().filter(|(count, _)| *count > 0);
        let went: Vec<String> = went
            .map(|(count, what)| format!("{count} {what}"))
            .collect();
        went.join(" and ")
    }

    /// The files changed, in at most `most` tokens: those changed last, and how many more there were.
    fn files(&self, most: u64) -> String {
        let told = fitting(self.changed.iter().rev().cloned(), most);
        let more = self.changed.len() - told.len();
        match (told.is_empty(), more) {
            (_, 0) => told.join(", "),
            (true, more) => format!("{more} files"),
            (false, more) => format!("{} and {more} more", told.join(", ")),
        }
    }

    /// The long outputs, in at most `most` tokens: the latest, and how to find those before them.
    fn outputs(&self, most: u64) -> String {
        let long = (self.calls.iter().rev())
            .filter_map(|went| went.returned.map(|lines| (went, lines)))
            .map(|(went, (first, last))| format!("\n- {}: {first}-{last}", went.title));
        let told = fitting(long.clone(), most);
        let more = long.count() - told.len();
        let mut told = told.concat();
        if more > 0 {
            let _ = write!(
                told,
                "\n- {more} before them: `rg -n '^#### returned'` lists all"
            );
        }
        told
    }
}

/// The first of `texts` that `most` tokens hold.
fn fitting(texts: impl Iterator<Item = String>, most: u64) -> Vec<String> {
    let mut room = usize::try_from(most * 4).unwrap_or(usize::MAX);
    let fits = |text: &String| {
        let fits = text.len() + 2 <= room;
        room = room.saturating_sub(text.len() + 2);
        fits
    };
    texts.take_while(fits).collect()
}

impl Conversation {
    /// What is said of what went, if anything.
    pub(crate) fn told(&self) -> &str {
        let note = self.messages.note();
        note.and_then(|note| cut::read(note).pop())
            .unwrap_or_default()
    }

    /// Take back what was said of what went.
    pub(crate) fn untell(&mut self) {
        self.messages.drop_note();
    }

    /// Say what went, in one message before the step at place `upto`, with at most `most` tokens of
    /// files, outputs and names; what was said of it before goes. Nothing is said while nothing went.
    pub(crate) fn tell_gone(&mut self, upto: usize, most: u64) {
        self.untell();
        if self.gone.calls.len() + self.gone.outputs.len() + self.gone.said == 0 {
            return;
        }
        let held: HashSet<&str> = (self.messages().iter())
            .flat_map(cut::read)
            .flat_map(names)
            .collect();
        let told = self.gone.told(&held, self.place(), most);
        self.messages.set_note(Message::User(told), upto);
    }
}
