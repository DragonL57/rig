//! A project's own spec: template-backed architecture, tasks, decisions and research in one
//! folder, initialized on demand and checked before a run acts on it (C5, K10, B5).

pub(crate) mod templates;

mod init;
mod layout;
mod validate;

pub(crate) use init::{init, new_file};
pub(crate) use layout::spec_dir;
pub(crate) use validate::{Problem, validate};

/// What a plain goal asks for, decided without a model call (K10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A question, explanation or quick lookup: no spec is created.
    Quick,
    /// A change to the project: it needs the spec's architecture, task and check.
    Spec,
}

/// The words that ask for a change to the project.
const CHANGES: &[&str] = &[
    "add",
    "build",
    "change",
    "create",
    "delete",
    "edit",
    "fix",
    "implement",
    "introduce",
    "migrate",
    "make",
    "remove",
    "rename",
    "replace",
    "rewrite",
    "update",
    "write",
];

/// The words that open a question or a lookup.
const ASKS: &[&str] = &[
    "are", "can", "could", "compare", "describe", "does", "do", "explain", "how", "is", "list",
    "show", "should", "tell", "what", "when", "where", "which", "who", "why", "would",
];

/// Decide from the goal's own words alone. Slash commands are separated before this.
#[must_use]
pub(crate) fn triage(goal: &str) -> Kind {
    // Words inside backticks name a command or a path, not an action to take.
    let plain = goal
        .trim()
        .to_ascii_lowercase()
        .split('`')
        .enumerate()
        .fold(String::new(), |mut plain, (i, part)| {
            if i % 2 == 0 {
                plain.push_str(part);
            }
            plain
        })
        .trim()
        .to_string();
    if plain.is_empty() {
        return Kind::Quick;
    }
    let first = plain.split_whitespace().next().unwrap_or("");
    // "do the fix" is an imperative; "do" opens a question only with "?" or "how do".
    let question = plain.ends_with('?') || (ASKS.contains(&first) && first != "do");
    let words: Vec<&str> = plain
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let helpers = ["does", "do", "did", "can", "will", "should", "would"];
    let is_change = words.iter().enumerate().any(|(i, word)| {
        if !CHANGES.contains(word) {
            return false;
        }
        // "what does the build do?" names a subject of the question, not an action.
        if question
            && ((i > 0 && helpers.contains(&words[i - 1]))
                || (i > 1
                    && helpers.contains(&words[i - 2])
                    && ["the", "a", "an", "this", "that"].contains(&words[i - 1])))
        {
            return false;
        }
        true
    });
    if is_change {
        return Kind::Spec;
    }
    if question {
        return Kind::Quick;
    }
    Kind::Spec
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;
