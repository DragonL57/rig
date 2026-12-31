//! What the command line refuses: exit code 3 and a word on stderr that says why.

use crate::common::home::{FAKE_KEY, Home, detach, output, own_terminal, text};
use crate::common::model::{Model, said};
use crate::common::term::{cooked, pty};

#[test]
fn update_is_explicit_and_does_not_replace_a_managed_binary() {
    let home = Home::new();
    let help = home.run(&["--help"]);
    assert!(text(&help.stdout).contains("--update"));
    let out = home.run(&["--update"]);
    assert_eq!(out.status.code(), Some(3));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("update it the same way you installed it"),
        "{stderr}"
    );
    let conflict = home.run(&["--update", "a task"]);
    assert_eq!(conflict.status.code(), Some(3));
    assert!(text(&conflict.stderr).contains("cannot be used with"));
}

#[test]
fn an_unknown_flag_is_a_usage_error() {
    let home = Home::new();
    let missing = home.path().join("missing");
    let cases: &[(&[&str], &str)] = &[
        (&["--no-such-flag", "x"], "--no-such-flag"),
        (&["resume"], "<ID|--last>"),
        (&["exec", "--mode", "bypass", "x"], "--mode"),
        (&["exec", "-C", missing.to_str().unwrap(), "x"], "-C"),
        (&["exec", "--schema", "[1]", "x"], "--schema"),
        // No prompt, and stdin (closed here) gives none.
        (&["exec"], "no prompt"),
    ];
    for (args, said) in cases {
        let out = home.run_with_key(args);
        assert_eq!(out.status.code(), Some(3), "{args:?}");
        let stderr = text(&out.stderr);
        assert!(stderr.contains(said), "{args:?}: {stderr}");
    }
}

#[test]
fn a_session_without_a_terminal_points_to_exec() {
    let home = Home::new();
    let cases: &[(&[&str], &str)] = &[
        (&["fix the tests"], "rig exec"),
        (&[], "rig exec"),
        (&["--json", "x"], "rig exec"),
        // `rig login` is a session whose first message is "login": it needs a terminal too.
        (&["login", "status"], "needs a terminal"),
    ];
    for (args, said) in cases {
        let out = home.run_with_key(args);
        assert_eq!(out.status.code(), Some(3), "{args:?}");
        let stderr = text(&out.stderr);
        assert!(stderr.contains(said), "{args:?}: {stderr}");
    }
}

/// stdin a terminal, but no size to draw at: it is not the process's own terminal (a session of
/// its own, with none), and stdout is a pipe. The interface cannot start, and there is no plain
/// prompt line to fall back on: a usage error that points to `exec`.
#[test]
fn a_session_whose_interface_cannot_start_points_to_exec() {
    use std::process::Stdio;
    let home = Home::new();
    let (master, slave) = pty();
    let mut command = home.rig(&["fix the tests"]);
    command.current_dir(home.path());
    detach(&mut command);
    let child = command
        .env("OPENROUTER_API_KEY", FAKE_KEY)
        .stdin(Stdio::from(slave))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Nothing is ever typed: a prompt line reading stdin would end at once.
    drop((command, master));
    let out = child.wait_with_output().unwrap();
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert!(stderr.contains("rig exec"), "{stderr}");
}

/// A key or setting exported in the shell that runs the tests reaches no test: the binary sees
/// only the home it is given, so no test depends on the machine or calls a real model.
#[test]
fn the_binary_sees_nothing_of_the_shell_that_runs_the_tests() {
    let home = Home::new();
    let out = output(&mut home.command("env"));
    let seen = text(&out.stdout);
    let names: Vec<&str> = seen
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(n, _)| n)
        .collect();
    // Cargo exports CARGO_* to every test process: none of it may get through.
    assert!(!names.iter().any(|n| n.starts_with("CARGO")), "{names:?}");
    assert!(
        names.contains(&"PATH") && names.contains(&"HOME"),
        "{names:?}"
    );
    assert!(
        seen.contains("OPENROUTER_BASE_URL=http://127.0.0.1:1\n"),
        "{seen}"
    );
    // Under coverage, the binary writes its profile where the run asked, not into a removed home.
    let profile = std::env::var("LLVM_PROFILE_FILE").ok();
    let passed = seen
        .lines()
        .find_map(|l| l.strip_prefix("LLVM_PROFILE_FILE="));
    assert_eq!(passed, profile.as_deref(), "{seen}");
}

