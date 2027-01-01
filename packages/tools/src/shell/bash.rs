//! `bash`: a shell command run in the workspace: it reads and searches files, and runs builds,
//! tests and git. The model reads the exit code and both streams; a failing command is an answer,
//! not an error.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use contracts::catalog::Sight;
use contracts::gate::{Effect, Gate, Needs, Subject};
use contracts::tool::{Input, Tool, ToolError, ToolOutput, ToolSpec};
use serde::Deserialize;
use serde_json::Value;

use super::SHELL;
use super::background::{self, Background, Hand, Handed};
use super::output;
use super::process::{self, Ending, Finished, Job};
use super::sandbox;
use crate::workspace::{Workspace, written};

mod guard;
mod ran;
mod spec;

pub use guard::Confirmations;
pub(crate) use ran::{Undone, whole};

const NAME: &str = "bash";
const DEFAULT_TIMEOUT_MS: u64 = 120_000;
const MAX_TIMEOUT_MS: u64 = 600_000;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    command: Option<String>,
    timeout_ms: Option<u64>,
    workdir: Option<String>,
    network: Option<bool>,
    run_in_background: Option<bool>,
    description: Option<String>,
}

pub struct BashTool<'a> {
    pub workspace: &'a Workspace,
    pub gate: &'a dyn Gate,
    /// Environment variables left out of a command's environment: the app's own secrets. Only
    /// left out, not hidden: a command can still read them from the app's own environment (`ps
    /// -E`, `/proc/$PPID/environ`) or wherever the app keeps them, so the gate's answer on a
    /// command is what keeps them from it. Read at each command: the app's secrets can change
    /// meanwhile.
    pub hidden: &'a (dyn Fn() -> Vec<String> + Sync),
    /// Whether the person stopped the task: a running command is killed when it says so.
    pub stop: &'a (dyn Fn() -> bool + Sync),
    /// What the model sees beside the text it reads, asked at each command: it changes with the
    /// model (B13).
    pub sight: &'a (dyn Fn() -> Option<Sight> + Sync),
    /// The session's jobs, where a command that runs on goes (B9); `None` where the session keeps
    /// none (an agent's): a command is then killed at its timeout.
    pub background: Option<&'a dyn Background>,
    /// First-use confirmation state for destructive deletes, shared across turns of one lane.
    pub confirmations: Confirmations,
}

impl Tool for BashTool<'_> {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: NAME.into(),
            description: spec::description(SHELL, output::SHOWN),
            input: spec::arguments(),
        }
    }

    /// Of a session that keeps no jobs: nothing is said of them.
    fn brief(&self) -> ToolSpec {
        ToolSpec {
            name: NAME.into(),
            description: spec::brief(SHELL, output::SHOWN),
            input: Input::stated(include_str!("bash/told/brief.json"), None),
        }
    }

    /// Commands of one turn run at once: a model writes several together
    /// only when none needs another's result (searches, listings, checks).
    fn parallel(&self) -> bool {
        true
    }

    fn call(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        // What does not fit is a failed call the model reads.
        let args = Args::deserialize(arguments)
            .map_err(|error| ToolError::Failed(format!("unusable arguments: {error}")))?;
        let command = args.command.as_deref().unwrap_or_default();
        if command.trim().is_empty() {
            return Ok(ToolOutput::from(EMPTY.to_owned()));
        }
        let (dir, place) = self.dir(args.workdir.as_deref())?;
        if let Some(reason) = guard::complex(command) {
            return Err(ToolError::Failed(format!(
                "Refused (complex command: {reason}). Do not run a script-like command inline: \
                 write it as a script file with `apply_patch`, review the file, then run that \
                 file as one short command."
            )));
        }
        if let Some(reason) = guard::dangerous(command) {
            self.confirmations
                .check(&dir, command, &reason)
                .map_err(ToolError::Failed)?;
        }
        let mut effect = match &place {
            Some(place) => format!("{}  (in {place})", summary(command)),
            None => summary(command),
        };
        let needs = if args.network == Some(true) {
            Needs::Open
        } else {
            Needs::Sandbox
        };
        if needs == Needs::Open {
            effect.push_str("  (with network)");
        }
        let scope = sandbox::permit(
            self.gate,
            Effect {
                tool: NAME,
                subject: Subject::Command(command),
                summary: &effect,
                needs,
            },
        )
        .map_err(|reason| crate::refused(&reason))?;
        let at_once = args.run_in_background == Some(true);
        if at_once && self.background.is_none() {
            return Err(ToolError::Failed(NO_JOBS.into()));
        }
        let timeout = args
            .timeout_ms
            .unwrap_or(DEFAULT_TIMEOUT_MS)
            .clamp(1, MAX_TIMEOUT_MS);
        let names = (self.hidden)();
        let job = Job {
            command,
            dir: &dir,
            timeout: Duration::from_millis(timeout),
            hidden: &names,
            stop: self.stop,
            scope,
            sight: (self.sight)(),
            workspace: self.workspace,
        };
        let mut running = process::start(&job).map_err(failed("the shell could not start"))?;
        let mut finished = match self.background {
            None => running.run_out(Instant::now() + job.timeout, job.stop),
            Some(jobs) => {
                let hand = Hand {
                    command,
                    name: args.description.as_deref(),
                    timeout_ms: args.timeout_ms,
                    at_once,
                    stop: self.stop,
                };
                match background::hand(jobs, running, &hand)
                    .map_err(failed("the command could not be waited for"))?
                {
                    Handed::Ended(finished) => Ok(finished),
                    Handed::Job(report) => return Ok(report.into()),
                    Handed::Refused(why) => return Err(ToolError::Failed(why)),
                }
            }
        }
        .map_err(failed("the command could not be waited for"))?;
        let refused = matches!(finished.ending, Ending::Exit(code)
            if sandbox::refused(code, &finished.output));
        let limits = sandbox::limits(scope).filter(|_| refused);
        let seen = std::mem::take(&mut finished.seen);
        let mut report = report(finished, place.as_deref());
        if let Some(limits) = limits {
            let _ = write!(
                report,
                "\n(This looks like the sandbox's refusal: {limits})"
            );
        }
        Ok(ToolOutput {
            seen,
            ..report.into()
        })
    }
}

