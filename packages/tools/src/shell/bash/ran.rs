//! A command that a program of the model's runs (`mcp`): asked of the gate as any command is, run to
//! its end with what the program hands it on its stdin, and what it printed handed back as it was:
//! the program reads it as data, not as a model reads a terminal.

use std::borrow::Cow;
use std::fmt::{self, Write as _};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use contracts::gate::{Effect, Needs, Subject};

use super::{BashTool, DEFAULT_TIMEOUT_MS, NAME, summary};
use crate::seen::Kind;
use crate::shell::process::{Ending, Quiet, scoped};
use crate::shell::{Unanswered, query, sandbox};

const LIMIT: Duration = Duration::from_millis(DEFAULT_TIMEOUT_MS);

/// What a command that exited printed on each stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ran {
    pub code: i32,
    pub out: String,
    pub err: String,
}

/// Why what a program asked for, a command here or a call of a server's tool, came to nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Undone {
    /// It was not allowed, and never made.
    Refused(String),
    /// It was never made, or came to a failure that says what became of it.
    Failed(String),
    /// Nothing says whether it was done: no answer came, or it was ended midway.
    Unknown(String),
}

impl fmt::Display for Undone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(why) | Self::Failed(why) | Self::Unknown(why) => f.write_str(why),
        }
    }
}

/// `command` with the `input` it reads, as one command: a here-document. What a shell is handed it
/// runs, so the rules, the hooks and the person are to see both (A1).
pub(crate) fn whole<'c>(command: &'c str, input: Option<&str>) -> Cow<'c, str> {
    let Some(input) = input else {
        return command.into();
    };
    let mut end = "INPUT".to_owned();
    while input.lines().any(|line| line == end) {
        end.push('_');
    }
    let command = command.trim_end();
    format!("{command} <<'{end}'\n{input}\n{end}").into()
}

impl BashTool<'_> {
    pub(crate) fn ran(
        &self,
        command: &str,
        input: Option<&str>,
        network: bool,
    ) -> Result<Ran, Undone> {
        let whole = whole(command, input);
        let mut effect_summary = summary(&whole);
        if network {
            effect_summary.push_str("  (with network)");
        }
        let effect = Effect {
            tool: NAME,
            subject: Subject::Command(&whole),
            summary: &effect_summary,
            needs: if network { Needs::Open } else { Needs::Sandbox },
        };
        let scope = sandbox::permit(self.gate, effect)
            .map_err(|why| Undone::Refused(crate::refused(&why).to_string()))?;
        let names = (self.hidden)();
        // Held to its end: the scratch directory goes when it drops.
        let (mut shell, _held) = scoped(command, scope, self.workspace, &names, Quiet::On)
            .map_err(|why| Undone::Failed(format!("the shell could not start: {why}")))?;
        shell.current_dir(self.workspace.root());
        let bounds = (LIMIT, self.stop as &dyn Fn() -> bool);
        let said = query::said(shell, input.map(str::as_bytes), bounds).map_err(|why| {
            let told = format!("the command {why}");
            match why {
                Unanswered::Start(_) => Undone::Failed(told),
                Unanswered::Lost(_) | Unanswered::Ended(_) | Unanswered::Late(_) => {
                    Undone::Unknown(told)
                }
            }
        })?;
        let midway = |how: String| Undone::Unknown(format!("the command {how}"));
        let code = match said.ending {
            Ending::Exit(code) => code,
            Ending::Signal(signal) => return Err(midway(format!("was killed by signal {signal}"))),
            Ending::Stopped { .. } => return Err(midway("was stopped".into())),
            Ending::TimedOut { .. } => {
                let limit = LIMIT.as_secs();
                return Err(midway(format!(
                    "did not end within {limit} s and was killed"
                )));
            }
        };
        let unread = |how: String| Undone::Failed(format!("the command exited {code}, but {how}"));
        said.within_bounds()
            .map_err(|how| unread(format!("it {how}")))?;
        // A file a model sees comes as its base64, as a server's does. Nothing else is made to look
        // like text: a program that wrote it back would spoil a file.
        let out = String::from_utf8(said.out).or_else(|other| {
            let bytes = other.into_bytes();
            match Kind::of(&bytes) {
                Some(Kind::Picture(_) | Kind::Pdf) => Ok(STANDARD.encode(bytes)),
                Some(Kind::Other(_)) | None => Err(unread(
                    "what it printed is not UTF-8: have it converted (`iconv`) or in `base64`"
                        .into(),
                )),
            }
        })?;
        let mut err = String::from_utf8_lossy(&said.err).into_owned();
        if let Some(limits) = sandbox::limits(scope).filter(|_| sandbox::refused(code, &err)) {
            let _ = write!(
                err,
                "\n(This looks like the sandbox's refusal: {limits} A program's own commands never \
                 leave it: ask for `network: true` on the `bash` tool, or pass `true` as `sh`'s \
                 third argument in the program.)"
            );
        }
        Ok(Ran { code, out, err })
    }
}

impl Ran {
    /// As `bash` reports a command, for the hooks a program's commands pass as the model's do (G5).
    pub(crate) fn report(&self) -> String {
        format!(
            "Exit code: {}\nOutput:\n{}{}",
            self.code, self.out, self.err
        )
    }
}

#[cfg(test)]
#[path = "ran_tests.rs"]
mod tests;
