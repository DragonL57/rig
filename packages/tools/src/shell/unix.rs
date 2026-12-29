//! A command and all it starts on macOS and Linux: a shell that leads a session of its own, ended
//! by the session's id (`sweep`), inheriting rig's standard streams only (`inherit`). `windows.rs`
//! offers the same for Windows; the rest of `shell/` calls whichever is built.

mod inherit;
mod sweep;

use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, ChildStdin, Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The shell commands run with, as a person would type it.
pub const SHELL: &str = "sh -c";

/// How long the input's writer waits for room in the pipe before it looks again whether the
/// command ended.
const ROOM_WAIT_MS: libc::c_int = 100;

/// `sh -c command` as the leader of a session of its own (so `kill` ends all it starts), inheriting
/// rig's standard streams only.
pub fn shell(command: &str) -> io::Result<Command> {
    let mut shell = Command::new("sh");
    shell.arg("-c").arg(command);
    lead(&mut shell);
    Ok(shell)
}

/// Make `shell` the leader of a session of its own when it starts, inheriting rig's standard
/// streams only. A sandbox's own hooks, added after, run after these.
pub(super) fn lead(shell: &mut Command) {
    // SAFETY: setsid takes nothing and only makes the forked child a session's leader.
    let lead = || match unsafe { libc::setsid() } {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    };
    // SAFETY: setsid is async-signal-safe, and nothing else runs between fork and exec. The new
    // session's process group has the shell's pid, which `kill` signals.
    unsafe { shell.pre_exec(lead) };
    inherit::streams_only(shell);
}

/// What a started command and everything it starts is ended by: its session, whose id is its
/// leader's pid, which stays taken while the leader is not reaped (see `sweep`).
#[derive(Debug, Clone)]
pub(super) struct Tree(libc::pid_t);

impl Tree {
    /// Start `command`, made by [`shell`] or [`super::led`], as the leader of its tree.
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let child = command.spawn()?;
        // A pid the system gave: it is a pid_t, which `id` widened.
        let leader = child.id().cast_signed();
        Ok((child, Self(leader)))
    }

    /// Kill all of it, for at most `wait`; whether all of it is known to be gone.
    pub(super) fn end(&self, wait: Duration) -> bool {
        sweep::end_session(self.0, wait)
    }

    /// The command ended by itself: what it left running goes on, as any session's processes do.
    pub(super) fn let_go(_tree: &Self) {}

    /// Ask the command and everything in its process group to end (SIGTERM).
    pub(super) fn ask(&self) {
        // SAFETY: kill only sends a signal; it touches nothing in this process.
        unsafe { libc::kill(-self.0, libc::SIGTERM) };
    }
}

/// Whether `child` has exited, without reaping it.
pub(super) fn exited(child: &Child) -> bool {
    // SAFETY: siginfo_t is a plain C struct, and all zeroes is a valid value of it.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let options = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    // SAFETY: waitid writes only into `info`, which outlives the call; WNOWAIT leaves the child
    // unreaped.
    let found = unsafe { libc::waitid(libc::P_PID, child.id(), &raw mut info, options) };
    // With WNOHANG and no exit yet, the call succeeds and leaves the zeroes as they were.
    found == 0 && info.si_signo != 0
}

/// The code a command exited with; none when a signal ended it.
pub(super) fn code(status: ExitStatus) -> Option<i32> {
    status.code()
}

/// The signal that ended a command with no exit code. A status `try_wait` gives is an exit or a
/// signal: it waits with neither `WUNTRACED` nor `WCONTINUED`, so the 0 stands in for a state it
/// cannot return.
pub(super) fn signal(status: ExitStatus) -> i32 {
    status.signal().unwrap_or_default()
}

/// Writes `input` to `stdin` until it is all written, the command closes it, or `done` says the
/// command ended. Its end of the pipe is made non-blocking, so a write never holds the thread
/// past the command's end, whatever the command left holding the pipe.
pub(super) fn feed(mut stdin: ChildStdin, input: &[u8], done: &AtomicBool) {
    let fd = stdin.as_raw_fd();
    // SAFETY: `fd` is open, owned by `stdin` for the whole call; reading its flags changes nothing.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    // SAFETY: as above; only our own end of the pipe is made non-blocking.
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        // Unlikely on a pipe; written as it is, the input could hold the thread forever.
        return;
    }
    let mut at = 0;
    while let Some(rest) = input.get(at..).filter(|rest| !rest.is_empty()) {
        match stdin.write(rest) {
            Ok(0) => return,
            Ok(written) => at += written,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if done.load(Ordering::SeqCst) {
                    return;
                }
                let mut room = libc::pollfd {
                    fd,
                    events: libc::POLLOUT,
                    revents: 0,
                };
                // SAFETY: one `pollfd` that lives through the call; a wait bounded by its timeout.
                unsafe { libc::poll(&raw mut room, 1, ROOM_WAIT_MS) };
            }
            // A command that ends without reading it all closes the pipe: that is its business.
            Err(_) => return,
        }
    }
}
