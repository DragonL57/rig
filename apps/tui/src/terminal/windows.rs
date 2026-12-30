//! Windows' console: escape codes drawn once asked for, UTF-8 on the way out, its keys read as
//! records (a paste among them: `burst.rs`), and the events that say it is going.

use std::fs::{File, OpenOptions};
use std::io::{self, IsTerminal};
use std::os::windows::io::{AsHandle, AsRawHandle};
use std::os::windows::process::CommandExt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use crossterm::event::{Event, poll};
use windows_sys::Win32::Globalization::CP_UTF8;
use windows_sys::Win32::System::Console::{
    ENABLE_VIRTUAL_TERMINAL_PROCESSING, FOCUS_EVENT, FOCUS_EVENT_RECORD, GetConsoleMode,
    GetConsoleOutputCP, INPUT_RECORD, INPUT_RECORD_0, SetConsoleCtrlHandler, SetConsoleMode,
    SetConsoleOutputCP, WriteConsoleInputW,
};
use windows_sys::core::BOOL;

use super::{Input, burst};

/// The person's editor where they name none.
pub(super) const EDITOR: &str = "notepad";

/// Nothing is asked of the console: it tells Shift+Enter from Enter by itself, and marks around a
/// paste would arrive as keys, an Esc first.
/// Alternate screen and SGR mouse reporting with button motion, once VT output is enabled.
pub(crate) const ENTER: &str = "\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1006h";
pub(super) const LEAVE: &str = "\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?1049l\x1b[?25h";

/// A writer to `handle` that keeps nothing back.
pub(super) fn unbuffered(handle: impl AsHandle) -> io::Result<File> {
    Ok(handle.as_handle().try_clone_to_owned()?.into())
}

/// The console's mode, when `of` is one.
fn mode(of: &impl AsRawHandle) -> Option<u32> {
    let mut mode = 0;
    // SAFETY: the handle is open while it is borrowed; the call writes only `mode`.
    let read = unsafe { GetConsoleMode(of.as_raw_handle(), &raw mut mode) };
    (read != 0).then_some(mode)
}

/// Whether the terminal at `of` draws the escape codes written to it: a console once it is asked to
/// (one before Windows 10 cannot); a terminal that is no console (Git's own window) always does.
fn drawn(of: &impl AsRawHandle) -> bool {
    let Some(mode) = mode(of) else {
        return true;
    };
    let wanted = mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
    // SAFETY: the handle is a console's, open while it is borrowed; only its mode is set.
    mode == wanted || unsafe { SetConsoleMode(of.as_raw_handle(), wanted) } != 0
}

/// Whether the terminal of stdout and stderr draws the escape codes written to it.
pub(crate) fn draws() -> bool {
    static DRAWS: OnceLock<bool> = OnceLock::new();
    *DRAWS.get_or_init(|| drawn(&io::stdout()) && drawn(&io::stderr()))
}

/// The columns of the terminal stderr goes to.
pub(crate) fn stderr_width() -> Option<usize> {
    let shown = io::stderr().is_terminal() && mode(&io::stderr()).is_some();
    let size = shown.then(crossterm::terminal::size)?.ok()?;
    (size.0 > 0).then_some(usize::from(size.0))
}

/// The code page the console read what is written to it by, before the interface; 0 while it is as
/// it was.
static BEFORE: AtomicU32 = AtomicU32::new(0);

/// The console made ready for the interface, or why it cannot be drawn there.
pub(crate) fn prepare() -> io::Result<()> {
    let refused = |why: &str| Err(io::Error::new(io::ErrorKind::Unsupported, why));
    if mode(&io::stdin()).is_none() || mode(&io::stdout()).is_none() {
        return refused(
            "this window gives Windows programs no console: use Windows Terminal, or start it as \
             `winpty rig`",
        );
    }
    if !draws() {
        return refused("this console draws no escape codes: Windows 10 or newer is needed");
    }
    // SAFETY: it only reads the console's code page.
    BEFORE.store(unsafe { GetConsoleOutputCP() }, Ordering::SeqCst);
    // SAFETY: it only sets the console's code page, which `given_back` puts back.
    unsafe { SetConsoleOutputCP(CP_UTF8) };
    Ok(())
}

/// The console as it was before [`prepare`].
pub(super) fn given_back() {
    let page = BEFORE.swap(0, Ordering::SeqCst);
    if page != 0 {
        // SAFETY: as for setting it.
        unsafe { SetConsoleOutputCP(page) };
    }
}

/// How the process ends at once, given by the app.
static QUIT: OnceLock<fn() -> !> = OnceLock::new();

/// The console's events end the process with `quit` once the terminal is given back (until a
/// session runs: then `interrupt::install`'s handler, asked first, stops the task instead).
pub(crate) fn on_signals(quit: fn() -> !) {
    unsafe extern "system" fn given_back(_: u32) -> BOOL {
        super::restore();
        match QUIT.get() {
            Some(quit) => quit(),
            // Not reached: it is set before the handler is.
            None => 0,
        }
    }
    let _ = QUIT.set(quit);
    // SAFETY: the handler is a function of this program, and may run on any thread.
    unsafe { SetConsoleCtrlHandler(Some(given_back), 1) };
}

/// How long the next of many keys that come at once may take to be there.
const GAP: Duration = Duration::from_millis(10);
/// Events taken together at most.
const MOST: usize = 1 << 16;

/// The next event, waited for, with all that came with it: what a paste is.
pub(super) fn read() -> io::Result<Vec<Input>> {
    let mut came = vec![sized(crossterm::event::read()?)];
    let mut wait = Duration::ZERO;
    while came.len() < MOST && poll(wait)? {
        came.push(sized(crossterm::event::read()?));
        wait = GAP;
    }
    Ok(burst::inputs(came))
}

/// `event`, a new size the window's: the record holds the buffer's, which is longer.
fn sized(event: Event) -> Event {
    // The size is asked of the console for a resize alone: a paste is an event for each key.
    if matches!(event, Event::Resize(..))
        && let Ok((width, height)) = crossterm::terminal::size()
    {
        return Event::Resize(width, height);
    }
    event
}

/// Gets the reader out of its read: a record of the window's focus, which it passes over.
pub(super) fn wake_reader() {
    let Ok(console) = OpenOptions::new().read(true).write(true).open("CONIN$") else {
        return;
    };
    let record = INPUT_RECORD {
        EventType: u16::try_from(FOCUS_EVENT).unwrap_or(0),
        Event: INPUT_RECORD_0 {
            FocusEvent: FOCUS_EVENT_RECORD { bSetFocus: 1 },
        },
    };
    let mut written = 0;
    // SAFETY: one record, which lives through the call, as `written` does; the handle is open.
    unsafe {
        WriteConsoleInputW(
            console.as_raw_handle(),
            &raw const record,
            1,
            &raw mut written,
        )
    };
}

/// A console has no shell that would continue a stopped program: Ctrl+Z only draws again.
pub(super) fn stop() {}

/// The person's editor `command`, as their own command prompt reads it (`code --wait`), on the
/// file at `path`. The prompt looks for a bare name in the current directory before the `PATH`,
/// and that is the project: told not to, it never runs a `notepad.cmd` that lies there.
pub(super) fn editor(command: &str, path: &std::path::Path) -> std::process::Command {
    let mut editor = std::process::Command::new("cmd");
    editor
        .raw_arg(format!("/d /s /c \"{command} \"{}\"\"", path.display()))
        .env("NoDefaultCurrentDirectoryInExePath", "1");
    editor
}
