//! A run, as a session at the terminal or one `exec` task: all is checked and read on the main
//! thread first (workspace, schema, key, prompt), then the session is composed: a session with its
//! interface in this process, over channels to its server on a thread. Each task is run, reported
//! and recorded; Ctrl-C stops it (see `interrupt`), not the process.

mod effects;
mod ended;
mod front;
mod interface;
mod plan;
mod spec;
mod task;

use std::any::Any;
use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use contracts::history::{Event, EventKind, History, Session};
use tools::workspace::Workspace;

use crate::attach;
use crate::choice;
use crate::cli::RunOptions;
use crate::commands::sessions;
use crate::compose::{Seat, Shared, lane};
use crate::context::late::Late;
use crate::context::{self, Answer, Environment};
use crate::desk;
use crate::error::Failure;
use crate::gate::Tty;
use crate::input;
use crate::interrupt;
use crate::mode;
use crate::modes::Modes;
use crate::plugins::Plugins;
use crate::rules::Rules;
use crate::server::Ui;

pub(crate) use self::ended::Ended;
pub use self::front::{Front, Unready};
#[cfg(any(test, feature = "testing"))]
pub(crate) use self::interface::serving;

/// The workspace `options` name (`-C`, else the current directory), where the sessions work.
pub(crate) fn root(options: &RunOptions) -> Result<Workspace, Failure> {
    let root = options.cd.as_deref().unwrap_or_else(|| Path::new("."));
    workspace(root).map_err(|why| Failure::Usage(format!("-C {}: {why}", root.display())))
}

/// The workspace at `dir`, with what is rig's own ([`private`]) off limits to the tools.
pub(crate) fn workspace(dir: &Path) -> Result<Workspace, String> {
    let workspace = Workspace::new(dir).map_err(|error| error.to_string())?;
    if !workspace.root().is_dir() {
        return Err("not a directory".into());
    }
    Ok(workspace.denying(private()))
}

/// Where rig keeps its config (keys, tokens) and its sessions: a prompt injection must not reach
/// them, through a tool or through a repository's instructions.
pub(crate) fn private() -> Vec<PathBuf> {
    let config = provider_kit::store::dir(crate::app::APP).into_iter();
    config.chain([sessions::store().dir]).collect()
}

/// The context of a session in the workspace at `root`, `mode` as it is described to the model
/// and `path` the shell's `PATH`; the time is now. It is gathered where the agent is built, on the
/// lane's thread, after the lane has said it started: git's answers about the repository take
/// tens of milliseconds, seconds in a large tree, and meanwhile a person types and an ACP
/// client's other sessions go on.
pub(crate) fn gathered(
    root: &Path,
    mode: String,
    answer: Answer,
    skills: String,
    path: OsString,
) -> Late {
    let (root, now) = (root.to_path_buf(), crate::clock::now());
    Late::new(move || {
        let repository = workspace(&root).map_or_else(
            |_gone| String::new(),
            |workspace| context::repository::state(&workspace, context::REPOSITORY_WAIT),
        );
        context::gather(&Environment {
            root: &root,
            private: &private(),
            mode: &mode,
            now,
            runtimes: &context::runtimes(&path),
            answer,
            skills: &skills,
            repository: &repository,
        })
    })
}

/// How a run takes its tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A session at the terminal: the prompt, when given, is its first message.
    Session,
    /// One task, then exit (`exec`, -p).
    Exec,
}

/// What a run does once composed.
#[derive(Debug, PartialEq, Eq)]
enum Work {
    /// One task, then exit.
    One(String),
    /// A session in the interface, after a first message when there is one.
    Session(Option<String>),
}

/// What a session needs that `exec` does not, as a usage error.
const SESSION_TERMINAL: &str = "a session needs a terminal on stdin: run one task with \
`rig exec \"<task>\"` (or -p), or one more in a saved session with `rig exec resume`";
const NO_INTERFACE: &str = "a session's interface cannot start at this terminal";
const RUN_EXEC: &str = "run one task with `rig exec \"<task>\"` (or -p)";
const ONE_TASK: &str =
    "--json, --schema, -o and --atif answer one task: run it with `rig exec` (or -p)";

