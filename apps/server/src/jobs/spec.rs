//! What the model reads of `jobs` and what its calls ask: one tool for work that goes on in the
//! background and reaches the conversation later, by `action`.

use std::time::Duration;

use contracts::gate::Needs;
use contracts::tool::Input;
use serde_json::Value;

use super::cron::{self, Cron};

pub(super) const NAME: &str = "jobs";
/// A watch's deadline by default, and at most, in a session.
const WATCH_MS: u64 = 300_000;
const MAX_WATCH_MS: u64 = 1_800_000;
/// The most in a run that ends with its task, where nobody is waiting.
pub(super) const EXEC_WATCH_MS: u64 = 600_000;
/// Seconds between checks by default, and at least.
const EVERY: u64 = 10;
const MIN_EVERY: u64 = 5;

const MONITOR: &str = include_str!("told/monitor.md").trim_ascii_end();

/// Offered only in a session: in a run that ends with its task, a schedule would never run.
const SCHEDULE: &str = "
- `schedule` with `prompt` and either `cron` (5 fields, local time: `*/10 * * * *`, \
`0 9 * * 1-5`) or `in` (a delay: `45m`, `2h`, `1d`): the prompt comes back to you as a task of \
its own at that time, between tasks, while the session is open; `recurring: true` repeats a cron \
schedule (for 7 days at most). For reminders, polling a deploy, checking back later.";

/// What the model reads of `jobs`, as this run can carry it out: a run that ends with its task
/// waits for its monitors, so none comes as a task of its own.
pub(super) fn description(session: bool) -> String {
    let (most, after, until, again, schedule) = match session {
        true => (
            MAX_WATCH_MS,
            "at your next step, or as a new task once you are done",
            "",
            "; work to do again and again is a schedule",
            SCHEDULE,
        ),
        false => (
            EXEC_WATCH_MS,
            "at your next step",
            " Your task does not end before that.",
            "",
            "",
        ),
    };
    let monitor = (MONITOR.replace("{default}", &WATCH_MS.to_string()))
        .replace("{most}", &most.to_string())
        .replace("{every}", &EVERY.to_string())
        .replace("{least}", &MIN_EVERY.to_string())
        .replace("{again}", again)
        .replace("{after}", after)
        .replace("{until}", until);
    format!("{monitor}{schedule}")
}

/// What a call asks.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Action {
    Monitor {
        command: String,
        name: Option<String>,
        /// From one check's start to the next's.
        every: Duration,
        timeout: Duration,
        /// Where it must run: `network` asks to run it outside the sandbox.
        needs: Needs,
    },
    Schedule {
        prompt: String,
        when: When,
        recurring: bool,
        name: Option<String>,
    },
    List,
    Stop {
        job: String,
    },
}

/// When a schedule runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum When {
    Cron(Cron),
    /// This many seconds from now.
    In(u64),
}

/// What it takes, in a session a schedule's too.
pub(super) fn arguments(session: bool) -> Input {
    let schedule = session.then_some(include_str!("told/arguments-schedule.json"));
    Input::stated(include_str!("told/arguments.json"), schedule)
}

/// The action `arguments` ask for, or what is wrong with them, naming the actions offered where a
/// session is (`session`) or is not.
pub(super) fn action(arguments: &Value, session: bool) -> Result<Action, String> {
    let text = |key: &str| crate::agents::asked::given(arguments, key);
    let name = text("name").and_then(|name| crate::agents::asked::tidy(&name));
    // Only the schema's names, in any case: another is told the ones there are.
    let action = text("action").unwrap_or_default().to_ascii_lowercase();
    match action.as_str() {
        "monitor" => {
            let command = text("command").ok_or("monitor needs `command`")?;
            let millis = arguments
                .get("timeout_ms")
                .and_then(Value::as_u64)
                .unwrap_or(WATCH_MS)
                .clamp(1_000, MAX_WATCH_MS);
            let needs = match arguments.get("network") == Some(&Value::Bool(true)) {
                true => Needs::Open,
                false => Needs::Sandbox,
            };
            let every = (arguments.get("every").and_then(Value::as_u64)).unwrap_or(EVERY);
            Ok(Action::Monitor {
                command,
                name,
                every: Duration::from_secs(every.max(MIN_EVERY)),
                timeout: Duration::from_millis(millis),
                needs,
            })
        }
        "schedule" => {
            let prompt = text("prompt").ok_or("schedule needs `prompt`")?;
            let when = match (text("cron"), text("in")) {
                (Some(expression), None) => When::Cron(Cron::parse(&expression)?),
                (None, Some(delay)) => When::In(cron::delay(&delay)?),
                _ => return Err("schedule needs `cron` or `in`, one of them".into()),
            };
            let recurring = arguments.get("recurring") == Some(&Value::Bool(true));
            if recurring && matches!(when, When::In(_)) {
                return Err("a recurring schedule needs `cron`; `in` runs once".into());
            }
            Ok(Action::Schedule {
                prompt,
                when,
                recurring,
                name,
            })
        }
        "list" => Ok(Action::List),
        "stop" => Ok(Action::Stop {
            job: text("job").ok_or("stop needs `job`")?,
        }),
        other => {
            let offered = match session {
                true => "monitor, schedule, list or stop",
                false => "monitor, list or stop",
            };
            Err(format!("there is no action `{other}`: use {offered}"))
        }
    }
}

/// What a call does, as its block's head says it while it runs and once it is done.
pub(crate) fn describe(arguments: &Value) -> ((&'static str, &'static str), String) {
    // Only the label: what a session offers reads every call.
    match action(arguments, true) {
        Ok(Action::Monitor { command, name, .. }) => {
            let name = name.map(|name| format!("{name} · ")).unwrap_or_default();
            (
                ("Starting monitor", "Started monitor"),
                format!("{name}{command}"),
            )
        }
        Ok(Action::Schedule { prompt, when, .. }) => {
            let when = match when {
                When::Cron(cron) => cron.text().to_string(),
                When::In(seconds) => format!("in {} min", seconds / 60),
            };
            (("Scheduling", "Scheduled"), format!("{when} · {prompt}"))
        }
        Ok(Action::List) => (("Listing", "Listed"), "jobs".into()),
        Ok(Action::Stop { job }) => (("Stopping", "Stopped"), format!("job {job}")),
        Err(_) => (("Calling", "Called"), "jobs".into()),
    }
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;
