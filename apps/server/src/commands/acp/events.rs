//! Translate lane events to the ACP foreground lifecycle, retained messages and tool updates.

use protocol::{Approval, Asked, End, Event, Reply, ToClient};
use serde_json::{Value, json};

use super::interaction::{self, Pending};
use super::rpc;
use super::session::Call;
use super::turn::Stop;
use super::{Connection, Served, calls, prompt};
use crate::error::Failure;

impl Connection {
    pub(super) fn frame(&mut self, frame: ToClient) -> Served {
        match frame {
            ToClient::Event {
                session: Some(session),
                event,
            } => self.event(&session, event),
            ToClient::Ask { id, session, asked } => self.ask(id, session, asked),
            ToClient::Resolved { id } => self.withdraw(id),
            ToClient::Done { .. } | ToClient::Event { session: None, .. } => Ok(()),
        }
    }

    fn event(&mut self, session: &str, event: Event) -> Served {
        let Some(lane) = self.lanes.get_mut(session) else {
            return self.child_event(session, event);
        };
        match event {
            Event::Answer(text) if !text.is_empty() => {
                let id = lane.journal.id("agent");
                let update = prompt::message("agent_message", &id, &[prompt::text(&text)]);
                self.retain(session, &update)
            }
            Event::Call {
                call,
                name,
                label,
                on,
            } => {
                let begun = Call {
                    id: lane.journal.id("tool"),
                    name,
                };
                let update = calls::began(&begun, &label, &on, &lane.cwd);
                lane.calls.insert(call, begun);
                self.retain(session, &update)
            }
            Event::Result {
                call,
                label,
                outcome,
                ..
            } => {
                let Some(call) = lane.calls.remove(&call) else {
                    return Ok(());
                };
                let cancelled = lane
                    .active
                    .as_ref()
                    .is_some_and(super::session::Active::cancelled);
                self.retain(session, &calls::ended(&call, &label, outcome, cancelled))
            }
            Event::Error(error) => {
                if let Some(active) = &mut lane.active {
                    active.error = Some(error);
                }
                Ok(())
            }
            Event::TaskEnded(End { status, .. }) => self.complete(session, &status),
            Event::Started { id, name } => self.started(session, id, name),
            Event::Updated(update) => {
                lane.title = update.title;
                let update = lane.journal.info(lane.title.as_deref());
                self.update(session, &update)
            }
            // These are presentation events for the terminal, not ACP history or state changes.
            Event::Header(_)
            | Event::Note(_)
            | Event::Mode(_)
            | Event::TaskStarted(_)
            | Event::Step(_)
            // A reply's words as written are not sent: v2 keeps an answer as one message its
            // journal replays, and a request asked again could not take back what was sent.
            | Event::Writing(_)
            | Event::Answer(_)
            | Event::Earlier(_)
            | Event::LaneStarted { .. }
            | Event::LaneEnded
            | Event::Saved(..)
            | Event::Show(_)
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

    fn retain(&mut self, session: &str, update: &Value) -> Served {
        if let Some(lane) = self.lanes.get_mut(session) {
            lane.journal.insert(update).map_err(|why| {
                Failure::Environment(format!("could not retain ACP output: {}", why.into_value()))
            })?;
            self.update(session, update)?;
        }
        Ok(())
    }

    fn complete(&mut self, session: &str, status: &str) -> Served {
        self.withdraw_session(session)?;
        let Some(client) = self.client() else {
            return Ok(());
        };
        let Some(lane) = self.lanes.get_mut(session) else {
            return Ok(());
        };
        let Some(active) = lane.active.take() else {
            return Ok(());
        };
        let error = active.error.as_deref();
        let stop = match status {
            _ if active.cancelled() => Stop::Cancelled,
            "done" => Stop::End,
            "interrupted" => Stop::Cancelled,
            "exhausted" if error.is_some_and(|text| text.starts_with("out of turns")) => {
                Stop::MaxTurns
            }
            _ => Stop::Failed(error.unwrap_or("Agent work failed")),
        };
        let calls = std::mem::take(&mut lane.calls);
        let final_status = if matches!(stop, Stop::Cancelled) {
            "cancelled"
        } else {
            "failed"
        };
        for (_, call) in calls {
            self.retain(
                session,
                &json!({"sessionUpdate":"tool_call_update",
                "toolCallId":call.id,"status":final_status}),
            )?;
        }
        // What the task changed is told before it ends (v2: before its idle update).
        self.settings_moved(client.version)?;
        active.turn.finish(&mut self.pipe, session, stop)?;
        if let Some(lane) = self.lanes.get_mut(session) {
            lane.next(&mut self.pipe, client.version, session)?;
        }
        Ok(())
    }

    fn ask(&mut self, id: u64, session: String, asked: Asked) -> Served {
        let Some(client) = self.client() else {
            return Ok(());
        };
        let Some(lane) = self.lanes.get(&session) else {
            self.peer.abandon(Some(&session));
            return Ok(());
        };
        if !lane.close_ids.is_empty()
            || lane
                .active
                .as_ref()
                .is_some_and(super::session::Active::cancelled)
        {
            self.peer.abandon(Some(&session));
            return Ok(());
        }
        if matches!(asked, Asked::Question { .. }) && !client.form {
            self.peer.replied(id, Reply::Question(None));
            return Ok(());
        }
        let child = self.asking_child(&session, &asked);
        let session = child.clone().unwrap_or(session);
        let call = match &asked {
            Asked::Approve { tool, summary, .. } if !summary.starts_with("[agent ") => {
                lane.call_for(tool)
            }
            Asked::Question { .. } => lane.call_for("ask"),
            Asked::Approve { .. }
            | Asked::Choose { .. }
            | Asked::ChooseAdjustable { .. }
            | Asked::Scale { .. }
            | Asked::Line { .. } => None,
        };
        let Some((pending, request)) = Pending::request(session, id, asked, call, client.version)
        else {
            self.peer.replied(id, Reply::Choice(None));
            return Ok(());
        };
        let session = &pending.session;
        if let Some(lane) = self.lanes.get_mut(session)
            && lane.calls.len() <= 1
            && let Some(active) = &mut lane.active
        {
            active.waiting = true;
            lane.state(&mut self.pipe, client.version, session)?;
        }
        if pending.proxy.is_some() {
            let mut update = request["params"]["toolCall"].clone();
            update["sessionUpdate"] = json!("tool_call_update");
            self.update(session, &update)?;
        }
        if child.is_some() {
            self.child_waiting(&pending.session, true)?;
        }
        self.pending.insert(id, pending);
        self.pipe.write(&request)
    }

    pub(super) fn answer(&mut self, id: &Value, result: &Value) -> Served {
        if let Some(id) = interaction::ui_id(id)
            && let Some(pending) = self.pending.remove(&id)
        {
            self.resumed_progress(&pending.session)?;
            let reply = pending.answer(result);
            let status = if matches!(reply, Reply::Approval(Approval::Yes)) {
                "completed"
            } else {
                "failed"
            };
            self.finish_proxy(&pending, status)?;
            self.peer.replied(id, reply);
        }
        Ok(())
    }

    /// Question `id` taken back from the client, with the call made up for it.
    pub(super) fn withdraw(&mut self, id: u64) -> Served {
        if let Some(pending) = self.pending.remove(&id) {
            self.pipe.write(&rpc::notice(
                "$/cancel_request",
                &json!({"requestId":interaction::wire_id(id)}),
            ))?;
            self.finish_proxy(&pending, "failed")?;
            self.resumed_progress(&pending.session)?;
        }
        Ok(())
    }

    fn resumed_progress(&mut self, session: &str) -> Served {
        if self.children.contains_key(session) {
            return self.child_waiting(session, false);
        }
        if let Some(client) = self.client()
            && let Some(lane) = self.lanes.get_mut(session)
            && let Some(active) = &mut lane.active
            && active.waiting
            && !active.cancelled()
        {
            active.waiting = false;
            lane.state(&mut self.pipe, client.version, session)?;
        }
        Ok(())
    }

    fn finish_proxy(&mut self, pending: &Pending, status: &str) -> Served {
        if let Some(id) = &pending.proxy {
            self.update(
                &pending.session,
                &json!({
                    "sessionUpdate":"tool_call_update","toolCallId":id,"status":status
                }),
            )?;
        }
        Ok(())
    }

    pub(super) fn withdraw_session(&mut self, session: &str) -> Served {
        let ids: Vec<_> = self
            .pending
            .iter()
            .filter_map(|(id, pending)| (pending.session == session).then_some(*id))
            .collect();
        for id in ids {
            self.withdraw(id)?;
        }
        Ok(())
    }

    pub(super) fn lane_ended(&mut self, session: &str) -> Served {
        self.withdraw_tree(session)?;
        self.forget_children(session);
        if let Some(client) = self.client()
            && let Some(mut lane) = self.lanes.remove(session)
        {
            lane.cancel_held(&mut self.pipe, client.version, None)?;
            if let Some(active) = lane.active.take() {
                active.turn.finish(
                    &mut self.pipe,
                    session,
                    Stop::Failed("The session worker ended unexpectedly"),
                )?;
            }
            let close_ids = std::mem::take(&mut lane.close_ids);
            drop(lane);
            for id in &close_ids {
                self.reply(id, Ok(json!({})))?;
            }
        }
        Ok(())
    }
}
