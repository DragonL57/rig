//! The desk: the lanes of a session at the terminal. Each lane is a whole session of its own
//! (its conversation, agents, jobs and stop) on a thread of its own, over what they all share
//! (the workspace, the session store). The person opens one with `/new` or from the list of saved
//! sessions, and the others go on behind the one shown. The desk ends when the last lane does,
//! and when one panics the others are stopped, so a scope never waits for ever on a lane at its
//! prompt.

mod ending;

use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::Scope;
use std::time::Duration;

use contracts::history::{History, Session};
use protocol::{Event, Target};

use self::ending::{AllLanes, Lanes, Leaving};
use crate::commands::repl;
use crate::compose::{Rig, Seat, Shared};
use crate::server::Ui;

/// Lanes open at most: opening another closes the oldest idle one.
pub(crate) const MAX_LANES: usize = 8;
/// Saved sessions the list shows at most.
const SAVED: usize = 20;

/// What the interface asks of the desk.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Request {
    /// Open a lane, or show it when it is open already.
    Open(Target),
    /// This directory's saved sessions, for the list.
    List,
    /// "Exit and stop tasks": every lane is stopped, then the process ends.
    Quit,
}

/// What wakes the desk: a request, the interface's connection gone, a lane's end.
enum Wake {
    Asked(Request),
    Gone,
    Left,
}

/// The requests as wakes, on a thread of its own until the interface's connection ends: the
/// desk waits on one channel for them and for its lanes' ends, and never polls.
fn forward(requests: Receiver<Request>, wake: &Sender<Wake>) {
    let forwarder = std::thread::Builder::new().name("rig-lane-requests".into());
    let told = wake.clone();
    let spawned = forwarder.spawn(move || {
        for request in requests {
            if told.send(Wake::Asked(request)).is_err() {
                return;
            }
        }
        let _ = told.send(Wake::Gone);
    });
    // No thread for them: nobody can ask the desk anything, as when the interface is gone.
    if spawned.is_err() {
        let _ = wake.send(Wake::Gone);
    }
}

/// What a lane does once built: its session at the prompt.
pub(crate) type Work<'w> = Box<dyn for<'r, 's> FnOnce(&'r mut Rig<'s>) -> i32 + Send + 'w>;

/// Builds a lane over what is shared, from its seat, and runs its work in it.
pub(crate) type Start<'a> = dyn Fn(&Shared, Seat, Work) -> i32 + Sync + 'a;

/// The session in `ui`: the first lane from `first` (with `task` as its first message), then a
/// lane for each request, until none is left.
pub(crate) fn run(
    shared: &Shared,
    ui: &Ui,
    requests: Receiver<Request>,
    first: Seat,
    task: Option<String>,
    start: &Start<'_>,
    quit: &(dyn Fn() + Sync),
) {
    let lanes = Lanes::default();
    #[expect(
        clippy::disallowed_methods,
        reason = "the desk's wakes: one per request the person makes and per lane's end, each \
                  taken at once"
    )]
    let (wake, woken) = std::sync::mpsc::channel();
    forward(requests, &wake);
    std::thread::scope(|scope| {
        let _all = AllLanes { lanes: &lanes, ui };
        let desk = Desk {
            shared,
            lanes: &lanes,
            ui,
            start,
            wake: &wake,
        };
        desk.open(scope, first, task, true);
        while lanes.count() > 0 && !lanes.panicked.load(Ordering::SeqCst) {
            // The desk holds a sender itself: the channel never ends while it waits.
            let Ok(woke) = woken.recv() else { break };
            match woke {
                Wake::Asked(Request::Open(target)) => desk.target(scope, target),
                Wake::Asked(Request::List) => desk.list(),
                Wake::Asked(Request::Quit) => lanes.quit(quit),
                // The interface is gone: the work stops, as "Exit and stop tasks" does.
                Wake::Gone => lanes.stop_all(),
                Wake::Left => {}
            }
        }
    });
}

/// What opening a lane needs.
struct Desk<'e> {
    shared: &'e Shared,
    lanes: &'e Lanes,
    ui: &'e Ui,
    start: &'e Start<'e>,
    /// Told when a lane ends.
    wake: &'e Sender<Wake>,
}

