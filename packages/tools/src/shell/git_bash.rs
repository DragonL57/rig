//! The bash commands run with on Windows: where Git for Windows keeps it, and how a command
//! reaches it whole. The model writes a POSIX shell's commands, so they are given to one, or not
//! run at all: never to `cmd` or PowerShell, which would read them as something else.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

/// What the person is told when there is no bash.
pub(super) const NONE: &str = "rig runs commands with the bash of Git for Windows, and found none: \
install it (https://gitforwindows.org, or `winget install Git.Git`), then start rig again";

/// The longest command line Windows starts a program with, less room for the program's own path.
const LONGEST: usize = 32_000;

/// Git's bash: beside a `git` in one of `dirs` (the `PATH`), else where Git is `installed`, else
/// any other bash on the `PATH` but Windows' own (in `system`, or the store's stand-in for it): it
/// starts the Linux of WSL, another system with other programs and paths. `there` says whether a
/// file is.
pub(super) fn find(
    dirs: &[PathBuf],
    installed: &[PathBuf],
    system: Option<&Path>,
    there: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    // `bin/bash.exe` sets up the `PATH` of Git's own programs (`ls`, `sed`, `grep`), then starts
    // the shell. `git.exe` is in `cmd` or `bin`, or in `mingw64/bin` under the same folder.
    let bash = |root: &Path| Some(root.join("bin").join("bash.exe")).filter(|at| there(at));
    let beside = (dirs.iter())
        .filter(|dir| there(&dir.join("git.exe")))
        .find_map(|dir| dir.ancestors().skip(1).take(2).find_map(bash));
    let other = || {
        (dirs.iter())
            .filter(|dir| !wsl(dir, system))
            .map(|dir| dir.join("bash.exe"))
            .find(|at| there(at))
    };
    beside
        .or_else(|| installed.iter().find_map(|root| bash(root)))
        .or_else(other)
}

/// Whether a bash in `dir` would be WSL's.
fn wsl(dir: &Path, system: Option<&Path>) -> bool {
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    let store = dir
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("WindowsApps"));
    store || system.is_some_and(|system| Path::new(&lower(dir)).starts_with(lower(system)))
}

/// `command` as the one argument of `bash -c`, every character but the plainest written as its
/// bytes (`\x27`). Windows hands a program its command line as one text, which bash's runtime
/// splits by rules of its own (a doubled backslash becomes one, a `*` is matched against files): so
/// written, there is nothing in it to change.
pub(super) fn script(command: &str) -> io::Result<String> {
    let refused = |why: &str| Err(io::Error::new(io::ErrorKind::InvalidInput, why));
    if command.contains('\0') {
        return refused("the command has a NUL character in it");
    }
    let mut script = String::from("eval $'");
    for byte in command.bytes() {
        match byte {
            b'a'..=b'z'
            | b'A'..=b'Z'
            | b'0'..=b'9'
            | b' '
            | b'-'
            | b'_'
            | b'.'
            | b','
            | b'/'
            | b':'
            | b'='
            | b'+' => script.push(char::from(byte)),
            other => {
                let _ = write!(script, "\\x{other:02x}");
            }
        }
    }
    script.push('\'');
    if script.len() > LONGEST {
        return refused(
            "the command is too long for Windows to start: write it to a file and run the file",
        );
    }
    Ok(script)
}

#[cfg(test)]
#[path = "git_bash_tests.rs"]
mod tests;
