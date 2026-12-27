//! What reaches a run between its turns. The main agent's: what the person sent while it worked
//! (first: the person comes before what they started), each a request the plugins'
//! `UserPromptSubmit` takes first (G5), then the lane's queue, oldest first; and, once its work has
//! begun, that pieces of it can be done at the same time. An agent's own: what the main agent sent
//! it while it worked, and for a part of a split what its files and its check say.

use std::sync::Mutex;
use std::sync::atomic::Ordering;

use contracts::gate::{Effect, Gate, Needs, Subject, Verdict};
use contracts::inbox::Inbox;
use contracts::tool::ToolSpec;

use super::kit::{BASH, PATCH};
use super::part::Own;
use super::spec::{ASIDE, NAME, Splits};
use super::watch::Watch;
use super::{POLL, Registry};
use crate::output::Output;
use crate::plugins::{Opening, Plugins, Taken};
use protocol::Event;

/// The main agent's inbox: the person's words, then the lane's queue, which holds whatever else
/// came (agents' answers, monitors, ...) and knows no source.
pub(crate) struct MainInbox<'a> {
    pub registry: &'a Registry,
    pub jobs: &'a crate::jobs::Jobs<'a>,
    pub output: &'a Output,
    pub stopped: &'a (dyn Fn() -> bool + Sync),
    pub plugins: &'a Plugins,
    /// The session's id and its workspace, as the plugins' hooks are told them.
    pub session: String,
    pub cwd: String,
    /// Whether the main agent may split its work of its own accord.
    pub splits: Splits,
    /// What the main agent is offered now ([`super::kit::Kit::main`]).
    pub offered: &'a Mutex<Vec<ToolSpec>>,
    pub gate: &'a dyn Gate,
}

impl MainInbox<'_> {
    /// What the person said to the running task as the plugins' `UserPromptSubmit` takes it
    /// (§7.3.5): with what they add after it, or left out, and the person told why.
    fn taken(&self, said: &str) -> Option<String> {
        let opening = Opening::Open;
        match (self.plugins).taken(&self.session, &self.cwd, said, opening, self.stopped) {
            Taken::Prompt(prompt) => Some(prompt),
            Taken::Refused { reason, .. } => {
                let note =
                    format!("✻ Not sent to the task: refused by your plugin hooks: {reason}\n");
                self.output.note(&note);
                None
            }
        }
    }
}

impl MainInbox<'_> {
    /// Whether the parts of a split could work with the person asked nothing: their files changed
    /// with patches, their commands run. Else each part would bring up a question for each.
    fn unasked(&self) -> bool {
        let settled = |tool, subject, needs| {
            self.gate.settled(Effect {
                tool,
                subject,
                summary: "",
                needs,
            })
        };
        // Where nothing confines a command, each is asked as one that runs as it is (B3).
        let needs = match tools::shell::confines() {
            true => Needs::Sandbox,
            false => Needs::Open,
        };
        let writes = settled(PATCH, Subject::Path("a"), Needs::Sandbox);
        let runs = settled(BASH, Subject::Command("cat a"), needs);
        matches!(writes, Some(Verdict::Allow | Verdict::Workspace))
            && matches!(
                runs,
                Some(Verdict::Allow | Verdict::Workspace | Verdict::ReadOnly)
            )
    }
}

impl Inbox for MainInbox<'_> {
    fn take(&self) -> Vec<String> {
        // What the person sent, taken from the interface (which shows it as theirs now).
        let steered = self.output.ui().map(|ui| ui.steered()).unwrap_or_default();
        let mut came: Vec<String> = (steered.iter())
            .filter_map(|said| self.taken(said))
            .collect();
        came.extend(
            self.registry
                .queue
                .take_joining()
                .iter()
                .map(queue::Entry::render),
        );
        came
    }

    fn expecting(&self) -> bool {
        self.registry.working() > 0 || self.jobs.expecting()
    }

    fn aside(&self) -> Option<String> {
        let offered = (crate::sync::lock(self.offered).iter()).any(|tool| tool.name == NAME);
        let may = offered && self.splits == Splits::Yes;
        let may = may && !self.registry.split.load(Ordering::SeqCst);
        (may && self.unasked()).then(|| ASIDE.into())
    }

    fn wait(&self) -> Vec<String> {
        let working = self.registry.working();
        let said = match working {
            0 => "✻ Waiting for the jobs in the background to report\n".to_string(),
            n => format!(
                "✻ Waiting for {} to finish\n",
                crate::output::count(n, "background agent")
            ),
        };
        let last = std::mem::replace(&mut *crate::sync::lock(&self.registry.said), said.clone());
        if last != said {
            self.output.note(&said);
        }
        loop {
            // Asked before taking: an agent posts its answer as it stops working, so once none
            // is expected, every answer is already in the queue.
            let expecting = self.expecting();
            let came = self.take();
            if !came.is_empty() || !expecting || (self.stopped)() {
                return came;
            }
            self.registry.queue.wait(POLL);
        }
    }
}

/// What the main agent sends an agent while it works.
#[derive(Default)]
pub(crate) struct Letters(Mutex<Vec<String>>);

impl Letters {
    pub(crate) fn post(&self, message: &str) {
        crate::sync::lock(&self.0).push(message.to_string());
    }

    pub(super) fn take(&self) -> Vec<String> {
        std::mem::take(&mut *crate::sync::lock(&self.0))
    }
}

/// An agent's inbox: its letters, shown in its view as they are read, and its part's news.
pub(super) struct AgentInbox<'a> {
    pub(super) letters: &'a Letters,
    pub(super) watch: &'a Watch<'a>,
    /// The part of a split it does.
    pub(super) part: Option<&'a Own<'a>>,
}

impl Inbox for AgentInbox<'_> {
    fn take(&self) -> Vec<String> {
        let letters = self.letters.take();
        for letter in &letters {
            self.watch.show(Event::Note(letter.clone()));
        }
        letters
            .into_iter()
            .map(|letter| format!("The agent that started you says: {letter}"))
            .chain(self.part.and_then(Own::news))
            .collect()
    }

    fn over(&self) -> Option<String> {
        self.part.and_then(Own::over)
    }

    fn expecting(&self) -> bool {
        false
    }

    fn wait(&self) -> Vec<String> {
        vec![]
    }
}

#[cfg(test)]
#[path = "inbox_tests.rs"]
mod tests;
