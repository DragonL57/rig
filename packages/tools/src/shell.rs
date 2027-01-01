//! The shell tool: [`BashTool`] (`bash`) runs a command in the workspace, after asking the gate,
//! and reports its exit code and output; a command the gate confines runs in the system's sandbox
//! ([`Scope`]). What the app runs itself starts the same way: a monitor's command ([`permit`],
//! [`scoped`], [`spawn`], [`kill`]), a short query ([`query()`]); every command still running is
//! listed from its start, for [`kill_all`] when the process must quit at once.

mod background;
mod bash;
mod ending;
mod git;
#[cfg(any(windows, test))]
mod git_bash;
mod launch;
mod leaders;
mod output;
mod process;
mod query;
mod running;
mod sandbox;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

// What a system does its own way: the shell, and a command ended with all it started.
#[cfg(unix)]
use self::unix as os;
#[cfg(windows)]
use self::windows as os;

pub use background::{Adopted, Background};
pub use bash::{BashTool, Confirmations, exit_code};
pub(crate) use bash::{Undone, whole};
pub(crate) use ending::{exits_by, terminate};
pub use git::configured;
pub use launch::led;
pub(crate) use launch::{argv, literal};
pub use leaders::{Tracked, kill_all, spawn};
pub use os::{SHELL, shell};
pub(crate) use output::{Output, Span};
pub(crate) use process::scoped_writing;
pub use process::{Quiet, kill, scoped};
pub use query::{Unanswered, fed, heard, query};
pub use running::{Running, Watch};
pub use sandbox::{Held, Scope, available as confines, limits, permit};
