//! What a conversation opens with after the rules: what lasts from session to session first, then
//! what is this session's alone, so a new session reads the first from the prompt cache (C4).

use contracts::chat::Message;

/// The tag the context is said in.
const TAG: &str = "<context>";
/// What a goal begins with, apart from all else that is said to the model.
pub(crate) const GOAL: &str = "Goal: ";

/// What the app says of where the agent works, each part a message of its own; an empty one is
/// not said.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    /// The same in every session of a workspace: the instructions.
    pub lasting: &'a str,
    /// This session's: where, when and how it runs, and what it found there.
    pub now: &'a str,
}

impl Context<'_> {
    fn parts(&self) -> impl Iterator<Item = &str> {
        let parts = [self.lasting, self.now].into_iter().map(str::trim);
        parts.filter(|part| !part.is_empty())
    }

    pub(crate) fn messages(&self) -> impl Iterator<Item = Message> {
        self.parts()
            .map(|part| Message::User(format!("{TAG}\n{part}\n</context>")))
    }

    /// Whether `message` is one a conversation opens with, before its first goal: the rules, or this.
    pub(crate) fn opens(message: &Message) -> bool {
        match message {
            Message::System(_) => true,
            Message::User(text) => text.starts_with(TAG),
            Message::Assistant { .. } | Message::ToolResult { .. } | Message::Image { .. } => false,
        }
    }

    /// All of it as one text, for a record of the run.
    pub(crate) fn whole(&self) -> String {
        self.parts().collect::<Vec<_>>().join("\n\n")
    }
}