/// The work `kind` asks of `prompt`; stdin is read only for one task (a session's is the
/// terminal its interface reads).
fn work(prompt: Option<&str>, kind: Kind) -> Result<Work, Failure> {
    match kind {
        Kind::Exec => input::prompt(prompt).map(Work::One),
        Kind::Session => Ok(Work::Session(prompt.map(str::to_string))),
    }
}

const LOGIN_TERMINAL: &str = "rig acp --login signs in at a terminal: run it in one, or let the \
editor run it (its terminal sign-in), or set the provider's key in the environment";

/// Whether a session can run: at a terminal, with no option that answers one task.
fn session_allowed(
    prompt: Option<&str>,
    options: &RunOptions,
    terminal: bool,
) -> Result<(), Failure> {
    if options.json
        || options.schema.is_some()
        || options.output_last_message.is_some()
        || options.atif.is_some()
    {
        return Err(Failure::Usage(ONE_TASK.into()));
    }
    if !terminal && options.once {
        return Err(Failure::Usage(LOGIN_TERMINAL.into()));
    }
    if !terminal || prompt == Some("-") {
        return Err(Failure::Usage(SESSION_TERMINAL.into()));
    }
    Ok(())
}

/// Run `prompt` with `options` as `kind`, in `resumed` when a session goes on, its session shown
/// at this terminal by the binary's `front`.
pub(crate) fn run(
    prompt: Option<&str>,
    options: RunOptions,
    resumed: Option<Session>,
    kind: Kind,
    front: &'static dyn Front,
) -> Result<i32, Failure> {
    let workspace = root(&options)?;
    let schema = options.schema.as_deref().map(input::schema).transpose()?;
    let rules = Rules::new(&options.allow, &options.deny).map_err(Failure::Usage)?;
    // Before anything else of the settings: a file that cannot be read stops the run here.
    let modes = Modes::load()?.with(&rules);
    let mode = modes.choose(options.mode.as_deref(), options.yes)?;
    // A picture asked for that cannot be attached stops the run before a model is paid for.
    for path in &options.images {
        attach::read(path).map_err(|why| Failure::Usage(format!("--image {why}")))?;
    }
    // The same of a trajectory asked for that cannot be kept.
    if let Some(path) = &options.atif {
        crate::output::atif::writable(path)
            .map_err(|why| Failure::Usage(format!("--atif {why}")))?;
    }
    // And of an answer.
    if let Some(path) = &options.output_last_message {
        task::keepable(path)
            .map_err(|why| Failure::Usage(format!("-o {}: {why}", path.display())))?;
    }
    if kind == Kind::Session {
        session_allowed(prompt, &options, std::io::stdin().is_terminal())?;
    }
    let choice = choice::resolve(&options.models, choice::saved(), None)?;
    // A session starts signed out too, so that /login can sign in; one task cannot.
    if kind == Kind::Exec && choice.provider.signed_in().is_none() {
        return Err(Failure::Environment(choice.provider.how_to_sign_in()));
    }
    let work = work(prompt, kind)?;
    let (terminal, asks) = (Tty::available(), kind == Kind::Session);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let plugins = Plugins::loaded(&options.plugin_dirs);
    let skills = plugins.skills();
    // An interface draws a session's answers, and one task's on a terminal's stdout.
    let drawn = kind == Kind::Session
        || (std::io::stdout().is_terminal() && !options.json && options.schema.is_none());
    let history = sessions::store();
    let was_resumed = resumed.is_some();
    let mut session = resumed.unwrap_or_else(|| history.start());
    if session.workspace.is_empty() {
        session.workspace = workspace.root().display().to_string();
    }
    // Before the terminal is taken: a session another rig has open is not opened here (K8).
    let record = history
        .hold(&session)
        .map_err(|why| Failure::Environment(why.to_string()))?;
    // A session going on carries its recorded events and lessons into this process; note the
    // handover in the journal itself so a later resume can see it too (K8).
    if was_resumed {
        let lessons = session.lessons().len();
        let event = Event {
            kind: EventKind::State,
            step: "resume".into(),
            detail: format!(
                "{} events and {lessons} lessons carried",
                session.events.len()
            ),
            at: crate::clock::now(),
        };
        if let Err(why) = record.event(&event) {
            log::warn!("the resume was not saved: {why}");
        }
        session.record_event(event);
    }
    // Then the session's interface: what it holds of the terminal is given back at the end.
    let ready = match work {
        Work::One(task) => Ready::One(task),
        Work::Session(first) => Ready::Session(first, interface::in_process(&workspace, front)?),
    };
    let answer = if drawn {
        // A session's answers are worked in its interface; a task's are printed once.
        Answer::Drawn(crate::components::from_settings(kind == Kind::Session))
    } else {
        Answer::Plain
    };
    let described = mode::describe(&mode, terminal, asks);
    let fresh = gathered(workspace.root(), described, answer, skills, path);
    // A session that goes on is told what it did before; a new one has done nothing.
    let context = fresh.resumed(&session, workspace.root());
    let shared = Shared {
        compacting: crate::autocompact::Compacting::of(options.autocompact),
        options,
        workspace,
        history,
        fresh,
        started: mode,
        modes,
        choice,
        terminal,
        asks,
        asking: Default::default(),
        drawing: Some(front.drawing()),
        plugins,
        web: Arc::new(crate::web::Mcp::new()),
    };
    let seat = Seat {
        context,
        session,
        record,
        ui: ready.ui(),
        schema,
        mcp: None,
        mode: None,
    };
    interrupt::install();
    Ok(ready.run(&shared, seat, front))
}

