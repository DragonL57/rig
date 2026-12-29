//! Stdio framing and one ordered mailbox for the connection. A slow peer cannot grow it forever.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread::{self, JoinHandle};

use protocol::ToClient;
use serde::Serialize;

use super::rpc::{self, Incoming};
use super::stdin::{self, Stdin, Stop};
use crate::error::Failure;

/// Enough for a prompt carrying an inline picture, but not an unbounded line from the peer.
const MAX_FRAME: u64 = 12 * 1024 * 1024;
const MAILBOX: usize = 128;

pub(super) enum Input {
    Wire(Incoming),
    Frame(ToClient),
    LaneEnded(String),
    /// A browser sign-in ended: its number, and how.
    Signed(u64, Result<(), String>),
    Eof(io::Result<()>),
}

#[derive(Clone)]
pub(super) struct Mail {
    send: SyncSender<Input>,
    overflow: Arc<AtomicBool>,
}

impl Mail {
    /// The session threads must never wait on the client (W6). End an overloaded connection
    /// rather than silently continue with missing state or permission updates.
    pub(super) fn post(&self, input: Input) {
        if let Err(TrySendError::Full(_)) = self.send.try_send(input) {
            self.overflow.store(true, Ordering::Release);
        }
    }
}

pub(super) struct Pipe {
    inbox: Option<Receiver<Input>>,
    seen: Option<SyncSender<()>>,
    mail: Mail,
    reader: Option<(JoinHandle<()>, Stop)>,
    out: io::BufWriter<io::StdoutLock<'static>>,
}

impl Pipe {
    pub(super) fn open() -> io::Result<Self> {
        let (send, inbox) = sync_channel(MAILBOX);
        let (seen, receipt) = sync_channel(1);
        let input = send.clone();
        let (stdin, stop) = Stdin::open()?;
        let reader = thread::Builder::new()
            .name("rig-acp-stdin".into())
            .spawn(move || {
                let result = read(stdin, &input, &receipt);
                let _ = input.send(Input::Eof(result));
            })?;
        let mail = Mail {
            send,
            overflow: Arc::new(AtomicBool::new(false)),
        };
        Ok(Self {
            inbox: Some(inbox),
            seen: Some(seen),
            mail,
            reader: Some((reader, stop)),
            out: io::BufWriter::new(io::stdout().lock()),
        })
    }

    pub(super) fn mail(&self) -> Mail {
        self.mail.clone()
    }

    pub(super) fn recv(&self) -> Result<Input, Failure> {
        let input = self.inbox.as_ref().and_then(|inbox| inbox.recv().ok());
        if self.mail.overflow.load(Ordering::Acquire) {
            return Err(Failure::Environment(
                "ACP connection's output queue is full".into(),
            ));
        }
        if matches!(input, Some(Input::Wire(_)))
            && let Some(seen) = &self.seen
        {
            let _ = seen.try_send(());
        }
        input.ok_or(Failure::Closed)
    }

    pub(super) fn write(&mut self, message: &impl Serialize) -> Result<(), Failure> {
        serde_json::to_writer(&mut self.out, message).map_err(|why| match why.io_error_kind() {
            Some(kind) => Failure::from_write(&io::Error::new(kind, why)),
            None => Failure::Environment(why.to_string()),
        })?;
        self.out
            .write_all(b"\n")
            .and_then(|()| self.out.flush())
            .map_err(|why| Failure::from_write(&why))
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        drop(self.inbox.take());
        drop(self.seen.take());
        if let Some((reader, stop)) = self.reader.take() {
            stdin::wake(stop, &reader);
            let _ = reader.join();
        }
    }
}

fn read(stdin: Stdin, send: &SyncSender<Input>, receipt: &Receiver<()>) -> io::Result<()> {
    let mut input = BufReader::new(stdin);
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = (&mut input)
            .take(MAX_FRAME + 1)
            .read_until(b'\n', &mut line)?;
        if read == 0 {
            return Ok(());
        }
        if u64::try_from(read).unwrap_or(u64::MAX) > MAX_FRAME {
            return Err(io::Error::other("ACP input exceeds the frame limit"));
        }
        if send.send(Input::Wire(rpc::decode(&line))).is_err() || receipt.recv().is_err() {
            return Ok(());
        }
    }
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod tests;
