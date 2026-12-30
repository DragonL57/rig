//! What "yes, and don't ask again" covers: what was asked, and no more. A grant is made from the
//! effect the person judged, and answers only an effect that makes the same one: a package
//! manager's or a build tool's subcommand with any words after it (`npm install *`), else that very
//! command where it was asked to run, that file, that server.

use contracts::gate::{Effect, Needs, Subject};

use crate::rules::bare_command;

/// The programs whose second word names one thing they do, and the words of theirs that say
/// enough to be allowed with any names after them. What an install brings in and a test runs is
/// code: that is what was allowed. An option is not, as one may name another program to run (`go
/// vet -vettool`, `cargo --config`, `npm --script-shell`): [`bare_command`] takes none.
const SUBCOMMANDS: [(&str, &str); 6] = [
    (
        "cargo",
        "add bench build check clippy doc fetch fmt install test update",
    ),
    ("npm pnpm yarn bun", "add ci install test"),
    ("go", "build get test vet"),
    ("pip pip3", "install"),
    ("uv", "add sync"),
    ("brew", "install"),
];

#[derive(Debug, PartialEq, Eq, Hash)]
pub(super) struct Grant {
    tool: String,
    what: What,
    /// Asked beyond the sandbox: what was allowed inside it does not open it.
    open: bool,
}

#[derive(Debug, PartialEq, Eq, Hash)]
enum What {
    /// `words` with any names after them; `after` is what the question said past the command: the
    /// directory, and that it leaves the sandbox.
    Subcommand {
        words: String,
        after: String,
    },
    /// One command, as it runs and as it was shown: where, for whom, with what arguments.
    Command {
        line: String,
        shown: String,
    },
    File(String),
    /// An MCP server by its whole address, whatever is done there.
    Server(String),
    /// Nothing to tell one call from another by (a schedule).
    Any,
}

impl Grant {
    pub(super) fn of(effect: &Effect) -> Self {
        // An agent's question is its parent's: which of them asks changes nothing that runs.
        let shown = (effect.summary.strip_prefix("[agent "))
            .and_then(|rest| rest.split_once("] "))
            .map_or(effect.summary, |(_, summary)| summary);
        let what = match effect.subject {
            Subject::Command(line) => subcommand(line, shown).unwrap_or_else(|| What::Command {
                line: line.to_string(),
                shown: shown.to_string(),
            }),
            Subject::Path(path) => What::File(path.to_string()),
            // The address holds no blank: what is done there follows the first.
            Subject::Address(address) => {
                What::Server(address.split(' ').next().unwrap_or_default().to_string())
            }
            Subject::None => What::Any,
        };
        Self {
            tool: effect.tool.to_string(),
            what,
            open: effect.needs != Needs::Sandbox,
        }
    }

    /// What the choice says will not be asked again.
    pub(super) fn words(&self) -> String {
        match &self.what {
            What::Subcommand { words, .. } => format!("{words} *"),
            What::Command { .. } => "this command".into(),
            What::File(_) => "this file".into(),
            What::Server(address) => tools::mcp::shown(address),
            What::Any if self.tool == "jobs" => "schedules".into(),
            What::Any => self.tool.clone(),
        }
    }
}

/// `line` as a program's subcommand, when it is one plain command that starts so.
fn subcommand(line: &str, shown: &str) -> Option<What> {
    let line = line.trim_end_matches(['\n', '\r']);
    let mut words = line.split(' ');
    let (program, word) = (words.next()?, words.next()?);
    let among = |words: &str, word: &str| words.split(' ').any(|one| one == word);
    let known = (SUBCOMMANDS.iter())
        .any(|(programs, words)| among(programs, program) && among(words, word));
    let after = shown.strip_prefix(line)?;
    (known && bare_command(line)).then(|| What::Subcommand {
        words: format!("{program} {word}"),
        after: after.to_string(),
    })
}

#[cfg(test)]
#[path = "grant_tests.rs"]
mod tests;
