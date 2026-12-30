//! The terminal itself: its modes and the signals that give it back, the keys read from it, and
//! what has it for a while (the person's editor, a suspend); the farewell printed once it is the
//! person's again.

use std::io::{self, Write};
use std::sync::mpsc::Sender;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crossterm::event::{Event as Terminal, KeyEventKind};

use super::event::Input;

#[cfg(any(windows, test))]
mod burst;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

// What each system's terminal does its own way.
#[cfg(unix)]
use self::unix as os;
#[cfg(windows)]
use self::windows as os;
#[cfg(windows)]
pub(super) use os::prepare;
pub(super) use os::{ENTER, draws, on_signals, stderr_width};

/// Where frames are written: the terminal through a descriptor of its own, not std's stdout,
/// which is line-buffered: it writes a frame up to its last line break and keeps the rest (the
/// last row, the cursor's place, the update's end) for a second write at the flush. A frame is
/// one buffer (`Screen`), so it goes out in one write.
pub(super) fn out() -> Box<dyn Write> {
    if let Ok(own) = os::unbuffered(io::stdout()) {
        return Box::new(own);
    }
    Box::new(io::stdout())
}

/// The terminal as it was: cooked, the cursor shown, nothing more reported.
pub fn restore() {
    let _ = crossterm::terminal::disable_raw_mode();
    let mut out = io::stdout();
    let _ = (out.write_all(os::LEAVE.as_bytes())).and_then(|()| out.flush());
    #[cfg(windows)]
    os::given_back();
}

/// Who reads the terminal's keys: the reader thread, or for a while the person's editor.
static KEYS: Keys = Keys::new();

/// How long the editor waits for the reader to give way: it does at once, unless it reads no more.
const GIVE_WAY: Duration = Duration::from_secs(1);

/// The keys' turn, and the wake for whoever waits for it to change.
struct Keys {
    turn: Mutex<Turn>,
    changed: Condvar,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// The reader's: it waits on the terminal.
    Reader,
    /// The editor wants the terminal: the reader gives way once out of its read.
    Asked,
    /// The editor's: the reader waits until it is given back.
    Editor,
}

impl Keys {
    const fn new() -> Self {
        Self {
            turn: Mutex::new(Turn::Reader),
            changed: Condvar::new(),
        }
    }

    fn turn(&self) -> MutexGuard<'_, Turn> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The reader's, between two reads: while the editor wants the terminal or has it, nothing
    /// is read until it is given back.
    fn between(&self) {
        let mut turn = self.turn();
        if *turn == Turn::Asked {
            *turn = Turn::Editor;
            self.changed.notify_all();
        }
        let given = self.changed.wait_while(turn, |turn| *turn != Turn::Reader);
        drop(given.unwrap_or_else(PoisonError::into_inner));
    }

    /// The editor's: the terminal, once the reader gave way; `wake` gets it out of its read.
    fn take(&self, wake: impl FnOnce()) {
        *self.turn() = Turn::Asked;
        wake();
        let asked = self.turn();
        let given = (self.changed).wait_timeout_while(asked, GIVE_WAY, |t| *t == Turn::Asked);
        drop(given.unwrap_or_else(PoisonError::into_inner));
    }

    fn give_back(&self) {
        *self.turn() = Turn::Reader;
        self.changed.notify_all();
    }
}

/// The terminal's keys, pastes and sizes, read as they come, to `events`.
pub(super) fn read_keys(events: &Sender<Input>) {
    loop {
        KEYS.between();
        // The reader sleeps in the read until an event comes (R9); the editor's turn wakes it
        // (`os::wake_reader`).
        let Ok(read) = os::read() else {
            return;
        };
        for input in read {
            if events.send(input).is_err() {
                return;
            }
        }
    }
}

/// What the interface takes of an event: a key pressed, a mouse event, a paste, a new size.
fn input(event: Terminal) -> Option<Input> {
    match event {
        Terminal::Key(key) => (key.kind != KeyEventKind::Release).then_some(Input::Key(key)),
        Terminal::Mouse(mouse) => Some(Input::Mouse(mouse)),
        Terminal::Paste(text) => Some(Input::Paste(text)),
        Terminal::Resize(width, height) => Some(Input::Resize(width, height)),
        Terminal::FocusGained | Terminal::FocusLost => None,
    }
}

/// `during` with the terminal handed over: the reader reads no key meanwhile, the terminal is as
/// it was before rig took it, and the interface's modes are set again after, with the keys given
/// back. Its result.
fn handed_over<T>(during: impl FnOnce() -> T) -> T {
    KEYS.take(os::wake_reader);
    restore();
    let result = during();
    let _ = crossterm::terminal::enable_raw_mode();
    let mut out = io::stdout();
    let _ = out.write_all(ENTER.as_bytes()).and_then(|()| out.flush());
    KEYS.give_back();
    result
}

/// The terminal given back and the process stopped (Ctrl+Z), as vim and less do; it returns once
/// the shell continues it (`fg`), the terminal the interface's again.
pub(super) fn suspend() {
    handed_over(os::stop);
}

/// The composer's `text` written in `$VISUAL` or `$EDITOR` (else the system's), the terminal handed over
/// meanwhile; the text as saved, or as it was when the editor could not run.
#[expect(
    clippy::disallowed_methods,
    reason = "the person's own editor, with no deadline by design: it ends when they leave it"
)]
pub(super) fn editor(text: &str) -> String {
    let Ok(path) = draft(&std::env::temp_dir(), text) else {
        return text.to_string();
    };
    let ran = handed_over(|| {
        let command = std::env::var("VISUAL")
            .or_else(|_| std::env::var("EDITOR"))
            .unwrap_or_else(|_| os::EDITOR.into());
        os::editor(&command, &path).status()
    });
    let edited = ran
        .ok()
        .filter(|status| status.success())
        .and_then(|_| std::fs::read_to_string(&path).ok());
    let _ = std::fs::remove_file(&path);
    edited.unwrap_or_else(|| text.to_string())
}

/// The name of the editor's draft, at its `attempt`.
fn draft_name(attempt: u32) -> String {
    format!("rig-prompt-{}-{attempt}.md", std::process::id())
}

/// `text` in a draft file in `dir`, for the editor; its path. The file is made new (`O_EXCL`,
/// which follows no link) and 0600 (Windows' temporary directory is the person's own): in a shared `/tmp` a name the pid gives away may already be
/// taken, by a link to the person's own file; then the next name is tried.
fn draft(dir: &std::path::Path, text: &str) -> io::Result<std::path::PathBuf> {
    let mut taken = io::Error::from(io::ErrorKind::AlreadyExists);
    for attempt in 1..=8 {
        let path = dir.join(draft_name(attempt));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        match options.open(&path) {
            Ok(mut file) => return file.write_all(text.as_bytes()).map(|()| path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => taken = error,
            Err(error) => return Err(error),
        }
    }
    Err(taken)
}

/// `lines` printed under the history, dim, once the terminal is given back.
pub(super) fn say(lines: &[ratatui::text::Line<'static>]) {
    if lines.is_empty() {
        return;
    }
    let colour = super::style::colour_on(&io::stdout());
    let text = super::style::rows(lines, colour);
    let mut out = io::stdout();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod tests;
