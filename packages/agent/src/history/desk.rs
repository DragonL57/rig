//! What the app has for what goes out of a conversation (C1, C3): the core opens no file and knows no
//! tool.

use contracts::chat::ToolCall;

/// Where the whole text of what goes out of a conversation is: a file that only grows, and how many
/// lines it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelf {
    pub file: String,
    pub lines: usize,
}

/// Puts a text at the end of a conversation's shelf, a new one where it has none yet: the shelf as
/// it is then, none where the text could not be kept (C1: the app's to do).
pub type Shelve = dyn Fn(Option<&Shelf>, &str) -> Option<Shelf> + Send + Sync;

/// The files a call changed, as the app that knows the tool says them (C3): what a model most often
/// needs to know it did, and what a summary drops first.
pub type Changes = dyn Fn(&ToolCall) -> Vec<String> + Send + Sync;

/// What a call was, in a line, as the app that knows the tool says it (C3).
pub type Titles = dyn Fn(&ToolCall) -> String + Send + Sync;

/// What the app has for what goes out of a conversation: where its whole text is put, what each call
/// changed and what it was.
pub struct Desk {
    pub shelve: Box<Shelve>,
    pub changes: Box<Changes>,
    pub titles: Box<Titles>,
}

impl Default for Desk {
    /// No shelf, no call known to change anything, and each called by its tool's name.
    fn default() -> Self {
        Self {
            shelve: Box::new(|_, _| None),
            changes: Box::new(|_| vec![]),
            titles: Box::new(|call| call.name.clone()),
        }
    }
}
