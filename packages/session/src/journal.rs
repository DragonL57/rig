//! A session's file, as JSON Lines: its header, then each task and each fact as it came, every
//! one appended (ARCHITECTURE.md K8). Its one writer holds the file's lock for as long as it
//! lives, and the operating system lets the lock go when the process ends, however it ends.

use std::borrow::Cow;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use contracts::history::{Event, HistoryError, Record, Session, Turn};
use serde::{Deserialize, Serialize};

use crate::{Named, held};

/// One line of a session's file: a task and a title borrowed as they are written, owned as they
/// are read.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Line<'a> {
    /// The first line: which session this is, and where it ran.
    Session {
        id: String,
        created: u64,
        workspace: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<String>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
    },
    /// A task that ended.
    Turn(Cow<'a, Turn>),
    /// The session's title, as it was made.
    Title { title: Cow<'a, str> },
    /// An append-only fact about the session, as it came.
    Event(Cow<'a, Event>),
}

/// Session `id` as its file's `header`, the first line, says it began: no task and no title yet.
/// Its id is the file's name, by which it is loaded.
pub(crate) fn begun(id: &str, header: &str) -> Result<Session, HistoryError> {
    let corrupt = |why: String| HistoryError::Corrupt {
        id: id.to_string(),
        why,
    };
    let first = serde_json::from_str(header).map_err(|error| corrupt(error.to_string()))?;
    let Line::Session {
        created,
        workspace,
        parent,
        name,
        ..
    } = first
    else {
        return Err(corrupt("its first line is not its header".into()));
    };
    Ok(Session {
        id: id.to_string(),
        created,
        updated: created,
        workspace,
        parent,
        name,
        ..Session::default()
    })
}

/// Session `id` read back from its file's `text`: the header first, then each line in order. A
/// line that does not read as one is left out: a crash cut it short, and what came after a session
/// went on ([`Journal::hold`]) follows it.
pub(crate) fn read(id: &str, text: &str) -> Result<Session, HistoryError> {
    let mut lines = text.lines();
    let mut session = begun(id, lines.next().unwrap_or_default())?;
    for line in lines.filter_map(|line| serde_json::from_str(line).ok()) {
        match line {
            // A header past the first line was never written by a writer: nothing to keep.
            Line::Session { .. } => {}
            Line::Turn(turn) => session.record(turn.into_owned()),
            Line::Title { title } => session.title = title.into_owned(),
            Line::Event(event) => session.record_event(event.into_owned()),
        }
    }
    Ok(session)
}

/// How a title's line begins, as [`Line`] is written: its tag first.
const TITLE: &[u8] = br#"{"type":"title""#;

/// Whether the session in `file` has a task, read no further than its first, which alone is
/// decoded.
pub(crate) fn tasked(file: impl BufRead) -> bool {
    let mut lines = file.split(b'\n').map_while(Result::ok);
    lines.any(|line| matches!(serde_json::from_slice(&line), Ok(Line::Turn(_))))
}

/// What names the session in `file`, read no further than its title, which is made once and with
/// its first task. One with no title is read to its end, and only its first task decoded.
pub(crate) fn named(file: &mut impl BufRead) -> io::Result<Named> {
    let mut named = Named::default();
    let mut line = Vec::new();
    while file.read_until(b'\n', &mut line)? > 0 {
        if named.goal.is_empty() || line.starts_with(TITLE) {
            match serde_json::from_slice(&line) {
                Ok(Line::Title { title }) if !title.is_empty() => {
                    named.title = title.into_owned();
                    break;
                }
                Ok(Line::Turn(turn)) if named.goal.is_empty() => {
                    named.goal = turn.into_owned().goal;
                }
                Ok(Line::Event(_)) => {}
                // The header, or a line a crash cut short.
                _ => {}
            }
        }
        line.clear();
    }
    Ok(named)
}

/// A held session's writer: its file open for appending, and locked.
pub(crate) struct Journal {
    file: File,
    path: PathBuf,
    /// The file was started by this writer, so a session it leaves with no task is removed:
    /// there is nothing in it to go on with.
    fresh: bool,
    /// A task was written.
    turned: AtomicBool,
}

impl Journal {
    /// The writer of `session`, at `path`: refused while another holds it, in this process or
    /// another. A new file starts with the header; one a crash cut short is given its line's end,
    /// so the next line is whole.
    pub(crate) fn hold(path: PathBuf, session: &Session) -> Result<Self, HistoryError> {
        let mut options = OpenOptions::new();
        let file = held::open(options.read(true).append(true).create(true), &path)
            .map_err(|error| written(&error))?
            .ok_or_else(|| HistoryError::Held(session.id.clone()))?;
        let length = file.metadata().map_err(|error| written(&error))?.len();
        let journal = Self {
            file,
            path,
            fresh: length == 0,
            turned: AtomicBool::new(false),
        };
        if journal.fresh {
            journal.append(&Line::Session {
                id: session.id.clone(),
                created: session.created,
                workspace: session.workspace.clone(),
                parent: session.parent.clone(),
                name: session.name.clone(),
            })?;
        } else {
            if held::last(&journal.file).map_err(|error| written(&error))? != b'\n' {
                (&journal.file)
                    .write_all(b"\n")
                    .map_err(|error| written(&error))?;
            }
        }
        Ok(journal)
    }

    /// `line` at the file's end, in one write.
    fn append(&self, line: &Line) -> Result<(), HistoryError> {
        let mut bytes =
            serde_json::to_vec(line).map_err(|error| HistoryError::Write(error.to_string()))?;
        bytes.push(b'\n');
        (&self.file)
            .write_all(&bytes)
            .map_err(|error| written(&error))
    }
}

impl Record for Journal {
    fn turn(&self, turn: &Turn) -> Result<(), HistoryError> {
        self.append(&Line::Turn(Cow::Borrowed(turn)))?;
        self.turned.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn title(&self, title: &str) -> Result<(), HistoryError> {
        self.append(&Line::Title {
            title: Cow::Borrowed(title),
        })
    }

    fn event(&self, event: &Event) -> Result<(), HistoryError> {
        self.append(&Line::Event(Cow::Borrowed(event)))
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        // Removed while still locked: no other writer can have it meanwhile.
        if self.fresh && !self.turned.load(Ordering::SeqCst) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn written(error: &io::Error) -> HistoryError {
    HistoryError::Write(error.to_string())
}

#[cfg(test)]
#[path = "journal_tests.rs"]
mod tests;
