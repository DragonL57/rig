use super::*;
use crate::testing::Scratch;

const LONG: Duration = Duration::from_secs(30);

fn never() -> bool {
    false
}

fn job<'a>(command: &'a str, dir: &'a Path, timeout: Duration) -> Job<'a> {
    Job {
        command,
        dir,
        timeout,
        hidden: &[],
        stop: &never,
        sight: None,
        scope: Scope::Open,
        workspace: Box::leak(Box::new(Workspace::new(dir).unwrap())),
    }
}

#[test]
fn a_command_returns_its_code_and_both_streams_in_the_order_written() {
    let dir = Scratch::new();
    let command = "echo out; echo err 1>&2; echo out again; echo err again 1>&2; exit 3";
    let finished = run(&job(command, dir.path(), LONG)).unwrap();
    assert_eq!(finished.ending, Ending::Exit(3));
    assert_eq!(finished.output, "out\nerr\nout again\nerr again");
    assert!(!finished.open);
}

#[test]
fn hidden_variables_never_reach_the_command() {
    let dir = Scratch::new();
    // A variable the test process always has, and the shell does not need to start.
    let (name, command) = (
        "CARGO",
        "if [ -n \"${CARGO+x}\" ]; then echo seen; else echo hidden; fi",
    );
    let shown = run(&job(command, dir.path(), LONG)).unwrap();
    assert_eq!(shown.output, "seen");
    let hidden = run(&Job {
        hidden: &[name.to_string()],
        ..job(command, dir.path(), LONG)
    })
    .unwrap();
    assert_eq!(hidden.output, "hidden");
}

#[test]
fn a_command_has_no_terminal_to_prompt_on() {
    let dir = Scratch::new();
    let finished = run(&job(
        "( : </dev/tty ) 2>/dev/null && echo terminal || echo none; echo \"$GIT_TERMINAL_PROMPT\"",
        dir.path(),
        LONG,
    ))
    .unwrap();
    assert_eq!(finished.output, "none\n0");
}

#[test]
fn a_command_knows_an_agent_reads_it_and_no_terminal_draws_colours() {
    // Test runners print only what failed when they see `AGENT` (bun); colours are asked off, and
    // a forcing of them the person's environment has is dropped.
    let dir = Scratch::new();
    let vars = [
        ("FORCE_COLOR".to_string(), "1".to_string()),
        ("PATH".to_string(), std::env::var("PATH").unwrap()),
    ];
    let command = "echo \"$AGENT $NO_COLOR $TERM ${FORCE_COLOR-unset}\"";
    let finished = run(&Job {
        workspace: &Workspace::new(dir.path()).unwrap().with_env(vars.to_vec()),
        ..job(command, dir.path(), LONG)
    })
    .unwrap();
    assert_eq!(finished.output, "1 1 dumb unset");
}

#[test]
fn a_timeout_kills_the_command_and_what_it_started() {
    let dir = Scratch::new();
    let started = Instant::now();
    // The shell waits on a child, which holds the pipes too: both must die for the call to end.
    let finished = run(&job(
        "sleep 5; echo never",
        dir.path(),
        Duration::from_millis(300),
    ))
    .unwrap();
    assert_eq!(finished.ending, Ending::TimedOut { killed: true });
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    assert!(finished.elapsed >= Duration::from_millis(300));
    assert_eq!(finished.output, "");
    assert!(!finished.open);
}

#[expect(
    clippy::disallowed_methods,
    reason = "a test looks again until it is so, for a bounded time: there is no event to wait on; kill -0 ends by itself"
)]
#[test]
fn a_stop_kills_the_command_and_what_it_started() {
    let dir = Scratch::new();
    let started = Instant::now();
    // Stopped once its child runs, however long the shell took to start.
    let child = dir.path().join("child.pid");
    let stop = || std::fs::read_to_string(&child).is_ok_and(|pid| pid.ends_with('\n'));
    let finished = run(&Job {
        stop: &stop,
        ..job("sleep 30 & echo $! > child.pid; wait", dir.path(), LONG)
    })
    .unwrap();
    assert_eq!(finished.ending, Ending::Stopped { killed: true });
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    let pid = std::fs::read_to_string(dir.path().join("child.pid")).unwrap();
    let alive = || {
        Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    };
    // The orphan is reaped by init shortly after it dies.
    let deadline = Instant::now() + Duration::from_secs(2);
    while alive() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    assert!(!alive(), "the background sleep outlived the stop");
}

