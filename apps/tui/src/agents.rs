//! How the sessions' events reach their views (`views.rs`): each session of the interface (a
//! lane) and the agents they started. Only the one shown goes to the terminal; showing
//! another clears the screen and its scrollback and draws that one's transcript from the start,
//! so what scrolls up is always one session's. The list's keys are in `list.rs`.

use std::time::Instant;

use protocol::Event;
use ratatui::text::{Line, Span};

use super::app::{Action, App};
use super::cells;
use super::screen::Block;
use super::style;
use super::views::{AgentState, SessionView};
use crate::printable::printable;

mod ends;

impl App {
    /// What happened in the session at `at`: its transcript grows, and so does the screen when it
    /// is the one shown. What is not a session's own goes to the interface as a whole.
    pub(super) fn on(&mut self, at: usize, event: Event, now: Instant) -> Option<Action> {
        let width = self.width;
        let event = super::here::event(event, self.files.root());
        self.before(at, &event, now);
        let view = &mut self.views.sessions[at];
        let block: Block = match event {
            Event::Header(facts) => {
                Block::drawn(width, move |width| cells::header_of(&facts, width))
            }
            // In an agent, a message its parent sent it while it worked, read at its next step.
            Event::Note(text) if view.parent.is_some() => Block::text(width, text, cells::user),
            Event::Note(text) => Block::text(width, text, cells::note),
            Event::Error(text) => Block::text(width, text, cells::error),
            Event::TaskStarted(goal) => {
                view.spoken = None;
                view.started(&goal, now);
                Block::text(width, goal, cells::user)
            }
            Event::Call {
                call, name, label, ..
            } => {
                view.calls(call, name, label, now);
                return None;
            }
            Event::Result {
                call,
                name,
                label,
                outcome,
            } => self.call_ended(at, &call, name, label, outcome, now),
            Event::Writing(writing) => {
                self.writing(at, writing, now);
                return None;
            }
            Event::Answer(text) if !text.trim().is_empty() => self.said_whole(at, text)?,
            Event::Answer(_) => return None,
            Event::TaskEnded(end) => self.task_ended(at, end),
            Event::Spent(tokens) => {
                view.tokens += tokens;
                return None;
            }
            Event::Started { id, name } => {
                let parent = Some(view.id.clone());
                if self.views.find(&id).is_none() {
                    let agent = SessionView::new(id, parent, name);
                    self.views.sessions.push(agent);
                }
                return None;
            }
            Event::Earlier(turns) => {
                self.earlier(at, turns);
                return None;
            }
            Event::Updated(update) => {
                if let Some(title) = update.title {
                    view.name = title;
                }
                return None;
            }
            Event::Closed => {
                view.state = AgentState::Closed;
                view.running.clear();
                view.busy = None;
                return None;
            }
            Event::AgentsCleared => {
                self.agents_cleared(at);
                return None;
            }
            Event::LaneEnded => {
                self.lane_ended(at);
                return None;
            }
            event @ (Event::Mode(_)
            | Event::Step(_)
            | Event::LaneStarted { .. }
            | Event::Saved(..)
            | Event::Show(_)
            | Event::Total(_)
            | Event::Prefill(_)
            | Event::Jobs(_)
            | Event::JobOutput { .. }
            | Event::Queue { .. }
            | Event::Steered(_)
            | Event::Copy(_)
            | Event::Quit) => return self.lane_event(at, event),
        };
        self.push(at, block);
        None
    }

    /// The session at `at` was resumed: its earlier tasks, the last few drawn.
    fn earlier(&mut self, at: usize, turns: Vec<protocol::Turn>) {
        let view = &mut self.views.sessions[at];
        view.tasks += turns.len();
        if let Some(last) = turns.last() {
            view.state = AgentState::Ended(last.status.clone());
        }
        for block in cells::earlier(turns, self.width) {
            self.push(at, block);
        }
    }

    /// What `event` ends before it is taken: the answer being written, the answer worked; and
    /// where a model turn begins, from which what it thinks is timed.
    fn before(&mut self, at: usize, event: &Event, now: Instant) {
        if matches!(event, Event::TaskStarted(_) | Event::Result { .. }) {
            self.views.sessions[at].turn = Some(now);
        }
        if super::writing::closes(event) {
            self.close_writing(at);
            // Another task, or the session gone: the answer worked is left as it is.
            self.freeze_for(at, event);
        }
    }

