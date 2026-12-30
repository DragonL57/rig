//! Test-only: an [`App`] driven as the person drives it (events and keys), and read back as the
//! terminal shows it. A frame goes through the real `Screen` into a fixed-size `vt100::Parser`,
//! and the tests assert on the rows a person would read. Spinners and durations are normalized,
//! so a snapshot does not depend on the moment it was drawn.

use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use protocol::{Asked, Command, End, Event, Input as Sent, Label, Outcome};

use super::app::App;
use super::event::{Input, Out};
use super::live;
// What the binary's tests drive the interface with too (`crate::testing`), here for this crate's.
use super::testing::plain;
pub(crate) use super::testing::{Term, ctrl, history, key, press, rows, typed};

/// Ctrl, Shift and a letter.
pub(crate) fn ctrl_shift(c: char) -> Input {
    Input::Key(KeyEvent::new(
        KeyCode::Char(c),
        KeyModifiers::CONTROL.union(KeyModifiers::SHIFT),
    ))
}

/// A mouse event at `(col, row)`.
pub(crate) fn mouse(kind: crossterm::event::MouseEventKind, col: u16, row: u16) -> Input {
    Input::Mouse(crossterm::event::MouseEvent {
        kind,
        column: col,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

/// Press, drag and release the left button from `from` to `to`.
pub(crate) fn select(from: (u16, u16), to: (u16, u16)) -> [Input; 3] {
    use crossterm::event::{MouseButton, MouseEventKind};
    [
        mouse(MouseEventKind::Down(MouseButton::Left), from.0, from.1),
        mouse(MouseEventKind::Drag(MouseButton::Left), to.0, to.1),
        mouse(MouseEventKind::Up(MouseButton::Left), to.0, to.1),
    ]
}

/// How a call reads, as the server labels it: the verb while it runs, once done, and its subject.
pub(crate) fn label(doing: &str, done: &str, subject: &str) -> Label {
    Label {
        doing: doing.into(),
        done: done.into(),
        subject: subject.into(),
    }
}

/// How a `bash` call of `command` reads.
pub(crate) fn ran(command: &str) -> Label {
    label("Running", "Ran", command)
}

/// Call `id` of `name` began.
pub(crate) fn call(id: &str, name: &str, label: &Label) -> Event {
    Event::Call {
        call: id.into(),
        name: name.into(),
        label: label.clone(),
        on: protocol::WorksOn::Other,
    }
}

/// Call `id` of `name` ended with `outcome`.
pub(crate) fn result(id: &str, name: &str, label: &Label, outcome: Outcome) -> Event {
    Event::Result {
        call: id.into(),
        name: name.into(),
        label: label.clone(),
        outcome,
    }
}

/// The lane `id` opened, called `name` (empty: not named yet).
pub(crate) fn lane_started(id: &str, name: &str) -> Event {
    Event::LaneStarted {
        id: id.into(),
        name: name.into(),
    }
}

/// A task of one turn that cost nothing ended as `status` after `millis`.
pub(crate) fn task_ended(status: &str, millis: u64) -> Event {
    Event::TaskEnded(End {
        status: status.into(),
        millis,
        turns: 1,
        speed: None,
        cost: 0.0,
    })
}

/// A call that ended well with `report`.
pub(crate) fn done(report: &str) -> Outcome {
    Outcome::Done {
        report: report.into(),
        shown: String::new(),
        pictures: vec![],
    }
}

/// A call that failed, or that the person refused when `declined`.
pub(crate) fn failed(why: &str, declined: bool) -> Outcome {
    Outcome::Failed {
        why: why.into(),
        declined,
        pictures: vec![],
    }
}

/// What the person sent the server so far, taken: each entry as `Command::Input` carries it.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "a test picks out the variant it checks"
)]
pub(crate) fn sent(app: &mut App) -> Vec<Sent> {
    let mut sent = vec![];
    app.outbox.retain(|out| match out {
        Out::Call(Command::Input(input)) => {
            sent.push(input.clone());
            false
        }
        _ => true,
    });
    sent
}

/// The texts of what the person sent, taken.
pub(crate) fn sent_texts(app: &mut App) -> Vec<String> {
    sent(app).into_iter().map(|input| input.text).collect()
}

/// The replies the person gave so far, taken, each with its question's id.
pub(crate) fn replies(app: &mut App) -> Vec<(u64, protocol::Reply)> {
    let mut replies = vec![];
    app.outbox.retain(|out| match out {
        Out::Reply(id, reply) => {
            replies.push((*id, reply.clone()));
            false
        }
        Out::Call(_) => true,
    });
    replies
}

/// The modes, each with what it does, as the server says them.
pub(crate) fn modes() -> Vec<(String, String)> {
    [
        ("default", "Works in the workspace without asking"),
        ("plan", "Read-only: file changes are refused"),
        ("bypass", "Everything runs without asking (-y)"),
        ("review", "The person's own mode."),
    ]
    .map(|(n, w)| (n.to_string(), w.to_string()))
    .to_vec()
}

/// The commands the interface sent so far other than entries, taken.
pub(crate) fn commands(app: &mut App) -> Vec<Command> {
    let mut commands = vec![];
    app.outbox.retain(|out| match out {
        Out::Call(Command::Input(_)) | Out::Reply(..) => true,
        Out::Call(command) => {
            commands.push(command.clone());
            false
        }
    });
    commands
}

/// Whether an effect of `tool` may happen, as the server asks it.
pub(crate) fn approve(tool: &str, summary: &str) -> Asked {
    Asked::Approve {
        tool: tool.into(),
        summary: summary.into(),
        again: "this command".into(),
    }
}

/// The lane's queue as the server shows it: whether it waits, the words steered, the entries
/// queued, what came back from the background.
pub(crate) fn queue(ready: bool, steered: &[&str], queued: &[&str], background: &[&str]) -> Event {
    let owned = |texts: &[&str]| texts.iter().map(|t| (*t).to_string()).collect();
    Event::Queue {
        ready,
        steered: owned(steered),
        queued: owned(queued),
        background: owned(background),
    }
}

/// The live area at `now` (what runs, the composer or the question open), as plain text.
pub(crate) fn live_area(app: &App, now: Instant) -> String {
    plain(&live::render(app, now).0)
}

/// `app` drawn once on a fresh terminal: its history not printed yet, then its live area.
pub(crate) fn render(app: &mut App, now: Instant) -> String {
    Term::new(app).draw(app, now)
}

/// `event` as session `id` (a lane or an agent) sends it.
pub(crate) fn in_session(id: &str, event: Event) -> protocol::ToClient {
    protocol::ToClient::Event {
        session: Some(id.into()),
        event,
    }
}

/// A directory of a test's own, removed when it is dropped.
pub(crate) struct Scratch(std::path::PathBuf);

impl Scratch {
    pub(crate) fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let name = format!("rig-tui-{}-{n}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub(crate) fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
