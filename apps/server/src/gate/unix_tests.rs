use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

#[test]
fn a_waiting_question_ends_when_the_task_is_stopped_and_reads_what_was_typed() {
    use std::io::Write;
    let (reader, mut writer) = std::io::pipe().unwrap();
    let input = File::from(std::os::fd::OwnedFd::from(reader));
    assert!(!typed(&input, &|| true), "stopped: no wait");
    let polls = AtomicUsize::new(0);
    let stops_later = || polls.fetch_add(1, Ordering::SeqCst) + 1 > 2;
    assert!(!typed(&input, &stops_later), "nothing typed, then the stop");
    writer.write_all(b"y\n").unwrap();
    assert!(typed(&input, &|| false));
}

/// A stop at a real question, on `/dev/tty`, which macOS's `poll` cannot wait on. The test runs
/// itself again in a child whose controlling terminal is a new pseudo-terminal, as a person's
/// prompt is: there the stop must end the wait while nothing is typed.
mod terminal {
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::*;

    const CHILD: &str = "RIG_TEST_TERMINAL_CHILD";
    const NAME: &str =
        "gate::unix::tests::terminal::a_stop_ends_a_wait_on_the_controlling_terminal";

    #[expect(
        clippy::disallowed_methods,
        reason = "a test's copy of itself runs one test, which ends by itself"
    )]
    #[test]
    fn a_stop_ends_a_wait_on_the_controlling_terminal() {
        if std::env::var_os(CHILD).is_some() {
            let (input, _) = open().expect("the child has no /dev/tty");
            let begun = Instant::now();
            let stop = || begun.elapsed() > Duration::from_millis(300);
            assert!(
                !typed(&input, &stop),
                "nothing was typed, yet a line was read"
            );
            assert!(
                begun.elapsed() < Duration::from_secs(2),
                "the stop came late"
            );
            return;
        }
        let (mut master, mut slave) = (-1, -1);
        let none = std::ptr::null_mut();
        // SAFETY: openpty writes two descriptors; the name, settings and size may be null.
        let opened =
            unsafe { libc::openpty(&mut master, &mut slave, none, none.cast(), none.cast()) };
        assert_eq!(opened, 0, "{}", std::io::Error::last_os_error());
        // SAFETY: an open descriptor that nothing else owns.
        let _master = unsafe { OwnedFd::from_raw_fd(master) };
        // SAFETY: an open descriptor that nothing else owns.
        let slave = unsafe { OwnedFd::from_raw_fd(slave) };
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", NAME, "--test-threads=1"])
            .env(CHILD, "1")
            .stdin(Stdio::from(slave));
        // The child leads a new session, and the terminal on its stdin becomes its controlling
        // terminal, so /dev/tty opens it.
        let lead = || {
            // SAFETY: setsid takes nothing and only makes the child a session's leader.
            let led = unsafe { libc::setsid() } != -1;
            // SAFETY: TIOCSCTTY takes no argument; it only sets the session's terminal.
            if !led || unsafe { libc::ioctl(0, libc::TIOCSCTTY as _, 0) } == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        };
        // SAFETY: between fork and exec the closure only calls setsid and ioctl, which are
        // async-signal-safe.
        unsafe { child.pre_exec(lead) };
        let ran = child.output().unwrap();
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(ran.status.success(), "{said}");
        // A renamed test would run nothing and pass: the child must have run this one.
        assert!(
            said.contains("test result: ok. 1 passed;"),
            "the child did not run exactly this test: {said}"
        );
    }
}
