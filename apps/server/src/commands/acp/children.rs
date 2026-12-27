//! The agents a session starts, as child sessions: announced with `subagent_update` on the
//! parent, their work on their own session ids (the task as a `session_message` from the parent,
//! answers, tool calls), their state mirrored on the parent, and their permission requests
//! carrying the child's id. The client may only cancel a child; the child keeps no history of
//! its own on the wire, so a resumed parent does not bring its children back. A v1 client sees
//! children only when it said it shows them.

use std::collections::BTreeMap;

use protocol::{Asked, End, Event, Reply};
use serde_json::{Value, json};

use super::rpc::Error;
use super::session::Call;
use super::wire::Version;
use super::{Connection, Served, calls, prompt};
use crate::error::Failure;

/// One child the client knows.
pub(super) struct Child {
    pub(super) parent: String,
    name: String,
    calls: BTreeMap<String, Call>,
    /// The next entity id's number, its ids its own.
    next: u64,
    working: bool,
    pub(super) waiting: bool,
}

impl Child {
    fn id(&mut self, kind: &str) -> String {
        self.next += 1;
        format!("{kind}-{}", self.next)
    }
}

/// The children the connection announced, by their session ids.
pub(super) type Children = BTreeMap<String, Child>;

impl Connection {
    /// Agent `id`, called `name`, started in `parent`.
    pub(super) fn started(&mut self, parent: &str, id: String, name: String) -> Served {
        if !self.client().is_some_and(|client| client.subagents) {
            return Ok(());
        }
        let update = json!({"sessionUpdate":"subagent_update","sessionId":id,"title":name,
            "description":format!("An agent of this session, named {name}"),
            "capabilities":{"cancel":{}}});
        let child = Child {
            parent: parent.to_string(),
            name,
            calls: BTreeMap::new(),
            next: 0,
            working: false,
            waiting: false,
        };
        self.children.insert(id, child);
        self.update(parent, &update)
    }

    /// What child `id` did; nothing when the client does not know it.
    pub(super) fn child_event(&mut self, id: &str, event: Event) -> Served {
        let Some(child) = self.children.get_mut(id) else {
            return Ok(());
        };
        let parent = child.parent.clone();
        match event {
            Event::TaskStarted(task) => {
                child.working = true;
                let message = child.id("message");
                let update = json!({"sessionUpdate":"session_message","messageId":message,
                    "senderSessionId":parent,"recipientSessionId":id,
                    "content":[prompt::text(&task)]});
                self.update(id, &update)?;
                self.child_state(id, &json!({"state":"running"}))
            }
            Event::Answer(text) if !text.is_empty() => {
                let message = child.id("agent");
                let update = prompt::message("agent_message", &message, &[prompt::text(&text)]);
                self.update(id, &update)
            }
            Event::Call {
                call,
                name,
                label,
                on,
            } => {
                // An agent works where the session that started it does.
                let Some(lane) = self.lanes.get(&parent) else {
                    return Ok(());
                };
                let begun = Call {
                    id: child.id("tool"),
                    name,
                };
                let update = calls::began(&begun, &label, &on, &lane.cwd);
                child.calls.insert(call, begun);
                self.update(id, &update)
            }
            Event::Result {
                call,
                label,
                outcome,
                ..
            } => match child.calls.remove(&call) {
                Some(call) => self.update(id, &calls::ended(&call, &label, outcome, false)),
                None => Ok(()),
            },
            Event::TaskEnded(End { status, .. }) => {
                let (stop, final_status) = match status.as_str() {
                    "done" => ("end_turn", "failed"),
                    "interrupted" => ("cancelled", "cancelled"),
                    _ => ("error", "failed"),
                };
                child.working = false;
                child.waiting = false;
                let calls = std::mem::take(&mut child.calls);
                for (_, call) in calls {
                    let update = json!({"sessionUpdate":"tool_call_update",
                        "toolCallId":call.id,"status":final_status});
                    self.update(id, &update)?;
                }
                self.withdraw_session(id)?;
                self.child_state(id, &json!({"state":"idle","stopReason":stop}))
            }
            Event::Writing(_)
            | Event::Answer(_)
            | Event::Header(_)
            | Event::Note(_)
            | Event::Error(_)
            | Event::Mode(_)
            | Event::Step(_)
            | Event::Earlier(_)
            | Event::Updated(_)
            | Event::LaneStarted { .. }
            | Event::LaneEnded
            | Event::Saved(..)
            | Event::Show(_)
            | Event::Started { .. }
            | Event::Closed
            | Event::Spent(_)
            | Event::Total(_)
            | Event::AgentsCleared
            | Event::Prefill(_)
            | Event::Context(_)
            | Event::Jobs(_)
            | Event::JobOutput { .. }
            | Event::Queue { .. }
            | Event::Steered(_)
            | Event::Copy(_)
            | Event::Quit => Ok(()),
        }
    }

