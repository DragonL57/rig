//! A command and all it starts on Windows: Git for Windows' bash (`git_bash`), in a job object of
//! its own (`job`), which ends everything in it. `unix.rs` offers the same for macOS and Linux.
//!
//! A command has no window and none of rig's console: a console of its own that nobody sees, so
//! Ctrl-C at the terminal reaches rig alone, and an editor that runs rig shows no window for each
//! command. What a command inherits is its standard streams alone, as std starts it.

mod job;

use std::io::{self, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, ExitStatus};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, WaitForSingleObject,
};

use super::git_bash;

/// The shell commands run with: Git for Windows' own.
pub const SHELL: &str = "bash -c";

/// The bash found, given `command` to run; an error that says what to install when there is none.
pub fn shell(command: &str) -> io::Result<Command> {
    let script = git_bash::script(command)?;
    let bash = found().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, git_bash::NONE))?;
    let mut shell = Command::new(bash);
    shell.arg("-c").arg(script);
    Ok(shell)
}

/// Git for Windows' bash, looked for at each command: one installed meanwhile is used at once.
fn found() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    // One that is not absolute (`.`, `bin`) is a folder of the project rig was started in.
    let dirs: Vec<PathBuf> = (std::env::split_paths(&path))
        .filter(|dir| dir.is_absolute())
        .collect();
    let under =
        |name: &str, rest: &str| std::env::var_os(name).map(|at| PathBuf::from(at).join(rest));
    let installed: Vec<PathBuf> = [
        under("ProgramFiles", "Git"),
        under("ProgramW6432", "Git"),
        under("LocalAppData", "Programs/Git"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let system = std::env::var_os("SystemRoot").map(PathBuf::from);
    git_bash::find(&dirs, &installed, system.as_deref(), &|at| at.is_file())
}

/// Nothing to set on the command itself: its tree is made as it starts ([`Tree::spawn`]).
pub(super) fn lead(_command: &mut Command) {}

/// What a started command and everything it starts is ended by: the job it is in.
#[derive(Debug, Clone)]
pub(super) struct Tree(Arc<job::Job>);

impl Tree {
    /// Start `command` in a job of its own. It starts suspended and runs once it is in the job, so
    /// nothing it starts is quick enough to be left out.
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let job = job::Job::new()?;
        let mut child = command
            .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
            .spawn()?;
        if let Err(error) = job.take(&child).and_then(|()| job::resume(child.id())) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Ok((child, Self(Arc::new(job))))
    }

    /// End all of it, waited for at most `wait`; whether all of it is known to be gone.
    pub(super) fn end(&self, wait: Duration) -> bool {
        self.0.end(wait)
    }

    /// Windows has no signal a program without a console hears: asking is ending.
    pub(super) fn ask(&self) {
        self.0.end(Duration::ZERO);
    }

    /// The command ended by itself: what it left running goes on, as it does elsewhere, also after
    /// rig ends.
    pub(super) fn let_go(tree: &Self) {
        tree.0.let_go();
    }
}

/// Whether `child` has exited.
pub(super) fn exited(child: &Child) -> bool {
    // SAFETY: the handle is the child's own, open while it is borrowed; the wait is of no time.
    unsafe { WaitForSingleObject(child.as_raw_handle(), 0) == WAIT_OBJECT_0 }
}

/// The code a command exited with; none when a signal ended it. Windows has no signal, but Git's own
/// programs have among themselves, and one ended so (`kill`, a crash) leaves the signal's number as
/// the high byte of a code no program exits with.
pub(super) fn code(status: ExitStatus) -> Option<i32> {
    status.code().filter(|_| signal(status) == 0)
}

/// The signal that ended a program of Git's; 0 when none did.
pub(super) fn signal(status: ExitStatus) -> i32 {
    match status.code() {
        Some(code) if code & 0xff == 0 && (1..=64).contains(&(code >> 8)) => code >> 8,
        Some(_) | None => 0,
    }
}

/// Writes `input` to `stdin`, until it is written or the command closes it. A write waits for as
/// long as something holds the other end; `query` ends the command's job once it is over, which
/// closes it.
pub(super) fn feed(mut stdin: ChildStdin, input: &[u8], _done: &AtomicBool) {
    let _ = stdin.write_all(input);
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
