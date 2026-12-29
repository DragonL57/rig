//! The repository as rig itself asks git about it ([`asked`]), and its state as a session begins:
//! its branch, what changed and its last commits. A model that sees what changed in the working
//! tree starts where the work is, instead of spending its first turns finding out (a turn re-reads
//! the whole conversation). Read once, each query held to a deadline (R10).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::Duration;

use tools::shell::{Quiet, Scope, Unanswered};
use tools::workspace::Workspace;

/// git as rig runs it for itself: it takes no lock on the index, and heeds no program the
/// repository names for it (a watcher, a signature's checker, a hook, a bare repository's own).
/// A name past ASCII is written as it is, not as escapes no file is called by.
const GIT: &str = "git --no-optional-locks -c core.fsmonitor=false -c log.showSignature=false \
                   -c core.hooksPath=/dev/null -c safe.bareRepository=explicit \
                   -c core.quotePath=false";
/// The transports it may use, none: a partial clone would fetch what it lacks, by a program its
/// config names.
const NO_TRANSPORT: (&str, &str) = ("GIT_ALLOW_PROTOCOL", "none");

/// The queries that read the working tree's files through their filters, each with what keeps git out
/// of the submodules, whose filters are their own config's.
const FILTERED: [(&str, &str); 2] = [
    ("status ", "--ignore-submodules=dirty"),
    ("diff ", "--ignore-submodules=dirty --submodule=short"),
];

/// A name given in the environment with the listing: git before 2.31 heeds none there, and does not
/// list it.
const HEEDED: &str = "rig.heeded";
/// Why such a git is not asked, where a filter could run.
const UNHEEDING: &str =
    "was not asked, as before 2.31 it cannot be told to leave out a repository's filter";

/// Rows of changes said at most: past them, how many more.
const MOST_CHANGES: usize = 20;
/// The last commits said.
const COMMITS: &str = "5";

/// The top of the repository `dir` is in: the nearest folder from it up with a `.git`. Where there
/// is none, rig runs no git: on a Mac without the developer tools it is a stub that opens a window
/// offering to install them.
pub(crate) fn top(dir: &Path) -> Option<&Path> {
    dir.ancestors().find(|dir| dir.join(".git").exists())
}

/// What `git <command>` prints in `workspace` within `wait`, asked by rig, not by the model: no
/// gate stands before it, and a folder someone else made (an archive with its `.git`) may still
/// name a program git runs, a filter for one, so it runs where it can change nothing (B3). Where
/// the system has no sandbox it runs with the repository's filters off, and what changed inside a
/// submodule is not said.
pub(crate) fn asked(
    workspace: &Workspace,
    command: &str,
    wait: Duration,
) -> Result<String, Unanswered> {
    let scope = match tools::shell::confines() {
        true => Scope::ReadOnly,
        false => Scope::Open,
    };
    asked_in(scope, workspace, command, wait)
}

/// [`asked`] in `scope`.
fn asked_in(
    scope: Scope,
    workspace: &Workspace,
    command: &str,
    wait: Duration,
) -> Result<String, Unanswered> {
    let answer = |git| tools::shell::query(git, wait);
    let filtered = FILTERED
        .iter()
        .find(|(query, _)| command.starts_with(query));
    let printed = match filtered.filter(|_| scope == Scope::Open) {
        Some((_, outside)) => {
            // One cut short could leave a filter out: past the limit there is no answer.
            let whole = |git| tools::shell::fed(git, None, wait, &|| false);
            let heeded = [(HEEDED.to_string(), "true")];
            let listed = |how| {
                let listing = format!("config --list {how}--name-only -z");
                ran(scope, workspace, &listing, &heeded, whole)
            };
            let off = match listed("--show-scope ") {
                // Git before 2.26 tells no scope, and heeds no config that would turn one off.
                Err(Unanswered::Ended(_)) => match filters(&listed("")?) {
                    true => return Err(Unanswered::Ended(UNHEEDING.into())),
                    false => vec![],
                },
                answered => unfiltered(&answered?)?,
            };
            ran(
                scope,
                workspace,
                &format!("{command} {outside}"),
                &off,
                answer,
            )
        }
        None => ran(scope, workspace, command, &[], answer),
    }?;
    Ok(String::from_utf8_lossy(&printed).into_owned())
}

