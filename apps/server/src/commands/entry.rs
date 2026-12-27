//! What is typed at a session's prompt: the slash commands and the help.

use protocol::{LESS_REASONING, MORE_REASONING, SHIFT_TAB};

pub(crate) const HELP: &str = include_str!("entry/help.txt");

/// One entry at the prompt.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Task(String),
    Login,
    /// `/model`: a model of a provider signed in to, and its reasoning level.
    Model,
    /// `/autocompact`, and the size and the way typed after it (none: chosen on a screen).
    Autocompact(String),
    New,
    Status,
    Help,
    Exit,
    /// `/mode`: the modes, the current one marked.
    Modes,
    /// `/mode <name>`, a mode's name or not.
    Switch(String),
    /// Shift+Tab.
    CycleMode,
    /// Shift+Up or Shift+Down: the next level the model takes, up or down.
    Reasoning(bool),
    /// `/rewind` (also `/undo`): back to before one of the conversation's tasks.
    Rewind,
    Diff,
    Copy,
    Usage,
    /// A `/command` that is not one.
    Unknown(String),
}

/// What `/` offers in the interface: each command and what it does.
pub(crate) fn commands() -> Vec<(String, String)> {
    [
        ("help", "the commands and keys"),
        ("model", "choose the model and its reasoning level"),
        (
            "login",
            "sign in to a provider, then choose its model and reasoning",
        ),
        ("mode", "show the modes, or switch: /mode plan"),
        (
            "autocompact",
            "when a conversation is compacted, and how: /autocompact 200k summary",
        ),
        (
            "rewind",
            "the conversation back to before a task; the files stay",
        ),
        ("diff", "the changes since the last commit, new files too"),
        ("init", "write an AGENTS.md for this project"),
        ("copy", "copy the last answer"),
        ("usage", "what the session spent"),
        ("new", "open a new session; this one goes on"),
        ("status", "the model, the workspace, the mode, the session"),
        ("exit", "quit"),
    ]
    .into_iter()
    .map(|(name, what)| (name.to_string(), what.to_string()))
    .collect()
}

/// The command typed as `text`, without its `/`; `None` for words. A first word with a second `/`
/// in it is a path (a file dropped before the message is sent as one), as no command or skill has
/// one in its name.
pub(crate) fn command(text: &str) -> Option<&str> {
    let rest = text.trim().strip_prefix('/')?;
    let name = rest.split(char::is_whitespace).next().unwrap_or_default();
    (!name.contains('/')).then(|| rest.trim())
}

/// What `text` asks for; `None` for a blank line.
pub(crate) fn entry(text: &str) -> Option<Entry> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text == MORE_REASONING || text == LESS_REASONING {
        return Some(Entry::Reasoning(text == MORE_REASONING));
    }
    if text == SHIFT_TAB {
        return Some(Entry::CycleMode);
    }
    let Some(command) = command(text) else {
        return Some(Entry::Task(text.to_string()));
    };
    let (name, rest) = command
        .split_once(char::is_whitespace)
        .map_or((command, ""), |(name, rest)| (name, rest.trim()));
    Some(match (name, rest) {
        ("mode" | "permissions", "") => Entry::Modes,
        ("mode" | "permissions", name) => Entry::Switch(name.to_string()),
        (name, "") if protocol::EXIT.contains(&name) => Entry::Exit,
        ("login", "") => Entry::Login,
        ("model" | "models", "") => Entry::Model,
        ("autocompact", size) => Entry::Autocompact(size.to_string()),
        ("rewind" | "undo" | "checkpoint", "") => Entry::Rewind,
        ("diff", "") => Entry::Diff,
        ("copy", "") => Entry::Copy,
        ("usage" | "cost", "") => Entry::Usage,
        ("init", "") => Entry::Task(super::extras::INIT.into()),
        (name, "") if protocol::NEW.contains(&name) => Entry::New,
        ("status", "") => Entry::Status,
        ("help" | "?", "") => Entry::Help,
        _ => Entry::Unknown(command.to_string()),
    })
}

#[cfg(test)]
#[path = "entry_tests.rs"]
mod tests;
