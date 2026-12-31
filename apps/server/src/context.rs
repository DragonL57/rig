//! What the agent knows of where it runs before its first call. First what lasts from session to
//! session, so each reads it from the prompt cache (C4): the forms its answer is drawn with where
//! an interface draws it, the instructions it follows (see [`crate::instructions`]) and the
//! plugins' skills. Then what is this session's: the working directory, the system, the runtimes
//! its shell has, the date, the mode it works in, the repository's state (`repository.rs`); for a
//! resumed session, what it did before. Nothing in it changes during a session.

use std::path::{Path, PathBuf};

use contracts::history::Session;
use tools::workspace::written;

use crate::instructions;

pub(crate) mod late;
pub(crate) mod repository;
mod spec;

/// The runtimes a script can be written in, named in this order when the shell has them, then
/// the search the `bash` tool's description suggests where it is installed: told, so the model
/// does not spend a turn finding out.
const RUNTIMES: [&str; 4] = [PYTHON, "node", "bun", SEARCH];
/// Python as its installer names it.
const PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };
/// The search program, named on a line of its own.
const SEARCH: &str = "rg";

/// How long each git query of the repository's state may take: a repository so large that its
/// status takes longer is not said, rather than holding the session's start.
pub(crate) const REPOSITORY_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Bytes of an earlier session's answers a resumed session is told.
const PREVIOUS_LIMIT: usize = 8 * 1024;
/// Bytes of one earlier answer.
const ANSWER_LIMIT: usize = 1500;
/// Bytes of one earlier task: a goal may carry a whole piped file in its `<stdin>` block.
const GOAL_LIMIT: usize = 500;
/// How Human Writing's structure is drawn natively by the interface (`context/human.md`).
const NATIVE: &str = include_str!("context/human.md");
/// The five-job workflow the agent follows, and where parallel work belongs (C4, K10).
const WORKFLOW: &str = include_str!("context/workflow.md").trim_ascii_end();

/// Where the run happens, as the context block's first part says it.
pub(crate) struct Environment<'a> {
    /// The workspace root (canonical).
    pub root: &'a Path,
    /// rig's own files (its keys, its sessions), which no instruction file of the project's may
    /// bring in.
    pub private: &'a [PathBuf],
    /// The mode: what runs without asking, what is refused, whether questions are answered.
    pub mode: &'a str,
    /// Unix seconds now.
    pub now: u64,
    /// The runtimes the session's shell has ([`runtimes`]).
    pub runtimes: &'a [&'a str],
    /// How the answer reaches the person.
    pub answer: Answer,
    /// The plugins' skills the model may use (G3): a block, or empty.
    pub skills: &'a str,
    /// The repository's state as the session begins ([`repository::state`]), or empty.
    pub repository: &'a str,
}

/// How an answer reaches the person.
#[derive(Clone, Copy)]
pub(crate) enum Answer {
    /// Drawn by the interface, which reads it with flowdown: the model is told the forms that
    /// library reads and the components chosen (`components.rs`), in the library's own words.
    Drawn(flowdown_widgets::Sections),
    /// As the model wrote it: a pipe, a file, `--json`, data.
    Plain,
}

/// The context as it was gathered: `agent::context::Context`, owned.
pub(crate) struct Gathered {
    pub lasting: String,
    /// The same without the forms the answer is drawn with or the standing workflow block: a
    /// lean conversation's (K10).
    pub plain: String,
    pub now: String,
    /// What the project's instructions asked for and did not get, as the person is told it.
    pub left_out: Option<String>,
}

/// The whole context: the answer's forms, the standing workflow block, the instructions and the
/// skills; the environment, the repository's state and a bounded `<spec_data>` pointer.
pub(crate) fn gather(environment: &Environment) -> Gathered {
    let forms = match environment.answer {
        Answer::Drawn(sections) => format!(
            "<answer_format>\n{}\n\n{}\n</answer_format>",
            crate::components::prompt(sections),
            NATIVE
        ),
        Answer::Plain => String::new(),
    };
    let (instructions, left_out) = instructions(environment.root, environment.private);
    let spec = spec::brief(environment.root);
    let joined = |parts: &[&str]| {
        let said = parts.iter().filter(|part| !part.is_empty());
        said.copied().collect::<Vec<_>>().join("\n\n")
    };
    Gathered {
        lasting: joined(&[&forms, WORKFLOW, &instructions, environment.skills]),
        plain: joined(&[&instructions, environment.skills]),
        now: joined(&[
            &describe(environment),
            environment.repository,
            spec.as_deref().unwrap_or(""),
        ]),
        left_out,
    }
}

/// What is a session's own in the context, `fresh`, going on from `session` with what it did
/// before: a resumed run, or a saved session opened in a lane of its own.
pub(crate) fn resumed(fresh: &str, session: &Session, root: &Path) -> String {
    match session.turns.is_empty() {
        true => fresh.to_string(),
        false => format!("{fresh}\n\n{}", earlier(session, root)),
    }
}

/// What a model must know of a Windows shell: which it is, and how it names a file.
const SHELL: &str = if cfg!(windows) {
    " (commands run in the bash of Git for Windows: write a path as C:/dir/file)"
} else {
    ""
};