/// What `git <command>` prints, as `read` waits for it, `config` given to it over the repository's own.
fn ran(
    scope: Scope,
    workspace: &Workspace,
    command: &str,
    config: &[(String, &str)],
    read: impl FnOnce(Command) -> Result<Vec<u8>, Unanswered>,
) -> Result<Vec<u8>, Unanswered> {
    let command = format!("{GIT} {command}");
    let made = tools::shell::scoped(&command, scope, workspace, &[], Quiet::On);
    let (mut git, _held) = made.map_err(Unanswered::Start)?;
    let config = config.iter().map(|(key, value)| (key.as_str(), *value));
    tools::shell::configured(&mut git, workspace, config);
    let (name, value) = NO_TRANSPORT;
    git.env(name, value).current_dir(workspace.root());
    read(git)
}

/// Whether a filter is among the names git `listed`, each ended by a NUL.
fn filters(listed: &[u8]) -> bool {
    (listed.split(|byte| *byte == 0)).any(|key| key.starts_with(b"filter."))
}

/// The config that turns off each filter the repository itself names, given what git lists of its
/// config: a scope and a name in turn, each ended by a NUL. The person's own filters stay. A name is
/// the repository's to choose, so it goes to git in the environment, never in a command line; one that
/// may not reach git as it is gives no answer: no text, or with a slash, as Git's bash on Windows
/// rewrites what reads as a path in a variable too (`x=/c/y`), and another driver would be turned off.
/// Nor is there one from a git that did not heed the environment ([`HEEDED`]).
fn unfiltered(listed: &[u8]) -> Result<Vec<(String, &'static str)>, Unanswered> {
    let mut words = listed.split(|byte| *byte == 0);
    let mut drivers = BTreeSet::new();
    let mut heeds = false;
    while let (Some(scope), Some(key)) = (words.next(), words.next()) {
        heeds |= key == HEEDED.as_bytes();
        if !matches!(scope, b"local" | b"worktree") || !key.starts_with(b"filter.") {
            continue;
        }
        let key = std::str::from_utf8(key).map_err(|error| {
            Unanswered::Ended(format!(
                "was not asked, as the repository names a filter that is no text ({error})"
            ))
        })?;
        if key.contains(['/', '\\']) {
            return Err(Unanswered::Ended(
                "was not asked, as the repository names a filter with a slash in it".into(),
            ));
        }
        drivers.extend(key.rsplit_once('.').map(|(driver, _)| driver));
    }
    if !drivers.is_empty() && !heeds {
        return Err(Unanswered::Ended(UNHEEDING.into()));
    }
    let off = [("clean", ""), ("process", ""), ("required", "false")];
    Ok((drivers.iter())
        .flat_map(|driver| off.map(|(key, value)| (format!("{driver}.{key}"), value)))
        .collect())
}

/// The `<repository>` block of `workspace`, each git query given `wait` (C2: a test sets it);
/// empty outside git, or when git does not answer.
pub(crate) fn state(workspace: &Workspace, wait: Duration) -> String {
    if top(workspace.root()).is_none() {
        return String::new();
    }
    let git = |command: &str| asked(workspace, command, wait);
    // Both at once: each takes tens of milliseconds, and the first request waits for them.
    let (status, commits) = thread::scope(|scope| {
        let named = thread::Builder::new().name("rig-git-log".into());
        let log = format!("log --oneline --no-decorate -{COMMITS}");
        let log = named.spawn_scoped(scope, move || git(&log).ok());
        let status = git("status --short --branch --untracked-files=normal");
        let commits = log.ok().and_then(|log| log.join().ok().flatten());
        (status, commits)
    });
    let Ok(status) = status else {
        return String::new();
    };
    let mut rows = status.lines();
    let branch = rows.next().unwrap_or_default().trim_start_matches("## ");
    let changes: Vec<&str> = rows.collect();
    let commits = commits.filter(|log| !log.trim().is_empty());
    let mut block = format!("<repository>\nBranch: {branch}\n");
    if changes.is_empty() {
        block.push_str("Changes: none (as the session began)\n");
    } else {
        block.push_str("Changes (`git status --short`, as the session began):\n");
        for row in changes.iter().take(MOST_CHANGES) {
            block.push_str(row);
            block.push('\n');
        }
        if changes.len() > MOST_CHANGES {
            let _ = writeln!(block, "and {} more", changes.len() - MOST_CHANGES);
        }
    }
    // With no commit the branch line says so itself (`No commits yet on main`); a log that did
    // not answer in time says nothing, rather than that there is none.
    if let Some(log) = commits {
        block.push_str("Last commits:\n");
        block.push_str(log.trim_end());
        block.push('\n');
    }
    block.push_str("</repository>");
    block
}

#[cfg(test)]
#[path = "repository_tests.rs"]
mod tests;