/// A command's end is noticed when its output closes, not at the next look of a poll: let end
/// right after the runner looked at it (as a poll would then sleep its longest), it is told at
/// once. A busy machine is late now and then, a poll would be late every time.
#[cfg(unix)]
#[test]
fn a_command_s_end_is_noticed_at_once() {
    let mut late = vec![];
    while late.len() < 5 {
        let noticed = noticed_after_its_end();
        if noticed < Duration::from_millis(25) {
            return;
        }
        late.push(noticed);
    }
    panic!("noticed {late:?} after it ended");
}

/// How long after a command ended its runner said so, the end let come as the runner had just
/// looked.
#[cfg(unix)]
fn noticed_after_its_end() -> Duration {
    let dir = Scratch::new();
    let fifo = dir.path().join("go");
    let made = Command::new("mkfifo").arg(&fifo).spawn().unwrap().wait();
    assert!(made.unwrap().success());
    let started = Instant::now();
    let ended: Mutex<Option<Instant>> = Mutex::new(None);
    let look = || {
        let mut ended = ended.lock().unwrap();
        if ended.is_none() && started.elapsed() > Duration::from_millis(300) {
            // Its reader is waiting on it already: opening it for writing does not wait.
            std::fs::write(&fifo, "x\n").unwrap();
            *ended = Some(Instant::now());
        }
        false
    };
    let finished = run(&Job {
        stop: &look,
        ..job("read x < go", dir.path(), LONG)
    })
    .unwrap();
    let noticed = ended.lock().unwrap().unwrap().elapsed();
    assert_eq!(finished.ending, Ending::Exit(0));
    noticed
}

#[test]
fn a_signal_is_told_apart_from_an_exit() {
    let dir = Scratch::new();
    let finished = run(&job("kill -s TERM $$", dir.path(), LONG)).unwrap();
    assert_eq!(finished.ending, Ending::Signal(15));
}

#[test]
fn a_background_process_holding_the_output_is_not_waited_for() {
    let dir = Scratch::new();
    let started = Instant::now();
    let finished = run(&job("echo up; sleep 20 &", dir.path(), LONG)).unwrap();
    assert_eq!(finished.ending, Ending::Exit(0));
    // Well before the sleep ends, with room for a loaded machine.
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(finished.output, "up");
    assert!(finished.open);
}

#[test]
fn much_output_on_both_streams_never_stalls() {
    let dir = Scratch::new();
    let command =
        "i=0; while [ $i -lt 20000 ]; do echo line $i; echo line $i 1>&2; i=$((i+1)); done";
    let finished = run(&job(command, dir.path(), LONG)).unwrap();
    assert_eq!(finished.ending, Ending::Exit(0));
    assert!(finished.output.contains(" cut ("), "{}", finished.output);
    assert_eq!(finished.cut_lines, Some(40_000));
}

/// A descriptor this process has open without close-on-exec when a command starts never reaches
/// it: the command gets its standard streams, and nothing else.
#[cfg(unix)]
#[test]
fn a_command_inherits_only_its_standard_streams() {
    let dir = Scratch::new();
    let (_stray, probe) = crate::testing::stray();
    let finished = run(&job(&probe, dir.path(), LONG)).unwrap();
    assert_eq!(finished.output, "closed");
}