    /// `block` ends the transcript of the session at `at`, and is printed now when it is shown.
    pub(super) fn push(&mut self, at: usize, block: impl Into<Block>) {
        let block = block.into();
        let view = &mut self.views.sessions[at];
        // While an answer is worked, what comes after it waits to be printed after it.
        if let Some(worked) = &mut view.working {
            worked.after(block);
            return;
        }
        view.blocks.push(block.kept());
        if view.id == self.views.shown {
            self.pending.push(block);
        }
    }

    /// The lane at `at` let its agents go: their views go too.
    fn agents_cleared(&mut self, at: usize) {
        let lane = self.views.sessions[at].id.clone();
        // Out of one of its agents' views; another lane shown stays shown.
        if self.views.home() == at {
            self.show(&lane);
        }
        let theirs = |session: &SessionView| session.parent.as_ref() == Some(&lane);
        self.views.sessions.retain(|session| !theirs(session));
    }

    /// Show the session `id`: its whole transcript, from the top. Another lane's gives the
    /// list's keys back to the prompt: the rows it chose among were the other lane's. So does
    /// one shown in place of a lane that ended, though a job chosen is still drawn.
    pub(crate) fn show(&mut self, id: &str) {
        let Some(at) = self.views.find(id) else {
            return;
        };
        if id == self.views.shown {
            return;
        }
        // The lane shown until now, `None` when it just ended.
        let was = self.views.find(&self.views.shown);
        if was.map(|shown| self.views.lane_of(shown)) != Some(self.views.lane_of(at)) {
            self.views.focus = None;
        }
        self.views.shown = id.to_string();
        self.views.sessions[at].unseen = false;
        self.release_held();
        self.redraw();
    }

    /// The screen to be cleared and the session shown printed again from the top: at the next
    /// frame, once however often it is asked before it (a window dragged says every width).
    pub(crate) fn redraw(&mut self) {
        let Some(at) = self.views.find(&self.views.shown) else {
            return;
        };
        // The rows are about to be printed again at a new offset or width: old selection
        // coordinates would highlight and copy the wrong words.
        self.selection.clear();
        (self.views.replay, self.views.stale) = (true, true);
        if let Some(answer) = &mut self.views.sessions[at].writing {
            answer.replayed();
        }
        if let Some(worked) = &mut self.views.sessions[at].working {
            worked.replayed();
        }
    }

    /// The transcript of the session shown drawn again at the width now, when that was asked
    /// ([`App::redraw`]): what waits to be printed is all of it, before the frame adds its own.
    pub(super) fn redrawn(&mut self) {
        if !std::mem::take(&mut self.views.stale) {
            return;
        }
        let view = self.shown();
        let width = self.width;
        let mut blocks = vec![];
        if let Some(parent) = &view.parent {
            let parent = self.views.find(parent).map(|at| &self.views.sessions[at]);
            let parent = parent.map_or("", SessionView::title);
            blocks.push(heading(&view.name, parent).into());
        }
        blocks.extend(view.blocks.iter().map(|block| block.at(width)));
        self.pending = blocks;
        // The question's own rows above it went with the screen.
        for asked in &mut self.questions {
            asked.printed = false;
        }
    }

    /// Whether the screen must be cleared before the next frame: the view changed.
    pub(crate) fn take_replay(&mut self) -> bool {
        std::mem::take(&mut self.views.replay)
    }

    /// The session shown.
    pub(crate) fn shown(&self) -> &SessionView {
        &self.views.sessions[self.views.shown_at()]
    }

    /// Whether a session works: the spinner turns.
    pub(crate) fn moving(&self) -> bool {
        let mut sessions = self.views.sessions.iter();
        sessions.any(|view| view.busy.is_some() || !view.running.is_empty())
    }
}

/// The first block of an agent's view: which agent it is, and the session that started it.
fn heading(name: &str, parent: &str) -> Vec<Line<'static>> {
    let mut line = vec![
        Span::styled("◆ ", style::code()),
        Span::styled(format!("agent {}", printable(name)), style::bold()),
    ];
    if !parent.is_empty() {
        let by = format!("  ·  started by {}", printable(parent));
        line.push(Span::styled(by, style::dim()));
    }
    vec![Line::from(line)]
}

#[cfg(test)]
#[path = "agents_tests.rs"]
mod tests;
