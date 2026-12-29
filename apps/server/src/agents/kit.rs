//! What an agent's tools are built from, and the tools built: the main session's, and each
//! agent's own, on a gate that names it and a stop of its own (the task's, or the person's `x` on
//! its row).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use contracts::catalog::{ModelEntry, Sight};
use contracts::chat::{Chat, ToolCall};
use contracts::gate::Gate;
use contracts::history::History;
use contracts::hooks::Hooks;
use contracts::tool::{Tool, ToolError, ToolOutput, ToolSpec};
use serde_json::{Value, json};
use tools::fs::PatchTool;
use tools::shell::BashTool;
use tools::workspace::Workspace;

use super::spec::Splits;
use crate::mode::{Mode, ModeCell};
use crate::output::Output;
use crate::sync::lock;

/// The names of an agent's own tools, and the longest a command may take.
pub(super) const BASH: &str = "bash";
pub(super) const PATCH: &str = "apply_patch";
pub(super) const LONGEST_MS: u64 = 600_000;

/// The main session's parts an agent works with.
pub(crate) struct Kit<'a> {
    pub chat: &'a dyn Chat,
    pub workspace: &'a Workspace,
    /// The main session's gate (the mode, the person, the stop).
    pub gate: &'a dyn Gate,
    /// What commands never see, read at each command.
    pub hidden: &'a (dyn Fn() -> Vec<String> + Sync),
    /// Whether the task was stopped.
    pub stopped: &'a (dyn Fn() -> bool + Sync),
    /// The context with no earlier session: a fresh agent knows nothing of the parent's history.
    pub context: agent::context::Context<'a>,
    pub max_turns: usize,
    /// The model the requests go to, set at each task (it can change between them).
    pub model: &'a Mutex<ModelEntry>,
    /// What it sees, asked at each command.
    pub sight: &'a (dyn Fn() -> Option<Sight> + Sync),
    /// How each agent's conversation is prepared for the model.
    pub strategy: &'a dyn agent::history::Strategy,
    pub output: &'a Output,
    pub history: &'a dyn History,
    pub mode: &'a ModeCell,
    /// The mode the context states.
    pub started: Mode,
    pub terminal: bool,
    /// The tools the main session offers, set at each task as its model is: an agent is offered the
    /// same, so its requests start as the main session's do and read the provider's prompt cache
    /// from there.
    pub main: Mutex<Vec<ToolSpec>>,
    /// The main session's latest exchange, which a fork starts from.
    pub forks: super::fork::Forks,
    /// The plugins' hooks around an agent's calls (G5); none without plugins.
    pub hooks: Option<&'a dyn Hooks>,
    /// Whether the main agent may split its work of its own accord.
    pub splits: Splits,
}

/// A session's tools: `bash`, through which the model reads, searches and runs the checks,
/// and `apply_patch`, through which it changes files (ARCHITECTURE.md B1).
pub(crate) struct Tools<'a> {
    kit: &'a Kit<'a>,
    bash: BashTool<'a>,
    patch: PatchTool<'a>,
}

impl<'a> Tools<'a> {
    pub(crate) fn new(
        kit: &'a Kit<'a>,
        gate: &'a dyn Gate,
        stop: &'a (dyn Fn() -> bool + Sync),
    ) -> Self {
        Self {
            kit,
            bash: BashTool {
                workspace: kit.workspace,
                gate,
                hidden: kit.hidden,
                stop,
                sight: kit.sight,
                // An agent keeps no jobs: its commands run to their end (B9).
                background: None,
            },
            patch: PatchTool {
                workspace: kit.workspace,
                gate,
            },
        }
    }

    /// What runs a command to its end, the background never taking it.
    pub(crate) fn shell(&self) -> &BashTool<'a> {
        &self.bash
    }

    /// Run `command`, which the model named in another call, as `bash` would for it, for `limit` ms at
    /// most: its gate and its sandbox, the hooks around it (G5); what the model reads of it.
    pub(crate) fn own(&self, hooks: Option<&dyn Hooks>, command: &str, limit: u64) -> String {
        let call = own_call(command, limit);
        match self.hooked(hooks, &call) {
            Ok(output) => output.report,
            Err(error) => error.to_string(),
        }
    }

    /// Carry out `call`, made by [`own_call`], through the hooks when there are any.
    pub(super) fn hooked(
        &self,
        hooks: Option<&dyn Hooks>,
        call: &ToolCall,
    ) -> Result<ToolOutput, ToolError> {
        let run = || self.bash.call(&call.arguments);
        hooks.map_or_else(run, |hooks| hooks.call(call, &run))
    }

    /// Run `work` with the tools as the agent offers them.
    pub(crate) fn with<T>(&self, work: impl FnOnce(&[&dyn Tool]) -> T) -> T {
        let tools: [&dyn Tool; 2] = [&self.bash, &self.patch];
        work(&tools)
    }

    /// Run `work` with the main session's own tools: as an agent's, but its `bash` hands a
    /// command that runs on to the session's jobs (B9).
    pub(crate) fn with_jobs<T>(
        &self,
        jobs: &dyn tools::shell::Background,
        work: impl FnOnce(&[&dyn Tool]) -> T,
    ) -> T {
        let bash = BashTool {
            background: Some(jobs),
            ..self.bash
        };
        let tools: [&dyn Tool; 2] = [&bash, &self.patch];
        work(&tools)
    }

    /// Run `work` with the tools as the main session offers them, in its order: an agent's own
    /// where it has one, the rest withheld. Before the main session's first task, its own alone.
    pub(crate) fn as_main<T>(&self, work: impl FnOnce(&[&dyn Tool]) -> T) -> T {
        let main = lock(&self.kit.main).clone();
        if main.is_empty() {
            return self.with(work);
        }
        self.with(|own| {
            // One for each of the main session's tools: those the agent has of its own go unused.
            let withheld: Vec<Withheld> = main.iter().cloned().map(Withheld).collect();
            let tools: Vec<&dyn Tool> = (main.iter().zip(&withheld))
                .map(|(spec, kept)| {
                    let mine = own
                        .iter()
                        .copied()
                        .find(|tool| tool.spec().name == spec.name);
                    mine.unwrap_or(kept as &dyn Tool)
                })
                .collect();
            work(&tools)
        })
    }
}

/// A call of `bash` rig makes for the model with a `command` it named, ended after `limit` ms.
pub(super) fn own_call(command: &str, limit: u64) -> ToolCall {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    ToolCall {
        id: format!("rig-{}", NEXT.fetch_add(1, Ordering::Relaxed)),
        name: BASH.into(),
        arguments: json!({"command": command, "timeout_ms": limit}),
    }
}

/// A tool of the main session an agent is offered but may not use (`agents`, `ask`, `jobs`, `mcp`):
/// offered the same, refused when called.
struct Withheld(ToolSpec);

impl Tool for Withheld {
    fn spec(&self) -> ToolSpec {
        self.0.clone()
    }

    fn call(&self, _: &Value) -> Result<ToolOutput, ToolError> {
        Err(ToolError::Failed(format!(
            "`{}` is the main session's alone: an agent works with bash and \
             apply_patch, and decides on its best assumption where it would ask",
            self.0.name
        )))
    }
}
