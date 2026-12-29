//! One Streamable HTTP connection (MCP 2025-11-25, Transports): each message a POST of its own,
//! sent and read on a worker of the session's, through the app's web port; the session's id and
//! the protocol's version, once the handshake gave them, on every message after; ended with a
//! DELETE of the session, every worker joined (R2, R8). Each request has its own way back for its
//! answer and its own stop: a request given up is told to stop, its cancellation goes only once
//! it reached the server, and its late answer has nowhere to wait (R3). Nothing goes after the
//! DELETE.

mod halt;
mod reading;
mod worker;

use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use contracts::web::{Method, Request, Web};

use self::halt::Halt;
use self::worker::{Job, Kind};
use super::config::{Server, Transport};
use super::failure::Failure;
use super::peer::{GRACE, In};
use super::process::MAX_FRAME;

/// The most exchanges a session runs at once: the calls a program makes together, each with its
/// cancellation and its ping, with room.
pub(super) const WORKERS: usize = 64;

pub(super) struct Session {
    shared: Arc<Shared>,
    running: Mutex<Vec<Running>>,
}

/// An exchange under way: the request it carries, if it is one, its stop, its deadline and its
/// worker.
struct Running {
    id: Option<u64>,
    halt: Arc<Halt>,
    deadline: Instant,
    worker: JoinHandle<Result<(), &'static str>>,
}

/// What a session's workers share.
struct Shared {
    web: Arc<dyn Web>,
    address: String,
    /// The headers the editor gave, sent on every message.
    headers: Vec<(String, String)>,
    agreed: Mutex<Agreed>,
}

/// What the handshake settled: the session's id, if the server gave one, and the version; and
/// whether the server since ended the session (404), which no message may use again.
#[derive(Default, Clone)]
struct Agreed {
    session: Option<String>,
    version: Option<String>,
    expired: bool,
}

impl Session {
    pub(super) fn new(server: &Server, web: Arc<dyn Web>) -> Result<Self, Failure> {
        let Transport::Http { address, headers } = &server.transport else {
            return Err(Failure::Broken("not an HTTP MCP server"));
        };
        let headers = (headers.iter())
            .map(|header| (header.name.clone(), header.value.clone()))
            .collect();
        let shared = Shared {
            web,
            address: address.clone(),
            headers,
            agreed: Mutex::default(),
        };
        Ok(Self {
            shared: Arc::new(shared),
            running: Mutex::default(),
        })
    }

    /// The version the handshake agreed on, sent on every message from now on.
    pub(super) fn agree(&self, version: &str) {
        crate::lock(&self.shared.agreed).version = Some(version.to_owned());
    }

    /// The session's id, which nothing the model reads may show.
    pub(super) fn id(&self) -> Option<String> {
        crate::lock(&self.shared.agreed).session.clone()
    }

    /// The request `id` (`opening` the session: the handshake) posted on a worker of its own,
    /// given up at `deadline`: where its answer, or why none came, waits.
    pub(super) fn request(
        &self,
        frame: Vec<u8>,
        id: u64,
        opening: bool,
        deadline: Instant,
    ) -> Result<Receiver<In>, Failure> {
        let (answer, back) = sync_channel(1);
        let kind = Kind::Request {
            id,
            answer,
            opening,
        };
        self.start(kind, frame, deadline)?;
        Ok(back)
    }

    /// A notification posted and its exchange waited for: what is sent after it reaches the
    /// server after it, and a server that did not take it (anything but 202) fails the session.
    pub(super) fn deliver(&self, frame: Vec<u8>, deadline: Instant) -> Result<(), Failure> {
        let kind = Kind::Notice { after: None };
        match self.exchange(kind, frame, deadline)?.worker.join() {
            Ok(Ok(())) => Ok(()),
            Ok(Err(why)) => Err(Failure::Broken(why)),
            Err(_) => Err(Failure::Broken("MCP notification failed")),
        }
    }