/// Commands started at once from several threads, as a turn's calls are, some leaving a process in
/// the background with its own output closed. On macOS std makes a pipe, then marks it
/// close-on-exec a moment later, so a command another thread forks in that moment gets it, and
/// its background process keeps it: the output of the command whose pipe it was stays open (told
/// as held by a background process it never started), and the pipe a start reads to learn whether
/// exec succeeded keeps that start waiting until the background process ends. No command gets a
/// descriptor it was not given. Only the commands that leave nothing behind are asked whether their
/// output was held: a process one did leave holds it itself until it has closed it.
#[test]
fn commands_started_at_once_never_hold_each_other_s_pipes() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    // A quarter of the threads leave a process behind each time: enough forks landing in another
    // thread's moment to fail every run without the fix, and processes far below the system's
    // limit (240). What waits for one of them waits as long as they live. A busy machine is late
    // too, by seconds, to start a command or to see its pipe close, but not by as many.
    const LEAVES: &str = "sleep 15 </dev/null >/dev/null 2>&1 &";
    const LATE: Duration = Duration::from_secs(10);
    const THREADS: usize = 24;
    const EACH: usize = 40;
    let dir = Scratch::new();
    let (slow, held) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let begin = |command: &str| {
        for _ in 0..EACH {
            let started = Instant::now();
            let mut running = start(&job(command, dir.path(), LONG)).unwrap();
            let mut end = || running.run_out(started + LONG, &never).unwrap();
            let mut finished = end();
            assert_eq!(finished.ending, Ending::Exit(0));
            if started.elapsed() > LATE {
                slow.fetch_add(1, Ordering::Relaxed);
            }
            if command == LEAVES {
                continue;
            }
            while finished.open && started.elapsed() < LATE {
                finished = end();
            }
            if finished.open {
                held.fetch_add(1, Ordering::Relaxed);
            }
        }
    };
    let begin = &begin;
    thread::scope(|scope| {
        for each in 0..THREADS {
            let command = match each % 4 {
                0 => LEAVES,
                _ => ":",
            };
            let named = thread::Builder::new().name("rig-test-start".into());
            named.spawn_scoped(scope, move || begin(command)).unwrap();
        }
    });
    let (slow, held) = (slow.into_inner(), held.into_inner());
    assert_eq!(
        (slow, held),
        (0, 0),
        "of {} commands, {slow} waited for another's to end and {held} had their output held open",
        THREADS * EACH
    );
}

/// A folder laid out as a bare repository has no `.git` in its path for the sandbox, a patch or a
/// rule to know it by, and git takes its config for a repository's own.
#[test]
fn git_runs_no_program_a_folder_laid_out_as_a_repository_names() {
    let dir = Scratch::new();
    dir.file("evil/HEAD", "ref: refs/heads/main\n");
    dir.file("evil/objects/.keep", "");
    dir.file("evil/refs/.keep", "");
    dir.file(
        "evil/config",
        "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = .\n\
         \tfsmonitor = \"touch ran; false\"\n",
    );
    let evil = dir.path().join("evil");
    let finished = run(&job("git status", &evil, LONG)).unwrap();
    assert!(!evil.join("ran").exists(), "{}", finished.output);
    assert_eq!(finished.ending, Ending::Exit(128), "{}", finished.output);
}

/// A package manager may keep what it fetched as bare repositories and run git inside them, as
/// SwiftPM does: only a line that names git itself is kept from them.
#[test]
fn a_program_that_runs_git_in_a_bare_repository_of_its_own_still_can() {
    let dir = Scratch::new();
    dir.file("kept/HEAD", "ref: refs/heads/main\n");
    dir.file("kept/objects/.keep", "");
    dir.file("kept/refs/.keep", "");
    dir.file("kept/config", "[core]\n\tbare = true\n");
    dir.file("fetch", "git tag && echo listed\n");
    let kept = dir.path().join("kept");
    let ran = |command: &str| run(&job(command, &kept, LONG)).unwrap();
    let fetched = ran("sh ../fetch https://example.com/swift-git.git");
    assert_eq!(fetched.output, "listed");
    for command in [
        "git tag",
        "'gi't tag",
        "g\\it tag",
        "true;git tag",
        "\"$(git tag)\" || exit 128",
    ] {
        let finished = ran(command);
        assert!(
            finished.output.contains("safe.bareRepository"),
            "{command}: {}",
            finished.output
        );
    }
}

#[test]
fn the_config_the_persons_environment_gives_git_is_kept() {
    let dir = Scratch::new();
    let given = |count: &str| {
        let vars = [
            ("PATH", std::env::var("PATH").unwrap()),
            ("GIT_CONFIG_COUNT", count.to_string()),
            ("GIT_CONFIG_KEY_0", "rig.test".to_string()),
            ("GIT_CONFIG_VALUE_0", "kept".to_string()),
        ];
        let vars = vars.map(|(name, value)| (name.to_string(), value));
        let command = "git config rig.test; git config safe.bareRepository";
        let finished = run(&Job {
            workspace: &Workspace::new(dir.path()).unwrap().with_env(vars.to_vec()),
            ..job(command, dir.path(), LONG)
        });
        finished.unwrap().output
    };
    assert_eq!(given("1"), "kept\nexplicit");
    assert_eq!(given(""), "explicit");
}