/// The terminal is rig's own, but the interface cannot draw (stdout's reader is gone): the
/// usage error leaves the terminal as it found it, not in raw mode.
#[test]
fn an_interface_that_cannot_draw_gives_the_terminal_back() {
    use std::os::fd::AsFd;
    use std::process::Stdio;
    let home = Home::new();
    let (master, slave) = pty();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut command = home.rig(&["fix the tests"]);
    command.current_dir(home.path());
    own_terminal(&mut command);
    let out = output(
        command
            .env("OPENROUTER_API_KEY", FAKE_KEY)
            .stdin(Stdio::from(slave))
            .stdout(Stdio::from(writer))
            .stderr(Stdio::piped()),
    );
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    // The child's session ended with it, which revokes the slave here: the master reads its modes.
    assert!(cooked(master.as_fd()), "left in raw mode: {stderr}");
}

#[test]
fn what_is_refused_points_to_the_command_that_would_do_it() {
    let home = Home::new();
    let here = home.path().display().to_string();
    home.save_session("1700000000-ab12", &here, 1700000000);
    let cases: &[(&[&str], &str)] = &[
        // Only `exec` reads a prompt from stdin: it is the command to give one to.
        (&["exec"], "no prompt: rig exec \"<task>\""),
        (
            &["exec", "resume", "--last"],
            "no prompt: rig exec \"<task>\"",
        ),
        // A resumed session goes on in one task with `exec resume`.
        (&["resume", "--last", "go"], "rig exec resume"),
    ];
    for (args, said) in cases {
        let mut command = home.rig(args);
        let out = output(
            command
                .current_dir(home.path())
                .env("OPENROUTER_API_KEY", FAKE_KEY),
        );
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{args:?}: {stderr}");
        assert!(stderr.contains(said), "{args:?}: {stderr}");
    }
}

#[test]
fn an_option_that_answers_one_task_is_refused_by_the_editors_server() {
    // Each session of a connection would write over the one FILE.
    let home = Home::new();
    let file = home.path().join("one.txt").display().to_string();
    let cases: [&[&str]; 4] = [
        &["--atif", &file],
        &["-o", &file],
        &["--json"],
        &["--schema", "{}"],
    ];
    for options in cases {
        let out = output(&mut home.rig(&[&["acp"], options].concat()));
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{options:?}: {stderr}");
        assert!(stderr.contains(options[0]), "{options:?}: {stderr}");
    }
}

#[test]
fn a_command_after_its_options_is_refused_with_the_right_order() {
    // The bug: the command was read as the prompt's first word, so `rig --lean exec "fix it"`
    // opened a session that was told `exec fix it`.
    let home = Home::new();
    let cases: &[(&[&str], &str)] = &[
        (&["--lean", "always", "exec", "fix it"], "`rig exec …`"),
        (&["--lean", "always", "acp"], "`rig acp …`"),
        (&["-C", "/tmp", "sessions"], "`rig sessions …`"),
        (
            &["exec", "--lean", "always", "resume"],
            "`rig exec resume …`",
        ),
        (
            &[
                "exec",
                "--lean",
                "always",
                "resume",
                "1700000000-ab12",
                "go on",
            ],
            "`rig exec resume …`",
        ),
        (
            &["--lean", "always", "resume", "1700000000-ab12"],
            "`rig resume …`",
        ),
        (&["-C", "/tmp", "spend", "1700000000-ab12"], "`rig spend …`"),
    ];
    for (args, said) in cases {
        let out = home.run_with_key(args);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{args:?}: {stderr}");
        assert!(stderr.contains(said), "{args:?}: {stderr}");
    }
}

#[test]
fn words_that_only_begin_like_a_command_are_still_a_prompt() {
    let home = Home::new();
    // `--` says that what follows is the prompt.
    let sessions: [&[&str]; 5] = [
        &["exec is slow"],
        &["--", "resume", "the", "work"],
        &["sessions", "should", "expire"],
        &["--", "exec", "is", "slow"],
        &["--", "sessions"],
    ];
    for args in sessions {
        let stderr = text(&home.run_with_key(args).stderr);
        assert!(!stderr.contains("is a command"), "{args:?}: {stderr}");
    }
    let model = Model::start(vec![]);
    let out = home.exec(
        &model,
        &["exec", "--lean", "always", "resume", "the", "work"],
        "",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(said(&model, 0).contains("resume the work"));
}
