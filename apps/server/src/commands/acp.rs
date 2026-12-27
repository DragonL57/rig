//! Local ACP v1 and v2 agent over stdio. The adapter drives llx's ordinary session lanes without a
//! terminal; the in-process protocol and `exec --json` are not part of the ACP wire.

mod auth;
mod calls;
mod children;
mod commands;
mod config;
mod events;
mod history;
mod interaction;
mod location;
mod options;
mod prompt;
mod providers;
mod requests;
mod rpc;
mod session;
mod session_options;
mod signing;
mod stdin;
mod transport;
mod turn;
mod wire;
mod worker;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use protocol::{Event, ToClient};
use serde_json::Value;

use self::interaction::Pending;
use self::rpc::Incoming;
use self::session::Lane;
use self::transport::{Input, Mail, Pipe};
use self::wire::Client;
use crate::autocompact::Compacting;
use crate::cli::RunOptions;
use crate::error::Failure;
use crate::modes::Modes;
use crate::server::Peer;

pub(super) fn run(options: RunOptions) -> Result<i32, Failure> {
    if options.cd.is_some()
        || options.json
        || options.schema.is_some()
        || options.output_last_message.is_some()
        || options.atif.is_some()
        || !options.images.is_empty()
    {
        return Err(Failure::Usage("llx acp receives its working directory and attachments from the client; -C, --image, --json, --schema, -o and --atif do not apply".into()));
    }
    let rules = crate::rules::Rules::new(&options.allow, &options.deny).map_err(Failure::Usage)?;
    let modes = Modes::load()?.with(&rules);
    modes.choose(options.mode.as_deref(), options.yes)?;
    let pipe = Pipe::open()
        .map_err(|why| Failure::Environment(format!("could not open ACP stdio: {why}")))?;
    let mail = pipe.mail();
    let peer = posting(mail);
    crate::interrupt::install();
    Connection {
        common: Common {
            compacting: Compacting::of(options.autocompact),
            options,
            modes,
        },
        pipe,
        peer,
        phase: Phase::Fresh,
        lanes: BTreeMap::new(),
        pending: HashMap::new(),
        children: BTreeMap::new(),
        told: None,
        signing: vec![],
    }
    .serve()?;
    Ok(crate::exit::OK)
}

/// The sessions' peer: its frames go to the connection's mailbox, a reply's words left out. They
/// come many times a second, and would take the places of the frames a client needs (R3).
fn posting(mail: Mail) -> Arc<Peer> {
    Peer::stream(move |frame| {
        if !is_writing(&frame) {
            mail.post(Input::Frame(frame));
        }
    })
}

/// Whether `frame` is a reply as it is written, which no ACP session or subagent is told of
/// ([`Connection::event`] says why).
fn is_writing(frame: &ToClient) -> bool {
    matches!(
        frame,
        ToClient::Event {
            event: Event::Writing(_),
            ..
        }
    )
}

pub(super) type Served = Result<(), Failure>;

enum Phase {
    Fresh,
    Ready(Client),
    Started(Client),
}

/// What every session of the connection goes by.
struct Common {
    options: RunOptions,
    modes: Modes,
    /// How their conversations are kept to their size: one choice, whichever session makes it.
    compacting: Compacting,
}

struct Connection {
    common: Common,
    pipe: Pipe,
    peer: Arc<Peer>,
    phase: Phase,
    lanes: BTreeMap<String, Lane>,
    pending: HashMap<u64, Pending>,
    children: children::Children,
    /// The sign-in status this connection was last told (`auth/status`, `auth/status_update`).
    told: Option<Value>,
    /// The browser sign-ins under way: what answers, cancels and, as the connection goes, ends
    /// and joins each.
    signing: Vec<signing::SignIn>,
}

impl Connection {
    fn serve(mut self) -> Served {
        loop {
            match self.pipe.recv()? {
                Input::Wire(message) => self.incoming(message)?,
                Input::Frame(frame) => self.frame(frame)?,
                Input::LaneEnded(session) => self.lane_ended(&session)?,
                Input::Signed(number, result) => self.signed(number, result)?,
                Input::Eof(result) => {
                    return result.map_err(|why| Failure::Environment(format!("ACP input: {why}")));
                }
            }
        }
    }

    fn incoming(&mut self, message: Incoming) -> Served {
        match message {
            Incoming::Request { id, method, params } => self.request(id, &method, params),
            Incoming::Notice { method, params } => self.notify(&method, params),
            Incoming::Reply { id, result } => match auth::sign_in_number(&id) {
                Some(number) => self.sign_in_answered(number, &result),
                None => self.answer(&id, &result),
            },
            Incoming::Invalid { id, error } => self.reply(&id, Err(error)),
            Incoming::Ignore => Ok(()),
        }
    }

    fn reply(&mut self, id: &Value, result: rpc::Result) -> Served {
        self.pipe.write(&rpc::response(id, result))
    }

    fn update(&mut self, session: &str, update: &Value) -> Served {
        if let Some(client) = self.client() {
            client.version.update(&mut self.pipe, session, update)?;
        }
        Ok(())
    }

    fn client(&self) -> Option<Client> {
        match self.phase {
            Phase::Fresh => None,
            Phase::Ready(client) | Phase::Started(client) => Some(client),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        for (id, lane) in &mut self.lanes {
            lane.cancel_work(id);
            lane.stop_worker();
        }
        self.peer.left();
    }
}
