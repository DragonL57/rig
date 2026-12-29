//! One message's exchange with an HTTP server, on a worker of the session's. A notification, or an
//! answer to the server, is taken with 202 and no body. A request is answered with one JSON body or
//! an event stream; the server's own requests in a stream are answered on the spot, and a stream
//! that closed before the answer is resumed from its last event (a GET with `Last-Event-ID`, after
//! the wait the stream asked for), all within the message's deadline. Nothing is sent once the
//! exchange was told to stop or the server ended the session, and a cancellation goes only after
//! the request it names reached the server.

use std::sync::Arc;
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

use contracts::web::{Method, Part, Request, WebError};

use super::Shared;
use super::halt::{Halt, Sending, Went};
use super::reading::Reading;
use crate::mcp::peer::{GRACE, In};
use crate::mcp::process::MAX_FRAME;

/// The wait before resuming a stream that set none.
const RETRY: Duration = Duration::from_secs(1);
/// The most times one request's stream is resumed: a server that closes it at once each time
/// would otherwise be asked again until the deadline.
const RESUMES: usize = 16;
/// How far short of its deadline a broken exchange still counts as one that ran out of time.
const SLACK: Duration = Duration::from_millis(100);
/// Why a notification the server did not take failed.
const NOT_TAKEN: &str = "MCP server did not take the notification";

/// What an exchange carries.
pub(super) enum Kind {
    /// A request: its id, its way back, and whether it opens the session (the handshake).
    Request {
        id: u64,
        answer: SyncSender<In>,
        opening: bool,
    },
    /// A notification; `after`, the exchange of the request a cancellation names, which must
    /// reach the server first.
    Notice { after: Option<Arc<Halt>> },
}

pub(super) struct Job {
    pub(super) shared: Arc<Shared>,
    pub(super) halt: Arc<Halt>,
    pub(super) kind: Kind,
    pub(super) frame: Vec<u8>,
    pub(super) deadline: Instant,
}

/// The exchange; a request that got no answer says why on its way back.
pub(super) fn run(job: &Job) -> Result<(), &'static str> {
    let outcome = match &job.kind {
        Kind::Notice { after } => job.notice(after.as_deref()),
        Kind::Request {
            id,
            answer,
            opening,
            ..
        } => job.request(*id, answer, *opening),
    };
    // Its way back holds one message: the answer, or this.
    if let (Err(why), Kind::Request { answer, .. }) = (&outcome, &job.kind) {
        let _ = answer.try_send(In::Lost(why));
    }
    // An exchange that ended before its message left will not send it now.
    job.halt.went(Went::Never);
    outcome
}

