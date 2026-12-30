//! The terminal of macOS and Linux: its modes, the signals that give it back or stop the process,
//! and crossterm's own reading of its keys, which a resize wakes.

use std::io;

use super::Input;

/// The person's editor where they name none.
pub(super) const EDITOR: &str = "vi";

/// Bracketed paste on, and keys reported so Shift+Enter differs from Enter where the terminal can.
/// Alternate screen, SGR mouse reporting with button motion (1006/1002/1000), bracketed paste
/// and kitty's keyboard protocol.
pub(crate) const ENTER: &str = "\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[>1u";
pub(super) const LEAVE: &str =
    "\x1b[<1u\x1b[?2004l\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?1049l\x1b[?25h";

/// A writer to `fd` that keeps nothing back.
pub(super) fn unbuffered(fd: impl std::os::fd::AsFd) -> io::Result<std::fs::File> {
    Ok(fd.as_fd().try_clone_to_owned()?.into())
}

/// Whether a terminal draws the escape codes written to it.
pub(crate) fn draws() -> bool {
    true
}

/// The columns of the terminal stderr goes to.
pub(crate) fn stderr_width() -> Option<usize> {
    // SAFETY: a winsize is four integers: all zero is one.
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    // SAFETY: TIOCGWINSZ only fills the struct, which outlives the call.
    let ok = unsafe { libc::ioctl(2, libc::TIOCGWINSZ, &mut size) } == 0;
    (ok && size.ws_col > 0).then_some(usize::from(size.ws_col))
}

/// The terminal's modes before the interface made it raw, for a signal handler to put back.
static SAVED: std::sync::OnceLock<libc::termios> = std::sync::OnceLock::new();

/// How the process ends at once, given by the app; called from the signal handler, so it must
/// be async-signal-safe.
static QUIT: std::sync::OnceLock<fn() -> !> = std::sync::OnceLock::new();

/// SIGTERM and SIGHUP end the process with `quit` once the terminal is given back: its modes as
/// they were, the cursor shown, nothing more reported (until a session runs: then
/// `interrupt::install` replaces them with stopping the task, and its quit gives the terminal
/// back through the binary). Called before the terminal is made raw, whose modes it keeps.
pub(crate) fn on_signals(quit: fn() -> !) {
    extern "C" fn given_back(_: libc::c_int) {
        if let Some(modes) = SAVED.get() {
            // SAFETY: tcsetattr is async-signal-safe and only reads `modes`, which is static.
            unsafe { libc::tcsetattr(0, libc::TCSANOW, modes) };
        }
        // SAFETY: write is async-signal-safe, and LEAVE is static.
        unsafe { libc::write(1, LEAVE.as_ptr().cast(), LEAVE.len()) };
        if let Some(quit) = QUIT.get() {
            quit();
        }
        // SAFETY: _exit is async-signal-safe. Not reached: `quit` is set before the handler is.
        unsafe { libc::_exit(1) };
    }
    let _ = QUIT.set(quit);
    // SAFETY: isatty only looks at the descriptor.
    if unsafe { libc::isatty(0) } == 1 {
        // SAFETY: a termios is integers and arrays of them: all zero is one, for tcgetattr to fill.
        let mut modes: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: tcgetattr writes only `modes`, which outlives the call.
        if unsafe { libc::tcgetattr(0, &mut modes) } == 0 {
            let _ = SAVED.set(modes);
        }
    }
    // SAFETY: a sigaction is integers, a mask and a handler's address: all zero is one, with no
    // handler, until it is set below.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = given_back as extern "C" fn(libc::c_int) as libc::sighandler_t;
    // SAFETY: sigemptyset writes only the mask, which lives here.
    unsafe { libc::sigemptyset(&mut action.sa_mask) };
    for signal in [libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the action is whole and outlives the call, which copies it; the handler does
        // only what a signal handler may (tcsetattr, write, kill, _exit).
        unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) };
    }
}

/// The next event, waited for.
pub(super) fn read() -> io::Result<Vec<Input>> {
    Ok(Vec::from_iter(super::input(crossterm::event::read()?)))
}

/// Gets the reader out of its read: crossterm's reader also wakes on SIGWINCH, and reads it as a
/// resize, of the size the terminal has (which changes nothing).
pub(super) fn wake_reader() {
    // SAFETY: raise only sends this thread a signal; SIGWINCH is crossterm's to handle, and
    // ignored where nothing handles it.
    unsafe { libc::raise(libc::SIGWINCH) };
}

/// Stop the process until the shell continues it: SIGTSTP is raised on this thread and stops every
/// thread of the process, the server's with it.
pub(super) fn stop() {
    // SAFETY: raise only sends this thread a signal; SIGTSTP is not handled here, so its default
    // action stops the process, and the call returns after SIGCONT.
    unsafe { libc::raise(libc::SIGTSTP) };
}

/// The person's editor `command`, as their shell reads it, on the file at `path`.
pub(super) fn editor(command: &str, path: &std::path::Path) -> std::process::Command {
    let mut editor = std::process::Command::new("sh");
    editor.arg("-c").arg(format!("{command} \"$0\"")).arg(path);
    editor
}
