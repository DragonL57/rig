//! A hook event's handlers run (§7.3.3, G6): each a fresh process of its plugin's, in its root,
//! with no shell between, `PLUGIN_ROOT` and `PLUGIN_DATA` set last, one JSON object on its stdin
//! and then its end, its stdout read as it comes and its stderr dropped, killed with all it started
//! at the deadline (R10). The handlers of one event run at once, and every one is waited for.
//!
//! On Windows Git's bash starts it and is gone (`led`): the system by itself starts no script, and a
//! guard that never ran would refuse nothing.

use std::path::Path;
use std::time::Duration;

use ::plugins::answer::{self, Answer};
use ::plugins::{Check, Event, Handler, Plugin, Program};
use serde_json::Value;
use tools::shell::Unanswered;

use super::unstarted::Unstarted;

/// How long a handler may take: past it, it is killed, and its run failed.
const WAIT: Duration = Duration::from_secs(60);

/// What every handler is run with.
#[derive(Clone, Copy)]
pub(super) struct With<'a> {
    pub check: &'a dyn Check,
    /// Where one that did not start is kept, to be told in `session`.
    pub unstarted: &'a Unstarted,
    pub session: &'a str,
}

/// Every handler of `event` in `plugins` given `input`; their answers, in the plugins' order.
pub(super) fn all(
    plugins: &[Plugin],
    event: Event,
    input: &Value,
    with: With,
    stop: &(dyn Fn() -> bool + Sync),
) -> Vec<Answer> {
    let handlers: Vec<(&Plugin, &Handler)> = (plugins.iter())
        .flat_map(|plugin| (plugin.handlers.iter()).map(move |handler| (plugin, handler)))
        .filter(|(_, (on, _))| *on == event)
        .map(|(plugin, (_, handler))| (plugin, handler))
        .collect();
    let mut bytes = serde_json::to_vec(input).unwrap_or_default();
    bytes.push(b'\n');
    if let [(plugin, handler)] = handlers.as_slice() {
        return vec![one((plugin, handler), event, &bytes, with, stop)];
    }
    std::thread::scope(|scope| {
        // Every handler starts before any is waited for.
        let mut started = Vec::with_capacity(handlers.len());
        for (plugin, handler) in &handlers {
            let thread = std::thread::Builder::new().name("rig-hook".into());
            let bytes = &bytes;
            started.push(thread.spawn_scoped(scope, move || {
                one((plugin, handler), event, bytes, with, stop)
            }));
        }
        (started.into_iter())
            .map(
                |started| match started.map(std::thread::ScopedJoinHandle::join) {
                    Ok(Ok(answer)) => answer,
                    Ok(Err(_panicked)) => Answer::Failed("the handler's thread failed".into()),
                    Err(error) => Answer::Failed(format!("no thread to run it: {error}")),
                },
            )
            .collect()
    })
}

/// `handler` of `plugin` run with `input`: what it answered.
fn one(
    (plugin, handler): (&Plugin, &Handler),
    event: Event,
    input: &[u8],
    with: With,
    stop: &dyn Fn() -> bool,
) -> Answer {
    let program = match &handler.program {
        Program::Bare(name) => Path::new(name),
        Program::At(path) => path,
    };
    let ran = tools::shell::led(program, &handler.args)
        .map_err(Unanswered::Start)
        .and_then(|mut command| {
            command
                .current_dir(&plugin.root)
                .env("PLUGIN_ROOT", &plugin.root)
                .env("PLUGIN_DATA", &plugin.data);
            tools::shell::fed(command, Some(input), WAIT, stop)
        });
    let answer = match ran {
        Ok(stdout) => answer::read(event, &stdout, with.check),
        Err(why) => {
            if let Some(cause) = never_ran(&why) {
                (with.unstarted).add(with.session, (plugin, handler), &cause);
            }
            Answer::Failed(format!("it {why}"))
        }
    };
    if let Answer::Failed(why) = &answer {
        log::warn!(
            "plugin {}: a {} handler failed: {why}",
            plugin.name,
            event.name()
        );
    }
    answer
}

/// Why the handler never ran, when it did not: the system's word, or the status of what was to
/// start it (`#!/usr/bin/env node`, Git's bash on Windows) when it finds no such program (127) or
/// cannot run it (126).
fn never_ran(why: &Unanswered) -> Option<String> {
    match why {
        Unanswered::Start(error) => Some(error.to_string()),
        Unanswered::Ended(how) if how == "exited 126" || how == "exited 127" => Some(how.clone()),
        Unanswered::Ended(_) | Unanswered::Lost(_) | Unanswered::Late(_) => None,
    }
}