impl BashTool<'_> {
    /// Where a command runs: the root, or `workdir` in it; and, for a workdir, how the person is
    /// shown it. The person judges where it runs as much as what runs: `rm -rf *` in `~` is not
    /// the same command as in the workspace.
    fn dir(
        &self,
        workdir: Option<&str>,
    ) -> Result<(std::path::PathBuf, Option<String>), ToolError> {
        let workdir = workdir.filter(|dir| !dir.trim().is_empty());
        let dir = match workdir {
            Some(dir) => self.workspace.readable(dir)?,
            None => self.workspace.root().to_path_buf(),
        };
        if !dir.is_dir() {
            return Err(ToolError::Failed(format!(
                "{} is not a directory",
                self.workspace.shown(&dir)
            )));
        }
        let place = workdir.map(|_| self.place(&dir)).transpose()?;
        Ok((dir, place))
    }

    /// `dir` as the gate and the report show it: relative inside the workspace, else absolute and
    /// said to be outside, once symlinks are followed (a `docs -> ~` link leads outside).
    fn place(&self, dir: &std::path::Path) -> Result<String, ToolError> {
        let shown = self.workspace.shown(dir);
        let real = crate::workspace::followed(dir)?;
        Ok(match real.starts_with(self.workspace.root()) {
            true => shown,
            false if real == dir => format!("{shown}, outside the workspace"),
            false => format!(
                "{shown}, which leads to {}, outside the workspace",
                written(&real)
            ),
        })
    }
}

/// A call's failure, `what` with its cause.
fn failed(what: &'static str) -> impl Fn(std::io::Error) -> ToolError {
    move |error| ToolError::Failed(format!("{what}: {error}"))
}

/// What an agent that asks for the background is told.
const NO_JOBS: &str = "this session keeps no jobs: run the command to its end (`timeout_ms`, at \
most 600000)";

/// An empty command, as models send one now and then for a pause: answered, not failed, so the
/// turn's later calls still run.
const EMPTY: &str = "Exit code: 0\nOutput:\n(the command was empty: nothing ran)";

/// The whole command as the gate shows it, on one line: each line break becomes a return sign,
/// and nothing else is left out, so what is approved is what runs.
fn summary(command: &str) -> String {
    command
        .trim_end_matches(['\n', '\r'])
        .replace("\r\n", "\n")
        .replace('\n', " \u{23ce} ")
}

/// The exit code `report` says a command ended with; `None` for one killed, or one that went on in
/// the background.
pub fn exit_code(report: &str) -> Option<i64> {
    let code = report.lines().next()?.strip_prefix("Exit code: ")?;
    code.trim().parse().ok()
}

/// The report: how the command ended, its wall time, its directory when it was given one, how many
/// lines it printed when some were left out, then `Output:` and stdout and stderr as one stream,
/// in the order they were written. Each line is a `Key: value`, so the model reads the code the
/// same way whatever tool it was trained on.
pub(super) fn report(finished: Finished, place: Option<&str>) -> String {
    let seconds = format!("{:.1}", finished.elapsed.as_secs_f64());
    let mut out = vec![];
    match finished.ending {
        Ending::Exit(code) => out.push(format!("Exit code: {code}")),
        Ending::Signal(signal) => out.push(format!("Killed by signal: {signal}")),
        Ending::TimedOut { killed } => out.push(format!(
            "Timed out after: {seconds} seconds ({}; one that should end quickly is more likely \
             stuck, looping or waiting, than slow: find why before giving it longer)",
            killed_or_not(killed)
        )),
        Ending::Stopped { killed } => {
            out.push(format!(
                "Stopped: by the person ({})",
                killed_or_not(killed)
            ));
        }
    }
    // A timeout's line already says how long it ran.
    if !matches!(finished.ending, Ending::TimedOut { .. }) {
        out.push(format!("Wall time: {seconds} seconds"));
    }
    if let Some(place) = place {
        out.push(format!("Directory: {place}"));
    }
    if let Some(lines) = finished.cut_lines {
        out.push(format!("Total output lines: {lines}"));
    }
    out.push("Output:".into());
    if !finished.output.is_empty() {
        out.push(finished.output);
    }
    if finished.open {
        out.push(
            "(a background process still holds the output: what it prints later is not shown)"
                .into(),
        );
    }
    out.join("\n")
}

fn killed_or_not(killed: bool) -> &'static str {
    match killed {
        true => "the command and everything it started were killed",
        false => "the command could not be killed, and may still be running",
    }
}

#[cfg(test)]
#[path = "bash_tests.rs"]
mod tests;
