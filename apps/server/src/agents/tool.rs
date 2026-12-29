//! The `agents` tool: `spawn`, `send`, `list` and `close`, each an action on the registry (`split`
//! and `wait` have files of their own).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::Scope;

use contracts::hooks::Hooks;
use contracts::tool::{Tool, ToolError, ToolOutput, ToolSpec};
use serde_json::Value;

use super::asked::{self, Action, Context};
use super::kit::Kit;
use super::spec::Splits;
use super::wait::find;
use super::{Assigned, Child, MAX_OPEN, MAX_WORKING, Registry, brief, child, spec, unique};
use protocol::Event;

/// What the person reads of an agent given a task: its row under the prompt says the rest.
const WORKS: &str = "Working in the background";

pub(crate) struct AgentsTool<'scope, 'env> {
    pub(crate) kit: &'env Kit<'env>,
    pub(crate) registry: &'env Registry,
    pub(crate) scope: &'scope Scope<'scope, 'env>,
    /// The plugins' hooks around the main session's calls (G5).
    pub(crate) hooks: Option<&'env dyn Hooks>,
}

impl<'scope, 'env> AgentsTool<'scope, 'env> {
    fn spawn(
        &self,
        task: &str,
        name: Option<String>,
        context: Context,
    ) -> Result<ToolOutput, ToolError> {
        let open = (self.registry.lock().children.iter())
            .filter(|child| child.open)
            .count();
        if open >= MAX_OPEN {
            return Err(ToolError::Failed(format!(
                "{open} agents are open: close one you no longer need first"
            )));
        }
        let (id, name) = self.add(name, context, None)?;
        self.start(&id, task)?;
        Ok(ToolOutput::showing(
            format!(
                "Started `{name}` (session {id}): it works in the background. Its answer comes to \
                 you by itself once it is done; go on with other work, or `wait` when you need it."
            ),
            WORKS,
        ))
    }

    /// One agent more, with nothing to do yet: its session's id and its name. Only the main agent's
    /// own calls, one at a time, add any.
    pub(super) fn add(
        &self,
        name: Option<String>,
        context: Context,
        part: Option<asked::Part>,
    ) -> Result<(String, String), ToolError> {
        // A fork goes on from the main conversation, whose notes say the mode in force now.
        let (conversation, told) = match context {
            Context::Fork => {
                let forks = &self.kit.forks;
                let from = match part {
                    Some(_) => forks.asked(),
                    None => forks.conversation(),
                };
                match from {
                    Some(conversation) => (Some(conversation), self.kit.mode.get()),
                    None => (None, self.kit.started.clone()),
                }
            }
            Context::Fresh => (None, self.kit.started.clone()),
        };
        let (id, name, past) = {
            let mut state = self.registry.lock();
            // A closed agent that has stopped is let go: its session stays saved, and the
            // registry holds only what can still act.
            state.children.retain(|child| child.open || child.working);
            let past = state.children.is_empty() && state.listed;
            state.listed = true;
            let working = state.children.iter().filter(|child| child.working).count();
            if working >= MAX_WORKING {
                return Err(ToolError::Failed(format!(
                    "{working} agents are working: wait for one to answer first"
                )));
            }
            let name = unique(name, &state.children);
            let mut session = self.kit.history.start();
            session.parent = Some(state.parent.clone());
            session.name.clone_from(&name);
            session.workspace = self.kit.workspace.root().display().to_string();
            let stop = Arc::new(AtomicBool::new(false));
            let known = crate::interrupt::register_flag(&session.id, Arc::clone(&stop));
            let id = session.id.clone();
            state.children.push(Child {
                session,
                brief: Some({
                    let brief = brief::brief(&name, conversation.is_some(), part.as_ref());
                    let besides = part.as_ref().and_then(|_| self.kit.forks.besides());
                    match besides {
                        Some(besides) => format!("{brief}\n{besides}"),
                        None => brief,
                    }
                }),
                part: part.map(|part| Assigned {
                    part,
                    owes: false,
                    leaves: false,
                }),
                conversation,
                told,
                status: String::new(),
                open: true,
                working: false,
                stop,
                _known: known,
                letters: Arc::default(),
            });
            (id, name, past)
        };
        // Sent once the registry is let go (R6). What the agents before did stays in the list until
        // new ones begin, all of them gone.
        if let Some(ui) = self.kit.output.ui() {
            if past {
                ui.send(Event::AgentsCleared);
            }
            ui.send(Event::Started {
                id: id.clone(),
                name: name.clone(),
            });
        }
        Ok((id, name))
    }

