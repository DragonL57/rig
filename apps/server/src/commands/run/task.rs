//! One task of a session, on its [`Rig`]: run, reported, recorded.

use std::path::Path;
use std::time::Instant;

use agent::conversation::Conversation;
use contracts::history::Turn;
use contracts::tool::Image;
use serde_json::Value;

use super::Ended;
use crate::attach;
use crate::brake::{Attended, Limits};
use crate::compose::Rig;
use crate::exit;
use crate::output::{Start, Summary};
use crate::plugins::{Opening, Taken};
use crate::sync::lock;

/// Whether an answer can be kept at `path` (`-o`), as far as is known without touching it, since
/// it may be a pipe or a device: a folder that is there, and no folder itself. `Err` says why not.
pub(super) fn keepable(path: &Path) -> Result<(), &'static str> {
    // A bare name's folder is the empty path: the current one.
    let inside = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    // `out/` names a folder, whether it is there or not.
    let folder = path.to_string_lossy().ends_with(std::path::is_separator);
    if folder || path.is_dir() {
        return Err("it is a folder");
    }
    match inside.is_none_or(Path::is_dir) {
        true => Ok(()),
        false => Err("its folder does not exist"),
    }
}

impl Rig<'_> {
    /// Run one task in the session: report it, record it, and return its exit code.
    pub(crate) fn task(&mut self, goal: &str) -> i32 {
        self.task_with(goal, vec![], || false)
    }

    /// An input arriving from an adapter may carry in-memory images and already be stopped.
    pub(crate) fn task_with(
        &mut self,
        goal: &str,
        mut attached: Vec<(String, Image)>,
        cancelled: impl FnOnce() -> bool,
    ) -> i32 {
        let started = Instant::now();
        let workspace = self.shared.workspace.root().display().to_string();
        // The task runs from here, so a stop (Ctrl-C, the session's cancel) reaches the hooks.
        self.interrupt.begin();
        // The plugins' hooks take the prompt first (G5): a new session's start, then the prompt.
        let opening = self.opening();
        let plugins = self.shared.plugins;
        let interrupt = self.interrupt;
        let stop = || interrupt.stopped();
        let taken = plugins.taken(&self.session.id, &workspace, goal, opening, &stop);
        if let Some(said) = plugins.unstarted(&self.session.id) {
            self.output.note(&said);
        }
        let asked = match taken {
            Taken::Prompt(prompt) => prompt,
            Taken::Refused { reason, started } => {
                self.opening = Opening::Waiting(started);
                self.interrupt.end();
                // A refused prompt is never sent later, nor what was attached to it (§7.3.5).
                self.attached.clear();
                return self.refused(goal, &reason, &workspace);
            }
        };
        self.output.started(&Start {
            goal,
            session: &self.session.id,
            model: self.choice.model(),
            workspace: &workspace,
        });
        attached.extend(self.pictures());
        self.settle();
        // `ask` is offered where a person watches the run: a session, not `exec`.
        let attended = match self.shared.asks {
            true => Attended::Yes,
            false => Attended::No,
        };
        let options = &self.shared.options;
        let limits = Limits::of(options.timeout, options.budget, attended);
        self.brake.arm(limits);
        if cancelled() {
            self.interrupt.stop();
        } else {
            crate::meta::title::start(self, goal);
        }
        self.agent.tools = self.offer.now(self.agent.rules);
        self.jobs.queue().begin();
        let at = self.conversation.as_ref().map_or(0, Conversation::place);
        self.checkpoints.push(crate::checkpoints::Task {
            goal: goal.to_string(),
            at,
        });
        // The model may have changed since the last task: its window decides when to compact.
        let model = self.choice.selection.model();
        (self.agent.window, self.agent.price) = (model.context, model.price);
        self.agent.model = self.choice.model().to_string();
        lock(self.model).clone_from(self.choice.selection.model());
        let before = self.told_of_mode();
        let sight = self.choice.selection.model().sight;
        let fitted = |(name, image): (String, Image)| tools::seen::attached(&name, image, sight);
        let attached: Vec<_> = attached.into_iter().flat_map(fitted).collect();
        let mut run = self.agent.run(before, &asked, &attached);
        self.agents.settle();
        self.jobs.end();
        self.jobs.queue().end();
        run.spend.absorb(&self.agents.take_spent());
        self.spent.absorb(&run.spend);
        self.context_left(run.used);
        let halt = self.brake.halted();
        self.interrupt.end();
        self.conversation = Some(run.conversation);
        let ended = Ended::of(&run.status, run.data.as_ref(), halt, limits);
        self.record(goal, &run.answer, ended.status);
        // `-o` first, so `exit_code` in the report is the code the process ends with.
        let (code, error) = match self.write_last(&run.answer, run.data.as_ref()) {
            Ok(()) => (ended.code, ended.error),
            Err(written) => {
                let error = match ended.error {
                    Some(error) => format!("{error}; {written}"),
                    None => written,
                };
                (exit::ENVIRONMENT, Some(error))
            }
        };
        let summary = Summary {
            status: ended.status,
            code,
            answer: &run.answer,
            shown: run.shown,
            data: run.data.as_ref(),
            error: error.as_deref(),
            agent: &run.spend,
            millis: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            session: &self.session.id,
        };
        self.output.completed(&summary);
        if self.output.closed() { exit::OK } else { code }
    }

    /// Where the session's `SessionStart` stands for this task, which takes it: a session resumed,
    /// or one already talking, is no new one, so its start never runs (§7.3.4).
    fn opening(&mut self) -> Opening {
        let resumed = self.conversation.is_some() || !self.session.turns.is_empty();
        match std::mem::replace(&mut self.opening, Opening::Open) {
            Opening::New if resumed => Opening::Open,
            opening @ (Opening::New | Opening::Waiting(_) | Opening::Open) => opening,
        }
    }

    /// A task the plugins' hooks refused (§7.3.5): no model is asked and nothing is recorded; the
    /// person is told why, and it ends as a failed task.
    fn refused(&self, goal: &str, reason: &str, workspace: &str) -> i32 {
        self.output.started(&Start {
            goal,
            session: &self.session.id,
            model: self.choice.model(),
            workspace,
        });
        let error = format!("refused by the person's plugin hooks: {reason}");
        self.output.completed(&Summary {
            status: "error",
            code: exit::FAILED,
            answer: "",
            shown: false,
            data: None,
            error: Some(&error),
            agent: &contracts::chat::Spend::default(),
            millis: 0,
            session: &self.session.id,
        });
        exit::FAILED
    }

    /// The pictures attached to this task, read; one that cannot be is left out, and said.
    fn pictures(&mut self) -> Vec<(String, Image)> {
        let mut out = vec![];
        for path in std::mem::take(&mut self.attached) {
            match attach::read(&path) {
                Ok(picture) => out.push((picture.name, picture.image)),
                Err(why) => self.output.note(&format!("rig: not attached: {why}\n")),
            }
        }
        out
    }

    /// `-o FILE`: the final answer, or with `--schema` the data. With `--schema` and no data that
    /// matched, the file is left empty: prose where data is expected would break the reader.
    fn write_last(&self, answer: &str, data: Option<&Result<Value, String>>) -> Result<(), String> {
        let Some(path) = &self.shared.options.output_last_message else {
            return Ok(());
        };
        let last = match (data, self.agent.schema.is_some()) {
            (Some(Ok(data)), _) => format!("{data}\n"),
            (_, true) => String::new(),
            (_, false) => format!("{}\n", answer.trim()),
        };
        std::fs::write(path, last).map_err(|error| format!("-o {}: {error}", path.display()))
    }

    /// How much of the model's context window is left, for the interface: `used` tokens of it.
    fn context_left(&self, used: u64) {
        let (window, price) = (self.agent.window, self.agent.price);
        let ceiling = self.agent.strategy.limits(window, price).ceiling;
        if let (Some(ui), true) = (&self.ui, self.agent.window > 0) {
            let left = 100u64.saturating_sub(used * 100 / ceiling.max(1));
            ui.send(protocol::Event::Context(
                u8::try_from(left).unwrap_or(u8::MAX),
            ));
        }
    }

    /// Add the task to the session, and save it.
    fn record(&mut self, goal: &str, answer: &str, status: &str) {
        let turn = Turn {
            goal: goal.to_string(),
            answer: answer.to_string(),
            status: status.to_string(),
            at: crate::clock::now(),
            steps: self.output.take_steps(),
        };
        if let Err(error) = self.meta.turn(&mut self.session, turn) {
            self.output
                .note(&format!("rig: the session was not saved: {error}\n"));
        }
    }
}
