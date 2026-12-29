//! `rig sessions`, `rig resume` and `rig spend`: every run is a session, kept as a JSON Lines
//! file of its tasks and how each ended. The conversation itself is not kept, so `resume` starts a
//! new one that is told what the session asked before, and records into the same session.

use std::path::{Path, PathBuf};

use contracts::history::{History, HistoryError, Session};
use session::Sessions;

use crate::cli::RunOptions;
use crate::commands::run::{self, Kind};
use crate::error::{self, Failure};
use crate::exit;
use crate::printable::{clipped, one_line, printable};

/// Sessions listed at most.
const LISTED: usize = 30;
/// Characters of a session's first task in the list.
const TASK_CHARS: usize = 60;

/// Where sessions are kept: `RIG_SESSIONS`, else `~/.rig/sessions`.
pub(crate) fn store() -> Sessions {
    let dir = match std::env::var_os("RIG_SESSIONS").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => tools::home()
            .unwrap_or_default()
            .join(".rig")
            .join("sessions"),
    };
    Sessions { dir }
}

pub(crate) fn list() -> Result<i32, Failure> {
    let store = store();
    let (agents, all): (Vec<Session>, Vec<Session>) = store.begun().partition(Session::is_agent);
    let mut begun = all.into_iter();
    let all = store.whole(begun.by_ref(), LISTED);
    if all.is_empty() {
        error::print("No saved sessions.\n")?;
        return Ok(exit::OK);
    }
    let rows: String = all
        .iter()
        .map(|session| row(session, children(session, &agents)))
        .collect();
    error::print(&rows)?;
    // Those `whole` did not come to, told by their first lines alone. On stderr: stdout stays rows,
    // for a script.
    let older = begun.len();
    if older > 0 {
        let older = crate::output::count(older, "older session");
        let dir = home_relative(&store.dir);
        error::note(&format!("… {older} in {dir}\n"));
    }
    Ok(exit::OK)
}

/// How many of `agents` `session` started.
fn children(session: &Session, agents: &[Session]) -> usize {
    agents
        .iter()
        .filter(|agent| agent.parent.as_deref() == Some(session.id.as_str()))
        .count()
}

/// One session as `rig sessions` lists it: its id, when, how many tasks, where, the first one,
/// and how many agents it started.
fn row(session: &Session, agents: usize) -> String {
    let shown = titled(session);
    let place = match session.workspace.as_str() {
        "" => "?".to_string(),
        dir => printable(&home_relative(Path::new(dir))),
    };
    let tasks = tasks(session);
    let agents = match agents {
        0 => String::new(),
        n => format!("  ({})", crate::output::count(n, "agent")),
    };
    format!(
        "{}  {:>10}  {tasks:>8}  {place}  {shown}{agents}\n",
        session.id,
        ago(session.updated)
    )
}

/// A session as the interface's list shows it: its first task, and when it ran and how many tasks
/// it has (`2 h ago · 4 tasks`).
pub(crate) fn brief(session: &Session) -> (String, String) {
    let ago = ago(session.updated);
    let tasks = crate::output::count(session.turns.len(), "task");
    (titled(session), format!("{ago} · {tasks}"))
}

/// `3 min ago`, `2 h ago`, `5 d ago`.
fn ago(at: u64) -> String {
    let seconds = crate::clock::now().saturating_sub(at);
    match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86400 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86400),
    }
}

/// `1 task `, `4 tasks`: the same width, for a column.
fn tasks(session: &Session) -> String {
    match session.turns.len() {
        1 => "1 task ".to_string(),
        n => format!("{n} tasks"),
    }
}

/// What a list calls `session`.
fn titled(session: &Session) -> String {
    let first = session.turns.first().map_or("", |turn| turn.goal.as_str());
    called(&session.title, first)
}

/// What a list calls a session: its title, else its first task on one line, cut.
pub(crate) fn called(title: &str, first: &str) -> String {
    if !title.is_empty() {
        return printable(title);
    }
    clipped(&printable(&one_line(first)), TASK_CHARS)
}

/// Whether the person's `session` ran in `dir`: an agent's is reached only through its parent's
/// (it goes on there, its turns are counted there).
pub(crate) fn ran_in(session: &Session, dir: &str) -> bool {
    session.workspace == dir && !session.is_agent()
}

/// `dir` with the home directory written `~`, as a person recognizes it.
pub(crate) fn home_relative(dir: &Path) -> String {
    // The workspace is written as it really is, so a home reached through a link (macOS's
    // `/tmp`, `/var`) is looked for as it really is too.
    let home = tools::home();
    let home = home.as_deref();
    let real = home.and_then(|home| dunce::canonicalize(home).ok());
    let inside =
        (home.into_iter().chain(real.as_deref())).find_map(|home| dir.strip_prefix(home).ok());
    match inside {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => dir.display().to_string(),
    }
}

/// `rig resume` and `rig exec resume`: the session `id` names, else the newest one that ran in
/// this workspace (else the newest of all, said so), going on with `prompt` as `kind`.
pub(crate) fn resume(
    id: Option<&str>,
    prompt: Option<&str>,
    options: RunOptions,
    kind: Kind,
    front: &'static dyn run::Front,
) -> Result<i32, Failure> {
    let root = run::root(&options)?;
    let here = root.root().display().to_string();
    let session = chosen(id, &here)?;
    if !session.workspace.is_empty() && session.workspace != here {
        error::note(&format!(
            "rig: session {} ran in {}; this one runs in {here}\n",
            session.id,
            printable(&session.workspace)
        ));
    }
    run::run(prompt, options, Some(session), kind, front)
}

/// `rig spend`: what the session `id` names spent, else the newest one of this directory (else
/// the newest of all), on stdout.
pub(crate) fn spend(id: Option<&str>) -> Result<i32, Failure> {
    let here = std::env::current_dir()
        .map(|dir| dir.display().to_string())
        .unwrap_or_default();
    error::print(&crate::spend::report(&chosen(id, &here)?))?;
    Ok(exit::OK)
}

/// The session `id` names, else the newest one that ran `here`, else the newest of all.
fn chosen(id: Option<&str>, here: &str) -> Result<Session, Failure> {
    let store = store();
    let session = match id {
        Some(id) => store.load(id),
        None => {
            let newest = |wanted: &dyn Fn(&Session) -> bool| store.newest(1, wanted).pop();
            newest(&|session| ran_in(session, here))
                .or_else(|| newest(&|session| !session.is_agent()))
                .ok_or(HistoryError::Empty)
        }
    };
    session.map_err(|why| Failure::Usage(format!("{why}: `rig sessions` lists the saved ones")))
}

#[cfg(test)]
#[path = "sessions_tests.rs"]
mod tests;