impl Job {
    fn request(&self, id: u64, answer: &SyncSender<In>, opening: bool) -> Result<(), &'static str> {
        // Where the logical stream is: the event to resume it from, the wait it asked for.
        let (mut last_id, mut retry): (Option<String>, Option<u64>) = (None, None);
        for resumed in 0..=RESUMES {
            let agreed = crate::lock(&self.shared.agreed).clone();
            let mut headers = self.shared.headers(&agreed);
            let (method, body) = match (resumed, &last_id) {
                (0, _) | (_, None) => {
                    headers.push(("Accept", "application/json, text/event-stream"));
                    headers.push(("Content-Type", "application/json"));
                    (Method::Post, self.frame.as_slice())
                }
                (_, Some(last)) => {
                    headers.push(("Accept", "text/event-stream"));
                    headers.push(("Last-Event-ID", last));
                    (Method::Get, &[][..])
                }
            };
            let request = self.ask(method, &headers, body, self.deadline);
            // Given up before it left, it never does; a session ended meanwhile takes nothing.
            let Some(sending) = self.dispatch()? else {
                return Ok(());
            };
            let mut reading = Reading::new(self, &agreed, id, answer, opening, method, sending);
            let sent = self
                .shared
                .web
                .exchange(&request, &mut |part| reading.take(part));
            self.halt.went(went(&sent));
            // A body cut short is no answer, however whole its JSON looks.
            if sent.is_ok() {
                reading.finish();
            }
            if let Some(why) = reading.failure {
                return Err(why);
            }
            if reading.answered || self.halt.halted() {
                return Ok(());
            }
            // A stream that stopped after an event with an id is resumed from it; anything else
            // without the answer is the request lost.
            if let Some(closed) = reading.closed.take() {
                retry = closed.retry.or(retry);
                last_id = closed.last_id;
            }
            // A transport's timer may end the exchange just short of its deadline: that is the
            // request running out of time, as its peer sees it do, never a broken one.
            let left = self.deadline.saturating_duration_since(Instant::now());
            if matches!(sent, Err(WebError::Unanswered(_))) && left < SLACK {
                self.halt.pause(self.deadline);
                return Ok(());
            }
            if last_id.is_none() || !reading.streamed() {
                return Err(match sent {
                    Err(WebError::Unsent(_)) => "MCP server could not be reached",
                    Err(WebError::Unanswered(_)) => "MCP server did not answer",
                    Ok(()) => "MCP server ended its answer without one",
                });
            }
            let until = Instant::now() + retry.map_or(RETRY, Duration::from_millis);
            // A wait past the deadline ends there: the request runs out of time as its peer sees
            // it do (a late request is cancelled and the server pinged), never sooner.
            if !self.halt.pause(until.min(self.deadline)) || until >= self.deadline {
                return Ok(());
            }
        }
        Err("MCP server's stream kept breaking")
    }

    /// The notification, sent once the request it cancels (`after`) reached the server, and not at
    /// all if that never did.
    fn notice(&self, after: Option<&Halt>) -> Result<(), &'static str> {
        if let Some(after) = after
            && after.settled(self.deadline) != Went::Out
        {
            return Ok(());
        }
        self.post(&self.frame, self.deadline)
    }

    /// `frame`, a notification or an answer to the server, taken with 202 and no body; a session
    /// the server ended (404) ends here too, and one it ended before takes nothing.
    fn post(&self, frame: &[u8], deadline: Instant) -> Result<(), &'static str> {
        let agreed = crate::lock(&self.shared.agreed).clone();
        let mut headers = self.shared.headers(&agreed);
        headers.push(("Accept", "application/json, text/event-stream"));
        headers.push(("Content-Type", "application/json"));
        let request = self.ask(Method::Post, &headers, frame, deadline);
        let Some(sending) = self.dispatch()? else {
            return Ok(());
        };
        let mut sending = Some(sending);
        let (mut status, mut empty) = (0, true);
        let sent = self.shared.web.exchange(&request, &mut |part| match part {
            Part::Sent => {
                sending.take();
                true
            }
            Part::Head { status: got, .. } => {
                sending.take();
                status = got;
                got == 202
            }
            Part::Body(bytes) => {
                empty &= bytes.is_empty();
                empty
            }
            Part::Event(_) => {
                empty = false;
                false
            }
            Part::Closed { .. } => true,
        });
        drop(sending);
        self.halt.went(went(&sent));
        match (sent, status) {
            (Ok(()), 202) if empty => Ok(()),
            (Ok(()), 404) if agreed.session.is_some() => {
                self.shared.expire();
                Err("MCP session expired")
            }
            (Ok(()), _) => Err(NOT_TAKEN),
            (Err(_), _) => Err("MCP server could not be reached"),
        }
    }

    /// A message on its way, if the exchange may still send and the server did not end the
    /// session; nothing, if the exchange was told to stop.
    fn dispatch(&self) -> Result<Option<Sending<'_>>, &'static str> {
        // A session the server ended takes no message, a resumption neither.
        if crate::lock(&self.shared.agreed).expired {
            return Err("MCP session expired");
        }
        Ok(self.halt.dispatch())
    }

    fn ask<'a>(
        &'a self,
        method: Method,
        headers: &'a [(&'a str, &'a str)],
        body: &'a [u8],
        deadline: Instant,
    ) -> Request<'a> {
        Request {
            method,
            address: &self.shared.address,
            headers,
            body,
            deadline,
            limit: MAX_FRAME,
        }
    }

    /// The server's own request answered with `frame`, within a grace: an answer it did not take
    /// leaves it waiting, which fails the request it came in.
    pub(super) fn reply(&self, frame: &[u8]) -> Result<(), &'static str> {
        let deadline = self.deadline.min(Instant::now() + GRACE);
        (self.post(frame, deadline)).map_err(|why| match why {
            NOT_TAKEN => "MCP server did not take rig's answer",
            other => other,
        })
    }
}

/// Where an exchange's message went, by how the exchange ended: one that never reached the
/// server never left; one cut off after may have arrived.
const fn went(sent: &Result<(), WebError>) -> Went {
    match sent {
        Err(WebError::Unsent(_)) => Went::Never,
        Ok(()) | Err(WebError::Unanswered(_)) => Went::Out,
    }
}
