//! What a refreshed model catalog costs a run as it starts. models.dev lists hundreds of
//! providers and thousands of models, and a run uses one: `rig decide` reads none of them, and
//! `rig exec` decodes only what it uses. What is counted is memory, the peak a run reaches with a
//! large catalog against the same run without one: unlike time, it is the same on a loaded CI
//! machine as on a laptop.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::common::eventually;
use crate::common::home::{Home, detach, feed};
use crate::common::model::{Model, Reply};

/// One model as a refresh keeps it: what rig reads of models.dev's v2 API.
fn model(provider: usize, at: usize) -> String {
    format!(
        r#""m{at}": {{"name": "Model {at}", "type": "chat", "release_date": "2026-01-{day:02}",
        "modalities": {{"output": ["text"]}},
        "capabilities": {{"tools": {{"supported": true}},
            "reasoning": {{"supported": true, "effort": ["low", "medium", "high"]}},
            "cache": {{"implicit": true}}, "system_updates": true, "effort_updates": false}},
        "limit": {{"context": 200000, "output": 64000}},
        "cost": {{"text": {{"input": {{"price": 1.0, "cache": {{"read": 0.1}}}},
            "output": {{"price": 4.0}}}}}},
        "api": {{"chat-completions": {{"base_url": "https://api.p{provider}.dev/v1",
            "compatibility": {{"reasoning_field": "reasoning_content"}}}}}}}}"#,
        day = at % 28 + 1
    )
}

/// A refreshed catalog of at least `bytes`: providers of their own, 30 models each, none of them
/// the one a run thinks with (OpenRouter stays the built-in one).
fn catalog(bytes: usize) -> String {
    let mut providers = vec![];
    let mut size = 0;
    while size < bytes {
        let at = providers.len();
        let models: Vec<String> = (0..30).map(|m| model(at, m)).collect();
        let provider = format!(
            r#""p{at}": {{"name": "Provider {at}", "env": ["P{at}_API_KEY"], "models": {{{}}}}}"#,
            models.join(",")
        );
        size += provider.len();
        providers.push(provider);
    }
    format!("{{{}}}", providers.join(",\n"))
}

/// A home whose last refresh left `catalog`.
fn refreshed(catalog: &str) -> Home {
    let home = Home::new();
    let dir = home.path().join("config").join("rig");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("catalog.json"), catalog).unwrap();
    home
}

/// `command` run to its end with no terminal (a session of its own), `stdin` piped in, `model`
/// holding its first answer until `gate` exists: its exit code, its stdout and stderr, and the
/// most memory it held, in bytes. `wait4` reaps the child, for the usage `Child::wait` does not
/// give.
fn measured(
    mut command: Command,
    stdin: &str,
    (model, gate): (&Model, &Path),
) -> (Option<i32>, String, String, u64) {
    detach(&mut command);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    feed(&mut child, stdin);
    let pid = libc::pid_t::try_from(child.id()).unwrap();
    // What a catalog costs is paid before the model is first asked: the run waits there, alive,
    // for as long as the test needs to read it.
    let asked = eventually(Duration::from_secs(60), Duration::from_millis(5), || {
        (!model.requests().is_empty()).then_some(())
    });
    let held = asked.and_then(|()| own_peak(pid));
    std::fs::write(gate, "").unwrap();
    let mut status = 0;
    // SAFETY: rusage is plain data that wait4 fills; zeroed is a valid value of it.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: wait4 reaps this test's own child and writes only to the two places given.
    let waited = unsafe { libc::wait4(pid, &mut status, 0, &mut usage) };
    assert_eq!(waited, pid);
    let (stdout, stderr) = (read(child.stdout.take()), read(child.stderr.take()));
    let code = libc::WIFEXITED(status).then(|| libc::WEXITSTATUS(status));
    let peak = if cfg!(target_os = "linux") {
        held.unwrap_or_else(|| panic!("the run's own peak was not read: {stdout}{stderr}"))
    } else {
        // macOS counts the child's own peak, in bytes.
        u64::try_from(usage.ru_maxrss).unwrap()
    };
    (code, stdout, stderr, peak)
}

