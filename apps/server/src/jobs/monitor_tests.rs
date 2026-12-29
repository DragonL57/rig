use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::*;
use tools::shell::Scope;

/// A workspace with the process's environment.
fn here() -> Workspace {
    Workspace::new(std::env::temp_dir()).unwrap()
}

/// What a wait of `command` checked every `every`, for `seconds` at most, came to: its end, and
/// each check as `seen` was given it.
fn wait_for(
    (command, scope): (&str, Scope),
    (workspace, hidden): (&Workspace, &[String]),
    (every, seconds): (Duration, u64),
    stopped: &dyn Fn() -> bool,
) -> (Waited, Vec<Check>) {
    let seen = Mutex::new(vec![]);
    let watch = Watch {
        command,
        scope,
        workspace,
        hidden,
        every,
        deadline: Instant::now() + Duration::from_secs(seconds),
    };
    let waited = wait(&watch, stopped, &|count, check| {
        let mut seen = seen.lock().unwrap();
        assert_eq!(count, seen.len() + 1, "each check counted once");
        seen.push(check.clone());
    });
    (waited, seen.into_inner().unwrap())
}

/// An interval no check here comes near. A check may run for its interval and no longer, and what
/// it printed is told once its output closed and it exited: a test of one check waits for that,
/// with this as its bound only, so a loaded machine's slow start is never a check cut short.
const UNHURRIED: Duration = Duration::from_secs(30);

/// One check of `command`, unhurried, for `seconds` at most.
fn quick(command: &str, seconds: u64, stopped: &dyn Fn() -> bool) -> (Waited, Vec<Check>) {
    wait_for(
        (command, Scope::Open),
        (&here(), &[]),
        (UNHURRIED, seconds),
        stopped,
    )
}

/// What the last check printed.
fn printed(waited: &Waited) -> &str {
    waited
        .last
        .as_ref()
        .map_or("", |check| check.output.as_str())
}

#[test]
fn a_check_runs_again_until_it_exits_0_and_the_wait_ends_once_with_what_it_printed() {
    let scratch = crate::testing::Scratch::new();
    let workspace = Workspace::new(scratch.path()).unwrap();
    let ready = scratch.path().join("ready");
    let command = "if [ -e ready ]; then echo up; else echo 'not yet' >&2; exit 1; fi";
    let watch = Watch {
        command,
        scope: Scope::Open,
        workspace: &workspace,
        hidden: &[],
        // Each check may take a second: a slow start on a loaded machine is not cut short.
        every: Duration::from_secs(1),
        deadline: Instant::now() + Duration::from_secs(10),
    };
    // The condition holds once the second check ran.
    let waited = wait(&watch, &|| false, &|count, _| {
        if count == 2 {
            std::fs::write(&ready, "").unwrap();
        }
    });
    assert_eq!(waited.ended, Ended::Met);
    assert_eq!(waited.checks, 3);
    let last = waited.last.unwrap();
    assert_eq!(
        (last.how.as_str(), last.output.as_str()),
        ("Exit code: 0", "up")
    );
}

#[test]
fn a_check_that_fails_is_told_with_its_exit_and_its_errors() {
    let command = ("echo 'connection refused' >&2; exit 7", Scope::Open);
    // Two checks of a second each, so that neither is cut short by a slow start.
    let every = (Duration::from_secs(1), 2);
    let (waited, seen) = wait_for(command, (&here(), &[]), every, &|| false);
    assert_eq!(waited.ended, Ended::TimedOut);
    assert!(
        seen.len() >= 2,
        "it ran again until its time was up: {seen:?}"
    );
    let last = waited.last.unwrap();
    assert_eq!(
        (last.how.as_str(), last.output.as_str()),
        ("Exit code: 7", "connection refused")
    );
}