impl<'e> Desk<'e> {
    /// Open `target`; a session open already is shown, never opened twice.
    fn target<'s>(&self, scope: &'s Scope<'s, 'e>, target: Target) {
        let (shared, ui) = (self.shared, self.ui);
        if let Target::Saved(id) = &target
            && self.lanes.has(id)
        {
            return ui.send(Event::Show(id.clone()));
        }
        // The interface closed one to make room: it may still be ending.
        if !self
            .lanes
            .wait_until(Duration::from_secs(1), |open| open < MAX_LANES)
        {
            let said = format!("rig: {MAX_LANES} sessions are open: stop or quit one first");
            return ui.send(Event::Error(said));
        }
        match target {
            Target::New => match shared.seat(shared.history.start(), Some(ui.clone())) {
                Ok(seat) => self.open(scope, seat, None, false),
                Err(why) => ui.send(Event::Error(format!("rig: {why}"))),
            },
            Target::Saved(id) => {
                let seat = shared.history.load(&id);
                match seat.and_then(|session| shared.seat(session, Some(ui.clone()))) {
                    Ok(mut seat) => {
                        let root = shared.workspace.root();
                        seat.context = shared.fresh.resumed(&seat.session, root);
                        self.open(scope, seat, None, false);
                    }
                    Err(why) => ui.send(Event::Error(format!("rig: {why}"))),
                }
            }
        }
    }

    /// This directory's saved sessions for the list, newest first, without the agents'.
    fn list(&self) {
        let here = self.shared.workspace.root().display().to_string();
        let wanted = |session: &Session| crate::commands::sessions::ran_in(session, &here);
        let saved = self.shared.history.newest(SAVED, &wanted);
        // Fewer than asked for are all there are: nothing to count.
        let older = match saved.len() < SAVED {
            true => 0,
            false => self.shared.history.count(&wanted).saturating_sub(SAVED),
        };
        let rows = saved.iter().map(|session| {
            let (title, meta) = crate::commands::sessions::brief(session);
            protocol::Saved {
                id: session.id.clone(),
                title,
                meta,
            }
        });
        self.ui.send(Event::Saved(rows.collect(), older));
    }

    /// Start a lane on its own thread; one opened after the first is shown at once.
    fn open<'s>(&self, scope: &'s Scope<'s, 'e>, seat: Seat, task: Option<String>, first: bool) {
        let id = seat.session.id.clone();
        self.lanes.join(&id);
        // A resumed session is known by its title, else by its first task.
        let session = &seat.session;
        let name = (!session.title.is_empty())
            .then(|| session.title.clone())
            .or_else(|| session.turns.first().map(|turn| turn.goal.clone()))
            .unwrap_or_else(|| session.name.clone());
        self.ui.send(Event::LaneStarted {
            id: id.clone(),
            name,
        });
        if !first {
            self.ui.send(Event::Show(id.clone()));
        }
        let (shared, lanes, start) = (self.shared, self.lanes, self.start);
        let wake = self.wake.clone();
        // Outside the thread: when the OS refuses one, the closure drops it, and the lane leaves.
        let leaving = Leaving {
            lanes,
            id: id.clone(),
            wake,
        };
        let thread = std::thread::Builder::new().name("rig-lane".into());
        let started = thread.spawn_scoped(scope, move || {
            let _leaving = leaving;
            let work: Work = Box::new(move |rig| {
                // `--image` goes with the first lane's first task.
                if first {
                    rig.attached = rig.shared.options.images.clone();
                }
                // The desk's interface, tagged with the lane's id by `lane`: every seat here has
                // one, and the lane ends it (what it had waiting goes with it) once its title is
                // in.
                let Some(ui) = rig.ui.clone() else {
                    return crate::exit::OK;
                };
                repl::run(rig, &ui, task.as_deref())
            });
            start(shared, seat, work)
        });
        if let Err(why) = started {
            drop(self.ui.for_lane(&id).ends());
            let said = format!("rig: session {id} could not start (no thread: {why})");
            self.ui.send(Event::Error(said));
        }
    }
}