/// The peak a live process has reached, in bytes, on Linux: `VmHWM`, which belongs to the address
/// space its exec made. Its `ru_maxrss` is no measure: it starts at what its parent, this whole
/// test binary, held when it spawned (the kernel keeps the high-water mark of the address space
/// an exec replaces).
#[cfg(target_os = "linux")]
fn own_peak(pid: libc::pid_t) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?;
    let kilobytes: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kilobytes * 1024)
}

/// On macOS a child's `ru_maxrss` is its own, read once it ended.
#[cfg(not(target_os = "linux"))]
fn own_peak(_: libc::pid_t) -> Option<u64> {
    None
}

/// What a pipe of the child said, once it ended.
fn read(pipe: Option<impl Read>) -> String {
    let mut said = String::new();
    pipe.unwrap().read_to_string(&mut said).unwrap();
    said
}

const MB: u64 = 1 << 20;

/// The file whose making lets the model answer a run in `home`.
fn gate(home: &Home) -> PathBuf {
    home.path().join("answer")
}

/// The extra memory `run` takes in a home with a 4 MB refreshed catalog over one without.
fn cost(run: impl Fn(&Home) -> (Option<i32>, String, String, u64)) -> (u64, u64) {
    let large = catalog(4 << 20);
    let (plain, refreshed) = (Home::new(), refreshed(&large));
    let (code, stdout, stderr, without) = run(&plain);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    let (code, stdout, stderr, with) = run(&refreshed);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    (without / MB, with.saturating_sub(without))
}

#[test]
fn decide_never_reads_the_model_catalog() {
    let run = |home: &Home| {
        let gate = gate(home);
        let decided = Reply::Decided("yes".into(), vec![]);
        let model = Model::start(vec![Reply::After(gate.clone(), Box::new(decided))]);
        let command = home.with_model(&model, &["decide", "Is it?"]);
        measured(command, "x\n", (&model, &gate))
    };
    let (base, extra) = cost(run);
    // Reading the file alone would take its 4 MB: decide needs OpenRouter's key, no catalog.
    assert!(
        extra < 2 * MB,
        "decide took {} MB more than its {base} MB with a 4 MB catalog",
        extra / MB
    );
}

#[test]
fn exec_decodes_only_the_provider_it_thinks_with() {
    let run = |home: &Home| {
        let gate = gate(home);
        let model = Model::start(vec![Reply::After(
            gate.clone(),
            Box::new(Reply::done("Done.")),
        )]);
        let mut command = home.with_model(&model, &["exec", "hi"]);
        command.current_dir(home.path());
        let (code, stdout, stderr, peak) = measured(command, "", (&model, &gate));
        assert_eq!(stdout, "Done.\n", "{stderr}");
        (code, stdout, stderr, peak)
    };
    let (base, extra) = cost(run);
    // The file read and indexed is about twice its size (9 MB on macOS); decoding every model of
    // it, as a catalog read whole does, is about twelve times (48 MB). The bound sits between,
    // with room for another allocator.
    assert!(
        extra < 16 * MB,
        "exec took {} MB more than its {base} MB with a 4 MB catalog",
        extra / MB
    );
}

#[test]
fn a_session_is_ready_to_type_before_git_has_answered() {
    // The repository's state is asked of git for the model's context, and git can be slow (a
    // large tree, a cold disk): a person types while it answers. Here git never does, and is
    // stopped at its deadline of 3 s; the prompt must not wait for that.
    use std::os::unix::fs::PermissionsExt as _;
    let bin = std::env::temp_dir().join(format!("rig-slow-git-{}", std::process::id()));
    std::fs::create_dir_all(&bin).unwrap();
    let git = bin.join("git");
    std::fs::write(&git, "#!/bin/sh\nsleep 30\n").unwrap();
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let model = Model::start(vec![]);
    let term = crate::common::term::Term::spawn(&model, &[], &[("PATH", &path)]);
    term.wait_for("❯", Duration::from_millis(1500));
    let _ = std::fs::remove_dir_all(&bin);
}