#[test]
fn a_check_that_cannot_run_ends_the_wait_at_once() {
    let begun = Instant::now();
    let (waited, seen) = quick("no-such-program-rig", 30, &|| false);
    assert_eq!(waited.ended, Ended::Unrunnable);
    assert_eq!(seen.len(), 1);
    assert!(
        printed(&waited).contains("not found"),
        "{}",
        printed(&waited)
    );
    assert!(begun.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_stop_ends_the_wait_between_checks_and_during_one() {
    for command in ["exit 1", "sleep 30 & sleep 30"] {
        let begun = Instant::now();
        let stopped = || begun.elapsed() > Duration::from_millis(300);
        let every = Duration::from_secs(20);
        let (waited, _) = wait_for(
            (command, Scope::Open),
            (&here(), &[]),
            (every, 60),
            &stopped,
        );
        assert_eq!(waited.ended, Ended::Stopped, "{command}");
        assert!(begun.elapsed() < Duration::from_secs(5), "{command}");
    }
}

#[cfg(unix)]
#[test]
fn a_check_longer_than_its_interval_is_killed_there_with_what_it_started() {
    let scratch = crate::testing::Scratch::new();
    let pid = scratch.path().join("pid");
    let command = format!("sleep 30 & echo $! > {}; wait", pid.display());
    let every = Duration::from_millis(300);
    let (waited, seen) = wait_for((&command, Scope::Open), (&here(), &[]), (every, 1), &|| {
        false
    });
    assert_eq!(waited.ended, Ended::TimedOut);
    assert!(seen[0].how.starts_with("Timed out after"), "{:?}", seen[0]);
    let pid: i32 = std::fs::read_to_string(&pid)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(gone(pid), "what the check started outlived it");
}

/// Whether `pid` is gone within two seconds: a killed orphan stays a zombie, which signal 0 still
/// finds, until init reaps it, and on macOS that can come after the monitor has returned.
#[cfg(unix)]
#[expect(
    clippy::disallowed_methods,
    reason = "a test looks again until it is so, for a bounded time: there is no event to wait on"
)]
fn gone(pid: i32) -> bool {
    let deadline = Instant::now() + Duration::from_secs(2);
    // SAFETY: signal 0 only asks whether the process exists.
    while unsafe { libc::kill(pid, 0) } == 0 {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

#[test]
fn the_apps_secrets_are_not_in_its_environment() {
    // A variable this process already has stands for a secret, so no test changes the
    // environment that the others share.
    let (name, _) = std::env::vars()
        .find(|(name, _)| {
            name != "PATH"
                && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        .expect("the test process has an environment variable");
    let command = format!("echo \"[${{{name}+set}}]\"");
    let every = (UNHURRIED, 30);
    let (shown, _) = wait_for((&command, Scope::Open), (&here(), &[]), every, &|| false);
    assert_eq!(
        printed(&shown),
        "[set]",
        "{name} is passed on unless hidden"
    );
    let hiding = std::slice::from_ref(&name);
    let (hidden, _) = wait_for((&command, Scope::Open), (&here(), hiding), every, &|| false);
    assert_eq!(printed(&hidden), "[]", "{name} was hidden");
}

#[test]
fn a_monitor_runs_with_the_environment_it_is_given() {
    let vars = [
        (
            "PATH".to_string(),
            std::env::var("PATH").unwrap_or_default(),
        ),
        ("RIG_GIVEN".to_string(), "given".to_string()),
    ];
    let given = here().with_env(vars.to_vec());
    let command = r#"echo "$RIG_GIVEN ${CARGO-none}""#;
    let every = (UNHURRIED, 30);
    let (waited, _) = wait_for((command, Scope::Open), (&given, &[]), every, &|| false);
    assert_eq!(printed(&waited), "given none");
}

/// A confined monitor writes its `$TMPDIR`, as the mode's context tells the model, whatever
/// `TMPDIR` its environment has: the sandbox lets it write only its scratch directory there.
#[cfg(target_os = "macos")]
#[test]
fn a_confined_monitor_has_a_scratch_tmpdir_of_its_own() {
    let vars = [
        (
            "PATH".to_string(),
            std::env::var("PATH").unwrap_or_default(),
        ),
        ("TMPDIR".to_string(), "/nowhere".to_string()),
    ];
    let given = here().with_env(vars.to_vec());
    let command = r#"echo kept > "$TMPDIR/x" && cat "$TMPDIR/x""#;
    for scope in [Scope::Workspace, Scope::ReadOnly] {
        let every = (UNHURRIED, 30);
        let (waited, _) = wait_for((command, scope), (&given, &[]), every, &|| false);
        assert_eq!(printed(&waited), "kept", "{scope:?}");
        assert_eq!(waited.ended, Ended::Met, "{scope:?}");
    }
}

/// A descriptor this process has open without close-on-exec when a check starts (one another
/// thread is making, before it marks it close-on-exec) never reaches it.
#[cfg(unix)]
#[test]
fn a_check_inherits_only_its_output() {
    use std::os::fd::FromRawFd;
    // SAFETY: F_DUPFD makes a new descriptor for stderr, at 200 or above, without close-on-exec.
    let fd = unsafe { libc::fcntl(2, libc::F_DUPFD, 200) };
    assert!(fd >= 200, "{}", std::io::Error::last_os_error());
    // SAFETY: fcntl just made it, and nothing else owns it.
    let _stray = unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) };
    let probe = format!("[ -e /dev/fd/{fd} ] && echo inherited || echo closed");
    let (waited, _) = quick(&probe, 10, &|| false);
    assert_eq!(printed(&waited), "closed");
}

#[test]
fn a_check_that_closes_its_output_still_ends_at_its_limit_and_its_stop() {
    let begun = Instant::now();
    let every = Duration::from_millis(300);
    let quiet = ("exec >/dev/null 2>&1; sleep 30", Scope::Open);
    let (waited, _) = wait_for(quiet, (&here(), &[]), (every, 1), &|| false);
    assert_eq!(waited.ended, Ended::TimedOut);
    assert!(begun.elapsed() < Duration::from_secs(5));
    let begun = Instant::now();
    let stopped = || begun.elapsed() > Duration::from_millis(300);
    let every = Duration::from_secs(20);
    let (waited, _) = wait_for(quiet, (&here(), &[]), (every, 30), &stopped);
    assert_eq!(waited.ended, Ended::Stopped);
    assert!(begun.elapsed() < Duration::from_secs(5));
}

/// A check that has exited, seen only once its limit has passed, is told with all it printed:
/// the loop holds here (`stopped` is asked first in each turn) until the check wrote its lines and
/// its mark, then for an interval more, so its lines are all waiting when its exit is seen.
#[test]
fn a_check_seen_ended_after_its_limit_is_told_with_all_it_printed() {
    let scratch = crate::testing::Scratch::new();
    let workspace = Workspace::new(scratch.path()).unwrap();
    let mark = scratch.path().join("printed");
    let watch = Watch {
        command: "printf '1\\n2\\n3\\n'; : > printed",
        scope: Scope::Open,
        workspace: &workspace,
        hidden: &[],
        every: Duration::from_millis(300),
        deadline: Instant::now() + Duration::from_secs(10),
    };
    let held = std::sync::Once::new();
    let stopped = || {
        held.call_once(|| {
            assert!(written(&mark), "the check never wrote its mark");
            // The limit runs from just before this first turn: an interval from now is past it.
            past(Instant::now() + watch.every);
        });
        false
    };
    let Ran::Done(check, code) = run(&watch, &stopped) else {
        panic!("the check did not run to its end");
    };
    assert_eq!(
        (code, check.output.as_str()),
        (Some(0), "1\n2\n3"),
        "{}",
        check.how
    );
}

/// Whether `file` exists within ten seconds.
#[expect(
    clippy::disallowed_methods,
    reason = "a test looks again until it is so, for a bounded time: there is no event to wait on"
)]
fn written(file: &std::path::Path) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !file.exists() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// Wait until `at` has passed.
#[expect(
    clippy::disallowed_methods,
    reason = "a test holds the monitor's loop past its check's limit"
)]
fn past(at: Instant) {
    std::thread::sleep(at.saturating_duration_since(Instant::now()));
}

#[test]
fn a_byte_that_is_not_utf_8_does_not_end_what_a_check_is_read_for() {
    // The bug: the first line of another encoding ended the reading, and with it the pipe.
    let command = "printf 'caf\\351 open\\r\\n'; echo ready; printf 'the end'";
    let (waited, _) = quick(command, 10, &|| false);
    assert_eq!(printed(&waited), "caf\u{fffd} open\nready\nthe end");
    assert_eq!(waited.ended, Ended::Met);
}
