//! The signals of macOS and Linux: their handler, which may do next to nothing, and the thread it
//! wakes to end the process.

use std::sync::atomic::{AtomicI32, Ordering};

use super::{NOTE, PROCESS, last};

/// The write end of the pipe that wakes the quitting thread, or -1 before [`install`].
static QUIT_FD: AtomicI32 = AtomicI32::new(-1);

/// Every command is killed first by a thread that can do what a signal handler cannot; this only
/// wakes it.
pub(super) fn quit_now() -> ! {
    let fd = QUIT_FD.load(Ordering::SeqCst);
    // SAFETY: write is async-signal-safe and reads one static byte.
    if fd >= 0 && unsafe { libc::write(fd, b"q".as_ptr().cast(), 1) } == 1 {
        loop {
            // SAFETY: pause only waits for a signal; the quitting thread ends the process.
            unsafe { libc::pause() };
        }
    }
    // SAFETY: _exit ends the process at once.
    unsafe { libc::_exit(crate::exit::INTERRUPTED) }
}

/// Start the thread that ends the process when [`quit_now`] wakes it. Without one (no pipe, no
/// thread) a quit is a plain `_exit`.
fn reaper() {
    let mut ends = [-1 as libc::c_int; 2];
    // SAFETY: pipe fills the two descriptors of `ends`, which lives here.
    if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
        return;
    }
    let [read, write] = ends;
    let thread = std::thread::Builder::new().name("rig-quit".into());
    let started = thread.spawn(move || {
        let mut byte = 0_u8;
        // SAFETY: read fills one byte of `byte`, which lives here; the descriptor is this thread's.
        while unsafe { libc::read(read, (&raw mut byte).cast(), 1) } < 0 {}
        last();
        // SAFETY: _exit ends the process at once.
        unsafe { libc::_exit(crate::exit::INTERRUPTED) }
    });
    if started.is_ok() {
        QUIT_FD.store(write, Ordering::SeqCst);
    }
}

/// Handle SIGINT, SIGTERM and SIGHUP (the terminal gone) for the rest of the process.
pub(super) fn install() {
    reaper();
    extern "C" fn on_signal(_: libc::c_int) {
        if PROCESS.stop() {
            quit_now();
        }
        // SAFETY: write is async-signal-safe, and NOTE outlives the call.
        unsafe { libc::write(2, NOTE.as_ptr().cast(), NOTE.len()) };
    }
    // SAFETY: a sigaction is integers, a mask and a handler's address: all zero is one, with
    // no handler, until it is set below.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    // SA_RESTART keeps a model request or a read in progress from failing half-way: the task
    // stops at its next turn instead.
    action.sa_flags = libc::SA_RESTART;
    // SAFETY: sigemptyset writes only the mask, which lives here.
    unsafe { libc::sigemptyset(&mut action.sa_mask) };
    // The action is fully initialized before it is installed, and the handler does only what a
    // signal handler may (atomics, write, pause, _exit).
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: as said above; the action outlives the call, which copies it.
        unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) };
    }
}
