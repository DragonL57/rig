//! A program started with its words as they are: an MCP server by its command line, a plugin's
//! handler by [`led`].

use std::fs::File;
use std::io::{self, Read as _};
use std::path::Path;
use std::process::Command;

use super::os;
use crate::workspace::written;

/// `program` run with `args`, as the leader of a session of its own, so [`super::kill`] and a
/// [`super::fed`] deadline reach everything it starts: a plugin's handler (G6). No shell stands
/// between, but on Windows, which by itself starts neither a script by its first line nor a name
/// that is no `.exe` (`npx`): there Git's bash starts it, as it does an MCP server, and is gone.
pub fn led(program: &Path, args: &[String]) -> io::Result<Command> {
    if cfg!(windows) {
        let mut bash = os::shell(&launched(program, args))?;
        // A shell script is Git's own to start, so its words stay as they are, and it would inherit
        // this: the native programs it starts by its own folder (`/c/...`) would not find them.
        if !shell_script(program) {
            literal(&mut bash);
        }
        return Ok(bash);
    }
    let mut command = Command::new(program);
    os::lead(command.args(args));
    Ok(command)
}

/// The shell's line that becomes `program`, each word one literal argument.
fn launched(program: &Path, args: &[String]) -> String {
    format!("exec {}", argv(&written(program), args))
}

/// Whether the file `program` is a script of a shell's, by its first line. A bare name is not looked
/// for: here it would be read from rig's own folder, another file than the `PATH`'s.
fn shell_script(program: &Path) -> bool {
    if !program.is_absolute() {
        return false;
    }
    let mut start = vec![];
    let read = File::open(program).and_then(|file| file.take(256).read_to_end(&mut start));
    let start = String::from_utf8_lossy(&start);
    let line = start
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("#!"));
    read.is_ok()
        && line.is_some_and(|line| (line.split([' ', '\t', '/'])).any(|word| word.ends_with("sh")))
}

/// The shell only launches: Git's bash would rewrite an argument that reads as a path of its own
/// (`cmd /c npx` as `cmd C:/ npx`).
pub(crate) fn literal(command: &mut Command) {
    if cfg!(windows) {
        command
            .env("MSYS_NO_PATHCONV", "1")
            .env("MSYS2_ARG_CONV_EXCL", "*");
    }
}

/// A command line a shell reads back as these words, each one literal argument.
pub(crate) fn argv(command: &str, args: &[String]) -> String {
    let words = std::iter::once(command).chain(args.iter().map(String::as_str));
    words
        .map(|word| {
            if !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/-._@:".contains(&b))
            {
                word.to_owned()
            } else {
                format!("'{}'", word.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
