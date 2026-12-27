//! The whole of an output the window left something out of, in a file the model can read the rest
//! from (`shelf`) instead of running the command again.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use super::render::Ends;
use crate::shelf::{self, MOST};

#[derive(Debug)]
pub(super) struct Spill {
    path: PathBuf,
    file: BufWriter<File>,
    written: u64,
    /// The most this file keeps ([`MOST`]; less in a test): past it, its last line says how much more
    /// there was.
    most: u64,
    /// Lines not written, from the first that did not fit on.
    left: usize,
    /// Whether it still takes what comes.
    taking: Taking,
    /// The last piece written did not end its line.
    mid_line: bool,
}

/// Whether a spill still takes what comes: once a piece is not written, nothing after it is, so
/// its lines stay numbered as the output's (the cut is read from it by number).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taking {
    Yes,
    /// A piece did not fit in [`Spill::most`].
    Full,
    /// A write failed: the file holds what came before.
    Broken,
}

impl Spill {
    /// A new spill under `root` (the temporary directory); none when no file can be made there.
    pub(super) fn open(root: &Path) -> Option<Self> {
        let (path, file) = shelf::made(root)?;
        Some(Self {
            path,
            file: BufWriter::new(file),
            written: 0,
            most: MOST,
            left: 0,
            taking: Taking::Yes,
            mid_line: false,
        })
    }

    /// Write `text`, and a line break when it `ends` its line.
    pub(super) fn write(&mut self, text: &str, ends: Ends) {
        let end: &[u8] = match ends {
            Ends::Line => b"\n",
            Ends::Later => b"",
        };
        let bytes = u64::try_from(text.len() + end.len()).unwrap_or(u64::MAX);
        if self.taking == Taking::Yes && self.written + bytes > self.most {
            self.taking = Taking::Full;
        }
        match self.taking {
            Taking::Yes => {}
            Taking::Full | Taking::Broken => {
                self.left += usize::from(ends == Ends::Line);
                return;
            }
        }
        self.written += bytes;
        self.mid_line = ends == Ends::Later;
        let wrote = self
            .file
            .write_all(text.as_bytes())
            .and_then(|()| self.file.write_all(end));
        if wrote.is_err() {
            self.taking = Taking::Broken;
        }
    }

    /// What was written, in the file now: for one read while the command still prints.
    pub(super) fn flush(&mut self) {
        if self.taking != Taking::Broken && self.file.flush().is_err() {
            self.taking = Taking::Broken;
        }
    }

    /// Where it is.
    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// Written to its end; where it is.
    pub(super) fn finish(&mut self) -> PathBuf {
        if self.left > 0 {
            // A line kept only in part is ended first: the note is a line of its own.
            let start = if self.mid_line { "\n" } else { "" };
            let lines = match self.left {
                1 => "1 more line was".to_string(),
                n => format!("{n} more lines were"),
            };
            let note = format!("{start}... {lines} not kept ...\n");
            let _ = self.file.write_all(note.as_bytes());
        }
        let _ = self.file.flush();
        self.path.clone()
    }
}

#[cfg(test)]
#[path = "spill_tests.rs"]
mod tests;
