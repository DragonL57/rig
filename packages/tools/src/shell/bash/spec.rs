//! What the model reads of `bash`: its description and its arguments. An agent's session, which
//! keeps no jobs, reads the same words as the main one: its requests then start as the main
//! session's do, and the provider's prompt cache holds for both.

use contracts::tool::Input;

/// How to run a command and read what it prints; `{shell}` is the shell this system runs
/// commands with.
const RUN: &str = include_str!("told/run.md").trim_ascii_end();

/// What becomes of a command that runs long.
const TIME: &str = include_str!("told/time.md").trim_ascii_end();

const SANDBOX: &str = include_str!("told/sandbox.md").trim_ascii_end();

/// The description, `shown` characters of a long output kept.
pub(super) fn description(shell: &str, shown: usize) -> String {
    filled(&format!("{RUN}\n{TIME}\n{SANDBOX}"), shell, shown)
}

/// The same in few words, for a session with no jobs; the sandbox's as they are.
pub(super) fn brief(shell: &str, shown: usize) -> String {
    let told = include_str!("told/brief.md");
    filled(&format!("{told}{SANDBOX}"), shell, shown)
}

fn filled(text: &str, shell: &str, shown: usize) -> String {
    (text.replace("{shell}", shell)).replace("{shown}", &shown.to_string())
}

/// The arguments of a command run to its end. The command is held to no length: a host that
/// writes a call by its schema makes a string so held one with no escape in it, and a command
/// then arrives with no newline, quote or backslash. An empty one is answered as a call.
pub(super) fn arguments() -> Input {
    Input::stated(include_str!("told/arguments.json"), None)
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;
