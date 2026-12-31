use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use protocol::{Input, Target};

use super::*;
use crate::server::Ui;

const WAIT: Duration = Duration::from_secs(5);

/// A server on a thread of its own: where frames go in, what comes out, what the desk is asked.
struct Served {
    to_server: Sender<ToServer>,
    out: Receiver<ToClient>,
    desk: Receiver<Request>,
    peer: Arc<Peer>,
}

#[expect(
    clippy::disallowed_methods,
    reason = "the seam's channels, as the binary makes them"
)]
fn served() -> Served {
    let (to_server, incoming) = channel();
    let (out, from_server) = channel();
    let (desk, requests) = channel();
    let peer = Peer::new(out);
    let theirs = Arc::clone(&peer);
    std::thread::spawn(move || serve(&incoming, &theirs, &desk));
    Served {
        to_server,
        out: from_server,
        desk: requests,
        peer,
    }
}

impl Served {
    fn call(&self, id: u64, command: Command) {
        self.to_server.send(ToServer::Call { id, command }).unwrap();
    }

    /// What came of command `id`, past the events before it.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "a test picks out the variant it checks"
    )]
    fn done(&self, id: u64) -> Done {
        loop {
            match self.out.recv_timeout(WAIT).unwrap() {
                ToClient::Done { id: of, done } if of == id => return done,
                _ => {}
            }
        }
    }
}

#[test]
fn work_lists_what_runs_in_the_lanes() {
    let served = served();
    let ui = Ui::new(Arc::clone(&served.peer));
    let (id, name) = ("s1".to_string(), "first".to_string());
    ui.send(Event::LaneStarted { id, name });
    ui.for_lane("s1").send(Event::TaskStarted("fix it".into()));
    served.call(2, Command::Work);
    let running = |kind: &str, name: &str| protocol::Running {
        kind: kind.into(),
        name: name.into(),
    };
    let running = vec![running("session", "first")];
    assert_eq!(served.done(2), Done::Work { running });
}

/// Lane `id` open, as the desk says it.
fn open(served: &Served, id: &str) {
    let (id, name) = (id.to_string(), "first".to_string());
    Ui::new(Arc::clone(&served.peer)).send(Event::LaneStarted { id, name });
}

#[test]
fn what_the_person_types_is_the_lanes_next_entry() {
    let served = served();
    open(&served, "s1");
    let input = Input {
        session: "s1".into(),
        text: "fix it".into(),
        ..Input::default()
    };
    served.call(1, Command::Input(input));
    assert_eq!(served.done(1), Done::Ok);
    let entry = served.peer.inputs.next("s1").unwrap();
    assert_eq!(entry.text, "fix it");
}

#[test]
fn words_typed_while_the_lanes_task_runs_are_for_the_task() {
    let served = served();
    open(&served, "s1");
    let lane = Ui::new(Arc::clone(&served.peer)).for_lane("s1");
    lane.send(Event::TaskStarted("fix it".into()));
    let input = Input {
        session: "s1".into(),
        text: "use the cache".into(),
        ..Input::default()
    };
    served.call(1, Command::Input(input));
    assert_eq!(served.done(1), Done::Ok);
    assert_eq!(lane.steered(), ["use the cache"]);
}

#[test]
fn opening_listing_and_quitting_are_the_desks() {
    let served = served();
    served.call(
        1,
        Command::Open {
            target: Target::New,
        },
    );
    served.call(2, Command::List);
    served.call(3, Command::QuitAll);
    assert_eq!(served.done(3), Done::Ok);
    let asked: Vec<Request> = served.desk.try_iter().collect();
    assert_eq!(
        asked,
        [Request::Open(Target::New), Request::List, Request::Quit]
    );
}

#[test]
fn once_the_interface_is_gone_nothing_waits_for_the_person() {
    let served = served();
    let peer = Arc::clone(&served.peer);
    drop(served);
    assert_eq!(peer.inputs.next("s1"), None);
}

/// What came of command `id`, and the frames before it.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "a test picks out the variant it checks"
)]
fn until_done(frames: &Receiver<ToClient>, id: u64) -> (Vec<ToClient>, Done) {
    let mut before = vec![];
    loop {
        match frames.recv_timeout(WAIT).unwrap() {
            ToClient::Done { id: of, done } if of == id => return (before, done),
            frame => before.push(frame),
        }
    }
}
#[test]
fn what_is_typed_for_a_session_not_open_is_refused_and_kept_nowhere() {
    let served = served();
    let input = Input {
        session: "gone".into(),
        text: "fix it".into(),
        ..Input::default()
    };
    served.call(1, Command::Input(input));
    assert!(matches!(served.done(1), Done::Failed { why } if why.contains("gone")));
    served.call(
        2,
        Command::Close {
            session: "gone".into(),
        },
    );
    assert!(matches!(served.done(2), Done::Failed { .. }));
}

/// A lane's end forgets its queue first, then what runs lets the lane go (`Ends`): what the
/// person types in between is refused, never kept in a queue made again for a lane gone.
#[test]
fn what_is_typed_for_a_lane_that_is_ending_is_refused_and_kept_nowhere() {
    let served = served();
    open(&served, "s1");
    // The lane's end, half done: its queue forgotten, its work not let go yet.
    served.peer.inputs.forget("s1");
    let input = Input {
        session: "s1".into(),
        text: "fix it".into(),
        ..Input::default()
    };
    served.call(1, Command::Input(input));
    let (told, done) = until_done(&served.out, 1);
    assert!(
        matches!(&done, Done::Failed { why } if why.contains("s1")),
        "{done:?}"
    );
    let ended = told.iter().position(|frame| {
        matches!(
            frame,
            ToClient::Event {
                event: Event::LaneEnded,
                ..
            }
        )
    });
    let after = &told[ended.map_or(0, |at| at + 1)..];
    let queued = after.iter().any(|frame| {
        matches!(
            frame,
            ToClient::Event {
                event: Event::Queue { .. },
                ..
            }
        )
    });
    assert!(!queued, "a queue told for a lane gone: {told:?}");
}