    /// Request `id` given up: its exchange told to stop (it reads, resumes and sends nothing
    /// more), and `frame`, its cancellation, posted once the request went out (its last byte
    /// handed to the client, or the server's answer begun), never if it did not leave: however
    /// slow the server is to answer, it has the cancellation while it works. A cancellation that
    /// still reached it first, on another connection, names a request it does not know, which
    /// the specification has it ignore.
    pub(super) fn cancel(&self, id: u64, frame: Vec<u8>) -> Result<(), Failure> {
        let running = (crate::lock(&self.running).iter())
            .find(|running| running.id == Some(id))
            .map(|running| (Arc::clone(&running.halt), running.deadline + GRACE));
        let (after, deadline) = match running {
            Some((halt, deadline)) => {
                halt.halt();
                (Some(halt), deadline)
            }
            None => (None, Instant::now() + GRACE),
        };
        self.start(Kind::Notice { after }, frame, deadline)
    }

    /// The session ended: each request told to stop, each notification (a cancellation among
    /// them) let end, each request's messages on their way (its POST, a resumption, an answer to
    /// the server) waited for until they went out, and only then the server asked to delete the
    /// session (a server that will not answers 405, which is as good); every worker joined. A
    /// worker held in a read the server never ends returns at its deadline at the latest.
    pub(super) fn end(&mut self) {
        let running = std::mem::take(&mut *crate::lock(&self.running));
        let (requests, notices): (Vec<_>, Vec<_>) =
            (running.into_iter()).partition(|running| running.id.is_some());
        for running in &requests {
            running.halt.halt();
        }
        for running in notices {
            let _ = running.worker.join();
        }
        for running in &requests {
            running.halt.quiet(running.deadline + GRACE);
        }
        let agreed = crate::lock(&self.shared.agreed).clone();
        if agreed.session.is_some() && !agreed.expired {
            let headers = self.shared.headers(&agreed);
            let request = Request {
                method: Method::Delete,
                address: &self.shared.address,
                headers: &headers,
                body: &[],
                deadline: Instant::now() + GRACE,
                limit: MAX_FRAME,
            };
            let _ = self.shared.web.exchange(&request, &mut |_| false);
        }
        for running in requests {
            let _ = running.worker.join();
        }
    }

    /// An exchange started, and kept until it ends.
    fn start(&self, kind: Kind, frame: Vec<u8>, deadline: Instant) -> Result<(), Failure> {
        // The workers that ended are joined; a session with too many still going is broken.
        let mut running = crate::lock(&self.running);
        let (done, going): (Vec<_>, Vec<_>) = (std::mem::take(&mut *running).into_iter())
            .partition(|running| running.worker.is_finished());
        *running = going;
        let started = match running.len() < WORKERS {
            true => (self.exchange(kind, frame, deadline)).map(|exchange| running.push(exchange)),
            false => Err(Failure::Broken("MCP server has too many requests open")),
        };
        drop(running);
        (done.into_iter()).for_each(|running| drop(running.worker.join()));
        started
    }

    fn exchange(&self, kind: Kind, frame: Vec<u8>, deadline: Instant) -> Result<Running, Failure> {
        if crate::lock(&self.shared.agreed).expired {
            return Err(Failure::Broken("MCP session expired"));
        }
        let id = match &kind {
            Kind::Request { id, .. } => Some(*id),
            Kind::Notice { .. } => None,
        };
        let halt = Arc::new(Halt::default());
        let job = Job {
            shared: Arc::clone(&self.shared),
            halt: Arc::clone(&halt),
            kind,
            frame,
            deadline,
        };
        let worker = std::thread::Builder::new()
            .name("rig-mcp-http".into())
            .spawn(move || worker::run(&job))
            .map_err(|_private| Failure::Broken("cannot start an MCP exchange"))?;
        Ok(Running {
            id,
            halt,
            deadline,
            worker,
        })
    }
}

impl Shared {
    /// The headers of every message: those configured, then, once agreed, the version and the
    /// session's id.
    fn headers<'a>(&'a self, agreed: &'a Agreed) -> Vec<(&'a str, &'a str)> {
        let mut headers: Vec<_> = (self.headers.iter())
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        if let Some(version) = &agreed.version {
            headers.push(("MCP-Protocol-Version", version));
        }
        if let Some(session) = &agreed.session {
            headers.push(("MCP-Session-Id", session));
        }
        headers
    }

    /// The session ended by the server (404): no message uses it again.
    fn expire(&self) {
        crate::lock(&self.agreed).expired = true;
    }
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
