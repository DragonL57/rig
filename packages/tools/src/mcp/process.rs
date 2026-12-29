//! A child spoken to on its stdio, in the ordinary shell's process session and sandbox: whole lines
//! each way, written on a thread and read on another, and MCP's stdio shutdown. A server is one, and
//! so is the engine a program of the model's runs in.

mod environment;
mod wire;

use std::io::Write;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::time::{Duration, Instant};

pub(super) use self::wire::{MAX_FRAME, Out, frame, read};
use super::config::{Server, Transport};
use super::failure::Failure;
use super::peer::GRACE;
use crate::shell::{self, Held, Quiet, Scope, Tracked};
use crate::workspace::Workspace;

/// A running child, its input and the threads that write and read it.
pub(super) struct Pipe {
    child: Child,
    _tracked: Tracked,
    _sandbox: Held,
    send: SyncSender<Out>,
    /// Closes as the child's output does.
    ended: Mutex<Receiver<()>>,
}

/// `server`'s process in `scope`, made and not started, and what holds its sandbox.
pub(super) fn launched(
    server: &Server,
    workspace: &Workspace,
    hidden: &[String],
    scope: Scope,
) -> Result<(Command, Held), Failure> {
    let Transport::Stdio { command, args, env } = &server.transport else {
        return Err(Failure::Broken("not a stdio MCP server"));
    };
    let script = format!("exec {}", shell::argv(command, args));
    let data: Vec<_> = server
        .plugin
        .iter()
        .map(|plugin| plugin.data.clone())
        .collect();
    let made = shell::scoped_writing(&script, scope, workspace, hidden, Quiet::Off, &data);
    let (mut launcher, sandbox) =
        made.map_err(|_private| Failure::Broken("cannot set up the MCP process sandbox"))?;
    let plugin = server.plugin.as_ref();
    environment::give(
        &mut launcher,
        env,
        plugin,
        workspace,
        hidden,
        sandbox.scratch(),
    );
    launcher.current_dir(plugin.map_or_else(|| workspace.root(), |plugin| &plugin.cwd));
    Ok((launcher, sandbox))
}

impl Pipe {
    /// `launcher` started, what it writes read by `read` on a thread of its own, which may answer it
    /// by the way it is given. With `room` frames waiting for it to read them, it takes no more.
    pub(super) fn start(
        (mut launcher, sandbox): (Command, Held),
        room: usize,
        read: impl FnOnce(ChildStdout, &SyncSender<Out>) + Send + 'static,
    ) -> Result<Self, Failure> {
        launcher
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let (mut child, tracked) = shell::spawn(&mut launcher)
            .map_err(|_private| Failure::Broken("cannot launch the MCP process"))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let (send, outbound) = sync_channel(room);
        let back = send.clone();
        let (reading, ended) = sync_channel(0);
        let pipe = Self {
            child,
            _tracked: tracked,
            _sandbox: sandbox,
            send,
            ended: Mutex::new(ended),
        };
        let mut stdin = stdin.ok_or(Failure::Broken("MCP stdin is missing"))?;
        let stdout = stdout.ok_or(Failure::Broken("MCP stdout is missing"))?;
        std::thread::Builder::new()
            .name("rig-mcp-input".into())
            .spawn(move || {
                for out in outbound {
                    match out {
                        Out::Frame(data) if stdin.write_all(&data).is_ok() => {}
                        Out::Frame(_) | Out::End => break,
                    }
                }
            })
            .map_err(|_private| Failure::Broken("cannot start the MCP writer"))?;
        std::thread::Builder::new()
            .name("rig-mcp-output".into())
            .spawn(move || {
                // Dropped with the thread, which closes `ended`.
                let _reading: SyncSender<()> = reading;
                read(stdout, &back);
            })
            .map_err(|_private| Failure::Broken("cannot start the MCP reader"))?;
        Ok(pipe)
    }

    pub(super) fn write(&self, frame: Vec<u8>) -> Result<(), Failure> {
        let not_reading = |_private| Failure::Broken("MCP server is not reading requests");
        self.send.try_send(Out::Frame(frame)).map_err(not_reading)
    }

    /// `frame` written once there is room for it, waited for until the child is gone ([`Pipe::cut`]).
    pub(super) fn hand(&self, frame: Vec<u8>) -> Result<(), Failure> {
        let gone = |_private| Failure::Broken("the process it was for is gone");
        self.send.send(Out::Frame(frame)).map_err(gone)
    }

    /// The child told to end at once: whoever waits to hand it something waits no more.
    pub(super) fn cut(&self) {
        shell::terminate(&self.child);
    }

    /// How the child ended, once its output did.
    pub(super) fn gone(&mut self) -> String {
        shell::exits_by(&self.child, Instant::now() + GRACE);
        match self.child.try_wait() {
            Ok(Some(status)) => status.to_string(),
            Ok(None) => "its output closed".into(),
            Err(why) => why.to_string(),
        }
    }

    /// MCP's stdio shutdown: the server's input closed, then SIGTERM to its group, each followed
    /// by a bounded wait for it to exit (its output closing, then its process gone); the pipe's
    /// drop kills it last.
    pub(super) fn end(&mut self) {
        // The input ends after what is queued. A writer that takes nothing more is stuck on a
        // server that reads nothing: the end of its input could never reach it, so SIGTERM
        // comes at once.
        let ended = match self.send.try_send(Out::End) {
            Ok(()) | Err(TrySendError::Disconnected(_)) => self.ends(GRACE),
            Err(TrySendError::Full(_)) => false,
        };
        if !ended {
            shell::terminate(&self.child);
            self.ends(GRACE);
        }
    }

    /// Whether the server exited within `grace`: its output closed, then its process gone.
    fn ends(&mut self, grace: Duration) -> bool {
        let deadline = Instant::now() + grace;
        let ended = self.ended.get_mut();
        let ended = ended.unwrap_or_else(std::sync::PoisonError::into_inner);
        ended.recv_timeout(grace) == Err(RecvTimeoutError::Disconnected)
            && shell::exits_by(&self.child, deadline)
    }
}

impl Drop for Pipe {
    /// Killed last, with all it started, however the pipe ends: after its shutdown, or a start
    /// that failed midway.
    fn drop(&mut self) {
        let _ = shell::kill(&mut self.child);
    }
}

#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;