/// How a model looks at a picture (B13), said where it reads what it works with: said among the words on
/// `bash` alone, half of those tried wrote a program to read the text off one.
const LOOK: &str = "Pictures and PDFs: `cat` shows you one, or several at once, as large as you can \
    see it, a long page in parts: look yourself, with no OCR, no cropping and no conversion\n";

/// The `<environment>` block. The shell is said here on Windows alone ([`SHELL`]): the `bash`
/// tool's own description names it.
fn describe(environment: &Environment) -> String {
    let scripts: Vec<&str> = (environment.runtimes.iter().copied())
        .filter(|name| *name != SEARCH)
        .collect();
    let mut runtimes = match scripts.as_slice() {
        [] => String::new(),
        found => format!(
            "Runtimes: {} (for a script: use whichever makes the job simplest)\n",
            found.join(", ")
        ),
    };
    runtimes.push_str(match environment.runtimes.contains(&SEARCH) {
        true => "Search: `rg`\n",
        false => "Search: `grep` (`rg` is not installed)\n",
    });
    runtimes.push_str(LOOK);
    format!(
        "<environment>\nWorking directory: {} (the workspace root)\n\
         System: {} {}{SHELL}\n{runtimes}Date: {} (UTC)\nMode: {}\n</environment>",
        written(environment.root),
        std::env::consts::OS,
        std::env::consts::ARCH,
        crate::clock::date(environment.now),
        environment.mode,
    )
}

/// The runtimes found in the directories of `path` (a `PATH`), looked up without running
/// anything (ARCHITECTURE.md B2): a program there that can be run.
pub(crate) fn runtimes(path: &std::ffi::OsStr) -> Vec<&'static str> {
    let dirs: Vec<PathBuf> = std::env::split_paths(path).collect();
    (RUNTIMES.into_iter())
        .filter(|name| dirs.iter().any(|dir| runnable(dir, name)))
        .collect()
}

#[cfg(unix)]
fn runnable(dir: &Path, name: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(dir.join(name))
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// As above: a program by its extension. The store's folder holds stand-ins, which open the store
/// where the program is not installed.
#[cfg(windows)]
fn runnable(dir: &Path, name: &str) -> bool {
    let store = (dir.file_name()).is_some_and(|dir| dir.eq_ignore_ascii_case("WindowsApps"));
    !store && dir.join(name).with_extension("exe").is_file()
}

/// The person's own instructions, then the project's from the repository root down to `root`,
/// each in its own block, capped, with nothing under `private`; and what of the project's was left
/// out.
fn instructions(root: &Path, private: &[PathBuf]) -> (String, Option<String>) {
    let home = tools::home();
    let mut blocks = vec![];
    if let Some(own) = instructions::personal(home.as_deref()) {
        blocks.push(instructions::block("personal_instructions", &own));
    }
    let project = instructions::project(root, private);
    if project.found.is_empty() {
        // Said, so the model does not walk the disk for a file that is not there.
        blocks.push(NONE_FOUND.to_string());
    }
    for found in &project.found {
        blocks.push(instructions::block("project_instructions", found));
    }
    (blocks.join("\n\n"), project.left_out())
}

/// What the context says when no project instruction file applies.
const NONE_FOUND: &str = "No project instructions: no AGENTS.md or CLAUDE.md from the repository's \
    root down to the working directory.";

/// What an earlier session asked and how each task ended, newest kept when it is long, and where
/// it ran when that is not `root`.
fn earlier(session: &Session, root: &Path) -> String {
    let mut left = PREVIOUS_LIMIT;
    let mut turns = vec![];
    for (number, turn) in session.turns.iter().enumerate().rev() {
        let answer = cut(turn.answer.trim(), ANSWER_LIMIT);
        let entry = format!(
            "{}. Task: {}\n   Ended: {}\n   Answer: {answer}",
            number + 1,
            goal(&turn.goal),
            turn.status
        );
        // Each entry is capped, so an older one may still fit after a newer did not.
        if entry.len() > left {
            continue;
        }
        left -= entry.len();
        turns.push(entry);
    }
    turns.reverse();
    let here = root.display().to_string();
    let place = match session.workspace.as_str() {
        "" => String::new(),
        dir if dir == here => format!("Its tasks ran in this workspace, {dir}.\n"),
        dir => format!(
            "Its tasks ran in {dir}, not in this workspace: what they changed is there, not here.\n"
        ),
    };
    format!(
        "<previous_session id=\"{}\">\nThis continues an earlier session. Its conversation was \
         not kept, only each task and how it ended; check the current state with the tools.\n\
         {place}{}\n</previous_session>",
        session.id,
        turns.join("\n")
    )
}

/// An earlier task as the context tells it: its `<stdin>` block left out, and capped.
fn goal(goal: &str) -> String {
    let asked = match goal.split_once("\n\n<stdin>\n") {
        Some((asked, _)) => format!("{} [with stdin, not kept here]", asked.trim()),
        None => goal.trim().to_string(),
    };
    match cut(&asked, GOAL_LIMIT) {
        kept if kept.len() < asked.len() => format!("{kept}…"),
        kept => kept.to_string(),
    }
}

/// At most `limit` bytes of `text`, cut on a character boundary.
pub(crate) fn cut(text: &str, limit: usize) -> &str {
    let end = (0..=limit.min(text.len()))
        .rev()
        .find(|at| text.is_char_boundary(*at));
    text.get(..end.unwrap_or(0)).unwrap_or_default()
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod tests;
