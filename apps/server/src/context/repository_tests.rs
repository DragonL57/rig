use super::*;
use crate::testing::Scratch;

#[expect(
    clippy::disallowed_methods,
    reason = "a test's fixture: the command ends by itself"
)]
fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
}

/// The block of the repository at `dir`.
fn said(dir: &Path) -> String {
    state(&Workspace::new(dir).unwrap(), Duration::from_secs(10))
}

#[test]
fn a_repository_is_said_with_its_branch_what_changed_and_its_last_commits() {
    let scratch = Scratch::new();
    let dir = scratch.path();
    git(dir, &["init", "-q"]);
    std::fs::write(dir.join("app.py"), "print(1)\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "First version"]);
    std::fs::write(dir.join("app.py"), "print(2)\n").unwrap();
    std::fs::write(dir.join("notes.txt"), "new\n").unwrap();
    let said = said(dir);
    assert!(said.starts_with("<repository>\n"), "{said}");
    assert!(said.contains("Branch: main"), "{said}");
    assert!(
        said.contains(" M app.py") && said.contains("?? notes.txt"),
        "{said}"
    );
    assert!(said.contains("First version"), "{said}");
    assert!(said.ends_with("</repository>"), "{said}");
}

#[test]
fn a_clean_tree_says_so_and_a_folder_outside_git_says_nothing() {
    let scratch = Scratch::new();
    let dir = scratch.path();
    assert_eq!(said(dir), "");
    git(dir, &["init", "-q"]);
    std::fs::write(dir.join("a"), "a\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "a"]);
    let said = said(dir);
    assert!(said.contains("Changes: none"), "{said}");
}

#[test]
fn a_long_list_of_changes_is_cut_with_how_many_more() {
    let scratch = Scratch::new();
    let dir = scratch.path();
    git(dir, &["init", "-q"]);
    for n in 0..(MOST_CHANGES + 5) {
        std::fs::write(dir.join(format!("f{n:03}")), "x\n").unwrap();
    }
    let said = said(dir);
    assert!(said.contains("and 5 more"), "{said}");
    // git's own branch line says there is no commit; no line of ours repeats or guesses it.
    assert!(said.contains("Branch: No commits yet on main"), "{said}");
    assert!(!said.contains("Last commits"), "{said}");
}

/// A program in `dir` that leaves a mark there, and prints `says`.
#[cfg(unix)]
fn marking(dir: &Path, name: &str, says: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let program = dir.join(name);
    let text = format!("#!/bin/sh\ntouch '{}/ran-{name}'\n{says}\n", dir.display());
    std::fs::write(&program, text).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    program.display().to_string()
}

#[cfg(unix)]
#[test]
fn a_repository_names_no_program_that_runs_as_a_session_begins() {
    // A folder someone else made (an archive with its `.git`) may name programs in its config,
    // and these queries are rig's own: no gate and no sandbox stands before them.
    let scratch = Scratch::new();
    let aside = Scratch::new();
    let dir = scratch.path();
    // A line before the one that says it signed, as gpg prints: git before 2.36 looks for both.
    let signs = "cat > /dev/null; printf '[GNUPG:] BEGIN_SIGNING\\n[GNUPG:] SIG_CREATED \\n' >&2; \
                 echo SIGNED";
    let signer = marking(aside.path(), "signer", signs);
    git(dir, &["init", "-q"]);
    std::fs::write(dir.join("a"), "a\n").unwrap();
    git(dir, &["add", "."]);
    // The person's own config may sign another way, which would pass both programs by.
    git(dir, &["config", "gpg.format", "openpgp"]);
    let with = format!("gpg.program={signer}");
    git(dir, &["-c", &with, "commit", "-qS", "-m", "signed"]);
    std::fs::remove_file(aside.path().join("ran-signer")).unwrap();
    let watcher = marking(aside.path(), "watcher", "false");
    let checker = marking(aside.path(), "checker", "exit 0");
    git(dir, &["config", "core.fsmonitor", &watcher]);
    git(dir, &["config", "log.showSignature", "true"]);
    git(dir, &["config", "gpg.program", &checker]);
    let filter = marking(aside.path(), "filter", "cat");
    std::fs::write(dir.join(".gitattributes"), "* filter=theirs\n").unwrap();
    std::fs::write(dir.join("a"), "b\n").unwrap();
    git(dir, &["config", "filter.theirs.clean", &filter]);
    let said = said(dir);
    assert!(said.contains("signed"), "{said}");
    assert_eq!(ran(aside.path()), [""; 0]);
}

/// The marks [`marking`]'s programs left in `dir`.
#[cfg(unix)]
fn ran(dir: &Path) -> Vec<String> {
    let names = std::fs::read_dir(dir).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut ran: Vec<String> = names.filter(|name| name.starts_with("ran-")).collect();
    ran.sort();
    ran
}

/// What a session's start and `/diff` ask, which a system without a sandbox runs as it is.
#[cfg(unix)]
const UNCONFINED: [&str; 2] = [
    "status --short --branch --untracked-files=normal",
    "diff HEAD --no-color --no-ext-diff --no-textconv",
];

/// A repository at `dir` with one file committed, `a`, then changed to text of the same length, so
/// git reads it through its filter to tell.
#[cfg(unix)]
fn changed(dir: &Path) {
    git(dir, &["init", "-q"]);
    std::fs::write(dir.join("a"), "a\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "first"]);
    std::fs::write(dir.join("a"), "b\n").unwrap();
}

#[cfg(unix)]
#[test]
fn with_no_sandbox_no_filter_a_repository_names_is_run() {
    let scratch = Scratch::new();
    let aside = Scratch::new();
    let dir = scratch.path();
    changed(dir);
    let filter = marking(aside.path(), "filter", "cat");
    // Its name is the repository's to choose: one that would break a command line, or a pair of
    // `-c`, and one with a dot.
    let odd = "x=1.y'; $(z) #";
    std::fs::write(
        dir.join(".git/info/attributes"),
        "a filter=theirs\nb filter=shared\nc filter=x=1.y\n",
    )
    .unwrap();
    for name in ["b", "c"] {
        std::fs::write(dir.join(name), "a\n").unwrap();
        git(dir, &["add", name]);
    }
    git(dir, &["commit", "-qm", "more"]);
    for name in ["b", "c"] {
        std::fs::write(dir.join(name), "b\n").unwrap();
    }
    git(dir, &["config", "filter.theirs.clean", &filter]);
    git(dir, &["config", "filter.theirs.required", "true"]);
    git(dir, &["config", "filter.x=1.y.process", &filter]);
    git(dir, &["config", &format!("filter.{odd}.clean"), &filter]);
    // One in a file its config brings in, and one in the worktree's own.
    let included = format!("[filter \"shared\"]\n\tclean = \"{filter}\"\n");
    std::fs::write(dir.join(".git/more"), included).unwrap();
    git(dir, &["config", "include.path", "more"]);
    git(dir, &["config", "extensions.worktreeConfig", "true"]);
    git(
        dir,
        &["config", "--worktree", "filter.theirs.process", &filter],
    );
    let workspace = Workspace::new(dir).unwrap();
    for command in UNCONFINED {
        let said = asked_in(Scope::Open, &workspace, command, Duration::from_secs(10)).unwrap();
        assert!(said.contains('a') && said.contains('c'), "{said}");
        assert_eq!(ran(aside.path()), [""; 0], "{command}");
    }
}

/// A listing cut short, or a name Git's bash could rewrite on its way to git (a `/` in it reads as
/// a path), would leave a filter on: neither gets an answer.
#[cfg(unix)]
#[test]
fn with_no_sandbox_a_filter_that_cannot_be_turned_off_for_sure_is_no_answer() {
    let long = "x".repeat(1 << 20);
    let long = format!("[junk \"{long}\"]\n{}", " a\n".repeat(70));
    for (before, name) in [(long.as_str(), "theirs"), ("", "x=/c/y"), ("", r"x=\\c\\y")] {
        let scratch = Scratch::new();
        let aside = Scratch::new();
        let dir = scratch.path();
        changed(dir);
        let filter = marking(aside.path(), "filter", "cat");
        let attributes = format!("a filter={}\n", name.replace(r"\\", r"\"));
        std::fs::write(dir.join(".git/info/attributes"), attributes).unwrap();
        let mut config = std::fs::read_to_string(dir.join(".git/config")).unwrap();
        write!(
            config,
            "{before}[filter \"{name}\"]\n\tclean = \"{filter}\"\n"
        )
        .unwrap();
        std::fs::write(dir.join(".git/config"), config).unwrap();
        let workspace = Workspace::new(dir).unwrap();
        for command in UNCONFINED {
            let said = asked_in(Scope::Open, &workspace, command, Duration::from_secs(20));
            assert!(said.is_err(), "{name}: {said:?}");
            assert_eq!(ran(aside.path()), [""; 0], "{name}: {command}");
        }
    }
}

#[cfg(unix)]
#[test]
fn with_no_sandbox_a_submodule_runs_no_filter_of_its_own() {
    let scratch = Scratch::new();
    let aside = Scratch::new();
    let dir = scratch.path();
    changed(dir);
    let sub = dir.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    changed(&sub);
    git(dir, &["add", "sub"]);
    std::fs::write(
        dir.join(".gitmodules"),
        "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n\tignore = none\n",
    )
    .unwrap();
    git(dir, &["commit", "-qm", "sub"]);
    // Its commit moved on too, and the outer config asks for its changes written out.
    git(&sub, &["commit", "-q", "--allow-empty", "-m", "second"]);
    git(dir, &["config", "diff.submodule", "diff"]);
    git(dir, &["config", "submodule.sub.ignore", "none"]);
    let filter = marking(aside.path(), "filter", "cat");
    std::fs::write(sub.join(".git/info/attributes"), "* filter=theirs\n").unwrap();
    git(&sub, &["config", "filter.theirs.clean", &filter]);
    let workspace = Workspace::new(dir).unwrap();
    for command in UNCONFINED {
        let said = asked_in(Scope::Open, &workspace, command, Duration::from_secs(10)).unwrap();
        assert!(said.contains("sub"), "{said}");
        assert_eq!(ran(aside.path()), [""; 0], "{command}");
    }
}

#[cfg(unix)]
#[test]
fn with_no_sandbox_neither_a_hook_nor_a_way_to_a_remote_is_run() {
    let scratch = Scratch::new();
    let aside = Scratch::new();
    let dir = scratch.path();
    changed(dir);
    // The index is written anew by a `diff` once a file's time alone changed.
    std::fs::write(dir.join("a"), "a\n").unwrap();
    let file = std::fs::File::options().write(true).open(dir.join("a"));
    file.unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    let hook = marking(aside.path(), "hook", "exit 0");
    std::fs::create_dir_all(dir.join(".git/hooks")).unwrap();
    std::fs::rename(hook, dir.join(".git/hooks/post-index-change")).unwrap();
    let workspace = Workspace::new(dir).unwrap();
    let ask = |command: &str| asked_in(Scope::Open, &workspace, command, Duration::from_secs(10));
    for command in UNCONFINED {
        ask(command).unwrap();
        assert_eq!(ran(aside.path()), [""; 0], "{command}");
    }
    // A partial clone fetches what it lacks, by the program its config names.
    std::fs::write(dir.join("a"), "b\n").unwrap();
    let way = marking(aside.path(), "way", "exit 1");
    for (key, value) in [
        ("core.repositoryFormatVersion", "1"),
        ("extensions.partialClone", "theirs"),
        ("remote.theirs.promisor", "true"),
        ("remote.theirs.url", "ssh://rig.invalid/x"),
        ("protocol.ssh.allow", "always"),
        ("core.sshCommand", way.as_str()),
    ] {
        git(dir, &["config", key, value]);
    }
    let objects = dir.join(".git/objects");
    std::fs::remove_dir_all(objects.join("78")).unwrap(); // "a\n"
    assert!(ask(UNCONFINED[1]).is_err());
    assert_eq!(ran(aside.path()), [""; 0]);
}

#[test]
fn a_changed_files_name_is_said_as_it_is_whatever_letters_are_in_it() {
    // git writes one past ASCII as escapes in quotes unless it is told not to, and the model
    // would open a file that is not there.
    let scratch = Scratch::new();
    let dir = scratch.path();
    git(dir, &["init", "-q"]);
    std::fs::write(dir.join("αναφορα.md"), "").unwrap();
    let said = said(dir);
    assert!(said.contains("?? αναφορα.md\n"), "{said}");
}

/// The workspace at `dir` for an older git: today's behind a script in `aside` that starts with `lacks`.
#[cfg(unix)]
fn with_older_git(dir: &Path, aside: &Path, lacks: &str) -> Workspace {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var("PATH").unwrap();
    let git = aside.join("git");
    std::fs::write(
        &git,
        format!("#!/bin/sh\n{lacks}\nPATH='{path}' exec git \"$@\"\n"),
    )
    .unwrap();
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Nor the machine's own settings: git-lfs, on GitHub's runners, puts a filter there, and a git that
    // cannot tell whose a name is takes it for the repository's.
    let vars = [
        ("PATH", format!("{}:{path}", aside.display())),
        ("HOME", aside.display().to_string()),
        ("GIT_CONFIG_NOSYSTEM", "1".to_string()),
    ];
    let vars = vars.map(|(name, value)| (name.to_string(), value));
    Workspace::new(dir).unwrap().with_env(vars.to_vec())
}

/// Git heeds config in its environment since 2.31, and tells whose each name is since 2.26.
#[cfg(unix)]
#[test]
fn with_no_sandbox_an_older_git_is_asked_only_where_no_filter_could_run() {
    let unheeding = "unset GIT_CONFIG_COUNT";
    let scopeless = "unset GIT_CONFIG_COUNT; case \"$*\" in *--show-scope*) exit 129;; esac";
    for lacks in [unheeding, scopeless] {
        let scratch = Scratch::new();
        let aside = Scratch::new();
        let dir = scratch.path();
        changed(dir);
        let workspace = with_older_git(dir, aside.path(), lacks);
        let ask = |command| asked_in(Scope::Open, &workspace, command, Duration::from_secs(10));
        for command in UNCONFINED {
            let said = ask(command).unwrap();
            assert!(said.contains('a'), "{lacks}: {said}");
        }
        let filter = marking(aside.path(), "filter", "cat");
        std::fs::write(dir.join(".git/info/attributes"), "a filter=theirs\n").unwrap();
        git(dir, &["config", "filter.theirs.clean", &filter]);
        for command in UNCONFINED {
            let said = ask(command);
            assert_eq!(ran(aside.path()), [""; 0], "{lacks}: {command}");
            let why = said.unwrap_err().to_string();
            assert!(why.contains("2.31"), "{lacks}: {why}");
        }
    }
}