/// A run's work with what it runs in: a session with its interface, or one task.
enum Ready {
    Session(Option<String>, Attached),
    One(String),
}

/// A session's interface attached to its server: what holds this process's terminal while the
/// session lasts, given back when it drops; the sessions' port, and what the person asks of the
/// desk.
struct Attached {
    held: Box<dyn Any>,
    ui: Ui,
    requests: Receiver<desk::Request>,
}

impl Ready {
    /// The interface the first lane is shown in.
    fn ui(&self) -> Option<Ui> {
        match self {
            Self::Session(_, attached) => Some(attached.ui.clone()),
            Self::One(_) => None,
        }
    }

    /// Run it, `front` the binary that holds the terminal; the exit code.
    fn run(self, shared: &Shared, seat: Seat, front: &'static dyn Front) -> i32 {
        match self {
            // Each lane of the session is a session of its own, on its own thread.
            Self::Session(first, attached) => {
                let Attached { held, ui, requests } = attached;
                let start = |shared: &Shared, seat, work: desk::Work| lane(shared, seat, work);
                // Lanes that do not stop in time: the terminal goes back, and the process ends.
                let quit = || front.quit();
                desk::run(shared, &ui, requests, seat, first, &start, &quit);
                // The terminal goes back once the session is over, its farewell after.
                drop(held);
                if shared.options.once {
                    return signed_in(shared);
                }
                crate::exit::OK
            }
            Self::One(task) => lane(shared, seat, |rig| {
                rig.attached = rig.shared.options.images.clone();
                rig.task(&task)
            }),
        }
    }
}

/// How `rig acp --login` ends: 0 when the choice it leaves (the one saved, else the options')
/// is signed in to, so the client can retry; 3 when it is not (cancelled, or failed).
fn signed_in(shared: &Shared) -> i32 {
    let env = shared.workspace.env();
    let choice = choice::resolve(&shared.options.models, choice::saved(), env);
    match choice
        .ok()
        .and_then(|choice| choice.provider.signed_in_by(env))
    {
        Some(_) => crate::exit::OK,
        None => crate::exit::ENVIRONMENT,
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