    /// Child `id`'s state now: on its own session (v2 has the update) and mirrored on its
    /// parent, both before anything later of either.
    pub(super) fn child_state(&mut self, id: &str, state: &Value) -> Served {
        let (Some(client), Some(child)) = (self.client(), self.children.get(id)) else {
            return Ok(());
        };
        let parent = child.parent.clone();
        if client.version == Version::V2 {
            let mut update = state.clone();
            update["sessionUpdate"] = json!("state_update");
            self.update(id, &update)?;
        }
        let mirror = json!({"sessionUpdate":"subagent_update","sessionId":id,"state":state});
        self.update(&parent, &mirror)
    }

    /// The child of `parent` whose approval `asked` is: its gate names it in the summary.
    pub(super) fn asking_child(&self, parent: &str, asked: &Asked) -> Option<String> {
        let Asked::Approve { summary, .. } = asked else {
            return None;
        };
        let name = summary.strip_prefix("[agent ")?.split_once(']')?.0;
        (self.children.iter())
            .find(|(_, child)| child.parent == parent && child.name == name)
            .map(|(id, _)| id.clone())
    }

    /// Child `id` waits on the person, or no longer does.
    pub(super) fn child_waiting(&mut self, id: &str, waiting: bool) -> Served {
        let Some(child) = self.children.get_mut(id) else {
            return Ok(());
        };
        if child.waiting == waiting || !child.working {
            return Ok(());
        }
        child.waiting = waiting;
        let state = if waiting {
            "requires_action"
        } else {
            "running"
        };
        self.child_state(id, &json!({"state":state}))
    }

    /// The children of `parent`, any depth down.
    pub(super) fn descendants(&self, parent: &str) -> Vec<String> {
        let mut found: Vec<String> = vec![];
        let mut look = vec![parent.to_string()];
        while let Some(session) = look.pop() {
            for (id, child) in &self.children {
                if child.parent == session && !found.contains(id) {
                    found.push(id.clone());
                    look.push(id.clone());
                }
            }
        }
        found
    }

    /// `session`'s pending requests and those of its children, any depth down.
    pub(super) fn withdraw_tree(&mut self, session: &str) -> Served {
        for child in self.descendants(session) {
            self.withdraw_session(&child)?;
        }
        self.withdraw_session(session)
    }

    /// `parent` was closed or ended: its children are no longer named on the connection.
    pub(super) fn forget_children(&mut self, parent: &str) {
        for id in self.descendants(parent) {
            self.children.remove(&id);
        }
    }

    /// `session/cancel` for child `id`: its foreground work stops (its end is told as any), and
    /// what it asks the person is withdrawn and answered no, for the gate it waits in is the
    /// session's, which does not see the child stop. False when `id` is no child.
    pub(super) fn cancel_child(&mut self, id: &str) -> Result<bool, Failure> {
        if !self.children.contains_key(id) {
            return Ok(false);
        }
        crate::interrupt::stop(id);
        let cancelled = json!({"outcome":{"outcome":"cancelled"}});
        let asked: Vec<(u64, Reply)> = (self.pending.iter())
            .filter(|(_, pending)| pending.session == id)
            .map(|(ui, pending)| (*ui, pending.answer(&cancelled)))
            .collect();
        for (ui, no) in asked {
            self.withdraw(ui)?;
            self.peer.replied(ui, no);
        }
        Ok(true)
    }

    /// A request the client may not send for a child: it observes children, it does not drive
    /// them.
    pub(super) fn restricted(&self, method: &str, params: &Value) -> Option<Error> {
        let session = params.get("sessionId")?.as_str()?;
        (self.children.contains_key(session) && method.starts_with("session/"))
            .then(|| Error::params(format!("{session} is a child session: only session/cancel")))
    }
}