    /// Give the agent with session `id` its next task, on a thread of its own. When the OS
    /// refuses one, the agent stays idle, and the model may send it the task again.
    pub(super) fn start(&self, id: &str, task: &str) -> Result<(), ToolError> {
        let working = |working: bool| {
            let mut state = self.registry.lock();
            if let Some(child) = state.children.iter_mut().find(|c| c.session.id == id) {
                child.working = working;
                child.stop.store(false, Ordering::SeqCst);
            }
        };
        working(true);
        let (kit, registry) = (self.kit, self.registry);
        let (child, task) = (id.to_string(), task.to_string());
        let thread = std::thread::Builder::new().name("rig-agent".into());
        let started = thread.spawn_scoped(self.scope, move || {
            child::work(kit, registry, &child, &task);
        });
        started.map(drop).map_err(|why| {
            working(false);
            ToolError::Failed(format!("the agent could not start (no thread: {why})"))
        })
    }

    fn send(&self, agent: &str, message: &str) -> Result<ToolOutput, ToolError> {
        let state = self.registry.lock();
        let at = find(&state, agent)?;
        let child = &state.children[at];
        let name = child.session.name.clone();
        if !child.open {
            return Err(ToolError::Failed(format!(
                "`{name}` is closed: spawn a new agent, and give it what it needs"
            )));
        }
        if child.working {
            child.letters.post(message);
            return Ok(ToolOutput::showing(
                format!(
                    "Sent to `{name}`: it reads it at its next step. Its answer comes to you as \
                     before."
                ),
                "Read at its next step",
            ));
        }
        let id = child.session.id.clone();
        drop(state);
        self.start(&id, message)?;
        Ok(ToolOutput::showing(
            format!(
                "`{name}` goes on with it in the background; its answer comes to you once it is \
                 done."
            ),
            WORKS,
        ))
    }

    fn list(&self) -> ToolOutput {
        let state = self.registry.lock();
        if state.children.is_empty() {
            return ToolOutput::from("No agents in this session yet.".to_string());
        }
        let rows: Vec<String> = state
            .children
            .iter()
            .map(|child| {
                let tasks = child.session.turns.len() + usize::from(child.working);
                let now = match (child.open, child.working) {
                    (false, _) => "closed".to_string(),
                    (true, true) => "working".to_string(),
                    (true, false) => {
                        format!("idle, the last task {}", child.status.replace('_', " "))
                    }
                };
                let tasks = crate::output::count(tasks, "task");
                format!(
                    "- `{}` (session {}): {now}, {tasks}",
                    child.session.name, child.session.id
                )
            })
            .collect();
        ToolOutput::from(rows.join("\n"))
    }

    fn close(&self, agent: &str) -> Result<ToolOutput, ToolError> {
        let mut state = self.registry.lock();
        let at = find(&state, agent)?;
        let child = &mut state.children[at];
        child.open = false;
        child.stop.store(true, Ordering::SeqCst);
        if !child.working {
            child.conversation = None;
        }
        let (name, id) = (child.session.name.clone(), child.session.id.clone());
        // The state is let go before the interface and the queue are touched (R6).
        drop(state);
        if let Some(ui) = self.kit.output.ui() {
            ui.for_lane(&id).send(Event::Closed);
        }
        (self.registry.queue).forget(|entry| entry.key.as_deref() == Some(id.as_str()));
        Ok(ToolOutput::from(format!(
            "Closed `{name}`; its session {id} stays saved."
        )))
    }
}

impl Tool for AgentsTool<'_, '_> {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: spec::NAME.into(),
            description: spec::description(self.kit.splits),
            input: spec::arguments(self.kit.splits),
        }
    }

    fn call(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        match asked::action(arguments).map_err(ToolError::Failed)? {
            Action::Split { .. } if self.kit.splits == Splits::No => Err(ToolError::Failed(
                "the person has turned splitting off: do the pieces yourself".into(),
            )),
            Action::Split { parts, then } => self.split(parts, then.as_deref()),
            Action::Spawn {
                task,
                name,
                context,
            } => self.spawn(&task, name, context),
            Action::Send { agent, message } => self.send(&agent, &message),
            Action::Wait { agents, timeout } => self.wait(&agents, timeout),
            Action::List => Ok(self.list()),
            Action::Close { agent } => self.close(&agent),
        }
    }
}
