//! What the end of a call and of a task adds to a session's transcript, and tells the others.

use std::time::Instant;

use protocol::{End, Label, Outcome};
use ratatui::text::{Line, Span};

use super::AgentState;
use crate::app::App;
use crate::cells;
use crate::printable::printable;
use crate::screen::Block;
use crate::style;
use crate::time::elapsed_ms;
use crate::tool_cell::{self, State};

/// A call that took this many milliseconds says so in its row.
const TOOK: u64 = 500;

impl App {
    /// The lane at `at` ended: it goes, another shown in its place; not as the person quits,
    /// when every lane ends and the screen stays as they left it.
    pub(super) fn lane_ended(&mut self, at: usize) {
        let id = self.views.sessions[at].id.clone();
        if let Some(next) = (!self.left).then(|| self.views.lane_ended(&id)).flatten() {
            self.show(&next);
        }
    }

    /// A call of the session at `at` ended, as a block: the person's refusal when the call failed
    /// on it (the gate's words), which uses up what they said; otherwise its outcome, and what they
    /// said waits for the call they refused (calls of several sessions finish in any order). How
    /// long it took, where that is worth a glance, ends its first row.
    pub(super) fn call_ended(
        &mut self,
        at: usize,
        call: &str,
        name: String,
        label: Label,
        outcome: Outcome,
        now: Instant,
    ) -> Block {
        let (width, open) = (self.width, self.thoughts.clone());
        let view = &mut self.views.sessions[at];
        let running = view.running.iter().position(|running| running.call == call);
        let started = running.map(|at| view.running.remove(at).since);
        if let Some(lane) = &mut view.lane {
            lane.steps.clear();
        }
        let lane = self.views.lane_of(at);
        if let Outcome::Failed { declined: true, .. } = outcome
            && let Some(lane) = self.views.sessions[lane].lane.as_deref_mut()
            && let Some(said) = lane.declined.take()
        {
            // No time on it: what passed was the person's answer, and the call never ran.
            return Block::drawn(width, move |width| {
                tool_cell::declined(&label, &said, width)
            });
        }
        let took = (started.map(|started| elapsed_ms(now, started)))
            .filter(|took| *took >= TOOK)
            .map(cells::duration);
        let chain = tool_cell::chain(&name, &label, &outcome);
        Block::drawn(width, move |width| {
            let state = State::Done(&outcome);
            let mut lines = tool_cell::lines(&name, &label, &state, width, open.fold());
            if let (Some(took), Some(head)) = (&took, lines.first_mut()) {
                head.spans
                    .push(Span::styled(format!(" · {took}"), style::dim()));
            }
            lines
        })
        .chained(chain)
    }

    /// The task of the session at `at` ended: its last row, and a line where it is not seen.
    pub(super) fn task_ended(&mut self, at: usize, end: End) -> Block {
        let (status, millis) = (end.status.clone(), end.millis);
        let width = self.width;
        let view = &mut self.views.sessions[at];
        view.busy = None;
        view.pace = None;
        view.summing_up = false;
        view.running.clear();
        view.worked += millis;
        if let Some(lane) = &mut view.lane {
            lane.stopping = false;
        }
        view.tasks += 1;
        let block = Block::drawn(width, move |width| cells::end(&end, width));
        // Its lane hears of an agent's end too, and the session shown of a lane's that
        // is not.
        let parent = view.parent.clone().and_then(|id| self.views.find(&id));
        let name = self.views.sessions[at].title().to_string();
        if let Some(parent) = parent {
            let line = finished_line("Agent", &name, &status, millis, "");
            self.push(parent, vec![line]);
        } else if at != self.views.home() {
            self.views.sessions[at].unseen = true;
            let line = finished_line("Session", &name, &status, millis, " · ← to open");
            let shown = self.views.shown_at();
            self.push(shown, vec![line]);
        }
        let view = &mut self.views.sessions[at];
        if view.state != AgentState::Closed {
            view.state = AgentState::Ended(status);
        }
        block
    }
}

/// `● Agent "scout" finished · 3m 38s` in its lane's transcript, and `● Session "…" finished ·
/// 3m 08s · ← to open` in the one shown; `after` ends it.
fn finished_line(kind: &str, name: &str, status: &str, millis: u64, after: &str) -> Line<'static> {
    let (dot, _, _, verb) = cells::ending(status);
    let took = cells::clock(millis / 1000);
    Line::from(vec![
        Span::styled("● ", dot),
        Span::raw(format!("{kind} \"{}\" {verb}", printable(name))),
        Span::styled(format!(" · {took}{after}"), style::dim()),
    ])
}
