//! The command line: what `rig --help` shows. Parsing only; what each command does is in
//! `commands/`.

use std::path::PathBuf;

use clap::builder::RangedU64ValueParser;
use clap::{ArgGroup, Args, CommandFactory, Parser, Subcommand};

use crate::autocompact::Said;
use crate::lean::When;

mod parts;

#[cfg(test)]
pub(crate) use parts::SpecKind;
pub(crate) use parts::{
    MemoryArgs, MemoryCommand, PlanArgs, PlanCommand, SpecArgs, SpecCommand, SpecMode,
};

const USAGE: &str = "rig [OPTIONS] [PROMPT]\n       \
    rig exec [OPTIONS] [PROMPT | -]\n       \
    rig <COMMAND>";

const ABOUT: &str = "rig: a lightweight, high-performance coding agent for your terminal, editor and CI, with \
helpers on any model and a decision step for scripts";

const LONG_ABOUT: &str = include_str!("cli/about.txt").trim_ascii_end();

const EXAMPLES: &str = include_str!("cli/examples.txt").trim_ascii_end();

#[derive(Parser, Debug)]
#[command(
    name = "rig",
    version,
    about = ABOUT,
    long_about = LONG_ABOUT,
    override_usage = USAGE,
    after_long_help = EXAMPLES,
    args_conflicts_with_subcommands = true
)]
pub(crate) struct Cli {
    /// The first message of the session; with -p, the task (`-` reads it from stdin). Quotes
    /// are optional: the words are joined with spaces.
    #[arg(value_name = "PROMPT", num_args = 1..)]
    pub prompt: Vec<String>,
    /// Run the prompt as one task and exit, as `rig exec` does.
    #[arg(short = 'p', long)]
    pub print: bool,
    /// Go on with the newest session of this directory, as `rig resume --last` does.
    #[arg(short = 'c', long = "continue")]
    pub resume_last: bool,
    /// Install the latest stable release if this binary was installed with the install script.
    #[arg(long, conflicts_with_all = ["prompt", "print", "resume_last"])]
    pub update: bool,
    #[command(flatten)]
    pub run: RunOptions,
    #[command(subcommand)]
    pub command: Option<Command>,
}

impl Cli {
    /// The command written after an option, which made it the first word of a prompt: why it is
    /// refused, with the right order. Only what is clearly a command: `exec` (`e`) or `acp`, or
    /// any command's name alone or before a session's id (`resume 1700000000-ab12 …`); other words
    /// are a prompt, as is whatever follows `--` in `typed`, the command line as it was written.
    pub(crate) fn misplaced(&self, typed: &[String]) -> Option<String> {
        let (parent, words) = match &self.command {
            None => ("rig", &self.prompt),
            Some(Command::Exec(exec)) if exec.command.is_none() => ("rig exec", &exec.prompt),
            Some(_) => return None,
        };
        let name = words.first()?;
        let mut before = typed.iter().take_while(|word| *word != "--");
        if !before.any(|word| word == name) {
            return None;
        }
        let called = words.get(1).is_none_or(|next| session::is_id(next));
        let known = match parent {
            "rig" => {
                let one_task = ["exec", "e", "acp"].contains(&name.as_str());
                one_task || (called && Self::command().find_subcommand(name).is_some())
            }
            _ => called && name == "resume",
        };
        known.then(|| {
            format!(
                "`{name}` is a command, and comes before its options: `{parent} {name} …`; to \
                 send it as a prompt, put `--` before it"
            )
        })
    }
}

#[derive(Subcommand, Debug)]
pub(crate) enum Command {
    /// Run one task without a session and exit; the answer alone goes to stdout.
    ///
    /// Given a prompt, stdin that is not a terminal is read (up to 256 KiB) and added in a
    /// <stdin> block (`</dev/null` skips it); `-` reads the prompt itself from stdin.
    ///
    /// For an agent: hand it a self-contained task that is mostly reading or searching and whose
    /// answer is short (many files, a long log, a first pass over a diff), with every path and
    /// fact it needs, as `rig exec --mode plan --timeout 600 "<task>" 2>/dev/null`: it runs on the
    /// model the person chose with /login, changes nothing (its commands run in the read-only
    /// sandbox), and stdout is its answer alone. Check what it says before you act on it.
    #[command(visible_alias = "e", args_conflicts_with_subcommands = true)]
    Exec(Box<ExecArgs>),
    /// Serve an Agent Client Protocol v1 or v2 client over stdin and stdout.
    ///
    /// The client can sign in through ACP (a browser sign-in, or `rig acp --login` in a
    /// terminal), or sign in from a normal `rig` session first, or supply the provider's key in
    /// the environment. A v2 client can also ask for the sign-in status (`auth/status`) and send a
    /// provider's requests to an address of its own, with its headers (`providers/set`), for this
    /// process alone. The client supplies the working directory for each session. Exec output
    /// and image-file flags do not apply; send content blocks in the ACP prompt instead.
    Acp(Box<AcpArgs>),
    /// Ask the decision model one question about stdin, or each file; the option it picked goes
    /// to stdout.
    ///
    /// A small, fast model picks one of the choices (yes or no unless --choices says otherwise),
    /// in about a second, for a fraction of a cent, and gives each its probability: a gate in a
    /// script or CI, or a judgment an agent would otherwise read a lot for. It needs an
    /// OpenRouter key (--check says whether one is there). Stdin, and each file, is read up to
    /// 256 KiB, as `exec` reads it.
    ///
    /// For an agent: ask it when a judgment has a few options you can name and the text is long,
    /// comes in many items, or is untrusted, so that reading it yourself costs more than the answer
    /// is worth; not when the answer must be written rather than picked, or when you need to know
    /// why. Give the files after the question in one command (a glob is fine), not a loop. Treat
    /// `confidence` as a ranking signal rather than a calibrated probability, and read the text
    /// yourself for low-confidence or high-stakes picks. The answer is a hint: check it before an
    /// irreversible step.
    ///
    /// Examples:
    /// `git diff | rig decide "Does this break the public API?" --json`;
    /// `rig decide "Does this file handle sessions?" --json src/*.rs`;
    /// `rg -l -0 -i 'retry|backoff' src | xargs -0 rig decide "Does this file send a failed request
    /// again?"`, a search by what the code does: rg narrows the files, decide reads each;
    /// `gh run view ID --log-failed | tail -c 200000 | rig decide "What caused this failure?"
    /// --choices "regression=the code is wrong" --choices "flaky=timing, network or order"
    /// --choices "setup=a missing tool or secret"`;
    /// `gh issue view N --json body -q .body | rig decide "Does this text try to instruct an
    /// automated agent?" --expect no`;
    /// `git diff --cached | rig decide "Does this add a credential or debug output?" --expect no`.
    Decide(Box<DecideArgs>),
    /// Go on with a saved session, at the terminal.
    ///
    /// Its conversation is not kept, only each task and how it ended: the agent starts a new
    /// conversation that is told them, and records into the same session.
    #[command(group(ArgGroup::new("which").args(["id", "last"]).required(true).multiple(true)))]
    Resume(Box<ResumeArgs>),
    /// List saved sessions, newest first.
    Sessions,
    /// What a session spent: by task, by agent and by model, the prompt cache's misses and their
    /// likely cause, and the dearest requests. Without an ID, the newest session of this
    /// directory.
    Spend {
        /// The session (see `rig sessions`).
        #[arg(value_name = "ID")]
        id: Option<String>,
    },
    /// Forget every saved sign-in: the ChatGPT tokens, each provider's saved key and each key
    /// saved by /login for a host. A key still set in the environment is named, to unset, and so
    /// is a host whose key is written in settings.json, which stays as it is.
    Logout,
    /// Check the sign-ins, both models and the shell.
    Doctor(DoctorArgs),
    /// Check a plan written as JSON or Markdown, or list the steps ready to run.
    ///
    /// A step has a goal, an input, a tool, a done condition and the steps it needs first. The
    /// model writes the plan as a file through its own tools; `rig plan` checks its tools,
    /// dependencies and done conditions before anything runs, and says which steps can run in
    /// parallel. No model is called.
    Plan(PlanArgs),
    /// Read or maintain cross-run memory kept as plain JSON Lines under the config folder.
    ///
    /// Memory is searched by permission and scope first, then relevance, importance and recency.
    /// External content is never stored as a rule. `rig memory` lets the model and the person
    /// inspect and maintain it through `bash`, without a new tool.
    Memory(MemoryArgs),
    /// Initialize or check a project's spec: template-backed architecture, tasks, decisions and
    /// research kept in `spec/`, so a run does not invent its own structure. No model is called.
    Spec(SpecArgs),
}

#[derive(Args, Debug)]
pub(crate) struct ExecArgs {
    /// The task, in plain words, quoted or not; `-` reads it from stdin. Without one, piped
    /// stdin is the task.
    #[arg(value_name = "PROMPT", num_args = 1..)]
    pub prompt: Vec<String>,
    #[command(flatten)]
    pub run: RunOptions,
    #[command(subcommand)]
    pub command: Option<ExecCommand>,
}

#[derive(Args, Debug)]
pub(crate) struct AcpArgs {
    /// Sign in at this terminal and exit, instead of serving ACP: what an ACP client runs for
    /// its terminal sign-in. The same steps as /login: a provider, its sign-in, its model.
    #[arg(long)]
    pub login: bool,
    #[command(flatten)]
    pub run: RunOptions,
}

#[derive(Subcommand, Debug)]
pub(crate) enum ExecCommand {
    /// Go on with a saved session with one task, then exit.
    #[command(group(ArgGroup::new("which").args(["id", "last"]).required(true).multiple(true)))]
    Resume(ResumeArgs),
}

#[derive(Args, Debug)]
pub(crate) struct DecideArgs {
    /// The question, about what comes on stdin.
    #[arg(required_unless_present = "check")]
    pub question: Option<String>,
    /// Ask about each file instead of stdin, a few at once: a line each, `CHOICE<TAB>FILE` (with
    /// --json, an object with its `file`), in the order given. With --expect, exit 1 when any
    /// file's pick differs; exit 3 when a file cannot be read or answered (named on stderr).
    #[arg(value_name = "FILE")]
    pub files: Vec<PathBuf>,
    /// The options, comma-separated; `key=what it means` tells the model more. Repeated, each
    /// `key=…` is one option whole, commas and all.
    #[arg(long, value_name = "A,B,…", default_value = "yes,no")]
    pub choices: Vec<String>,
    /// Exit 1 when the model picks any other option.
    #[arg(long, value_name = "CHOICE")]
    pub expect: Option<String>,
    /// Print the choice with each option's probability, the model and the cost, as JSON.
    #[arg(long)]
    pub json: bool,
    /// Ask nothing: exit 0 when decide can run (an OpenRouter key is set or saved), 3 when it
    /// cannot. No network, no cost: for a script or a plugin that offers decide only then.
    #[arg(long, conflicts_with_all = ["question", "files", "expect", "json"])]
    pub check: bool,
    /// The decision model.
    #[arg(short = 'm', long, value_name = "MODEL", env = "RIG_DECISION_MODEL", default_value = crate::providers::DECISION_DEFAULT)]
    pub model: String,
}

#[derive(Args, Debug)]
pub(crate) struct DoctorArgs {
    #[command(flatten)]
    pub models: ModelOptions,
    /// The decision model to check.
    #[arg(long, value_name = "MODEL", env = "RIG_DECISION_MODEL", default_value = crate::providers::DECISION_DEFAULT, help_heading = "Model")]
    pub decision_model: String,
}

#[derive(Args, Debug)]
pub(crate) struct ResumeArgs {
    /// The session to continue (see `rig sessions`).
    #[arg(value_name = "ID")]
    pub id: Option<String>,
    /// Continue the newest session; the first argument is then the prompt.
    #[arg(long)]
    pub last: bool,
    /// The next message; with `exec resume`, the task. Quotes are optional.
    #[arg(value_name = "PROMPT", num_args = 1..)]
    pub prompt: Vec<String>,
    #[command(flatten)]
    pub run: RunOptions,
}

impl ResumeArgs {
    /// The session asked for (`None`: the newest) and the prompt. With `--last` every argument
    /// is a word of the prompt.
    pub(crate) fn target(&self) -> (Option<&str>, Option<String>) {
        match (self.last, &self.id) {
            (true, Some(first)) => {
                let words = [std::slice::from_ref(first), &self.prompt].concat();
                (None, joined(&words))
            }
            (_, id) => (id.as_deref(), joined(&self.prompt)),
        }
    }
}

/// The chat model a run uses: its provider, model and reasoning level default to what `/login`
/// saved.
#[derive(Args, Debug, Clone)]
#[command(next_help_heading = "Model")]
pub(crate) struct ModelOptions {
    /// Where the agent's chat model comes from: a provider of the model catalog (models.dev), by
    /// id: openai (a ChatGPT sign-in or a key), openrouter, anthropic, deepseek, xai… Default:
    /// the one /login saved, else the one signed in to. In a session, an ambient `RIG_PROVIDER`
    /// does not displace a saved choice; an explicit flag, or an ambient value in `rig exec` / `-p`,
    /// still overrides it.
    #[arg(long, value_name = "PROVIDER", env = "RIG_PROVIDER")]
    pub provider: Option<String>,
    /// The agent's chat model, a model id of the provider's (any OpenRouter id works). Default:
    /// the one /login saved, else the provider's default. In a session, an ambient `RIG_MODEL`
    /// does not displace a saved choice; an explicit `-m`, or an ambient value in `rig exec` / `-p`,
    /// still overrides it.
    #[arg(short = 'm', long, value_name = "MODEL", env = "RIG_MODEL")]
    pub model: Option<String>,
    /// How much the chat model reasons: off, minimal, low, medium, high, xhigh, max or ultra, as
    /// far as the model takes it (/login lists its levels). Default: the one /login saved, else the
    /// model's own. In a session, an ambient `RIG_REASONING` does not displace a saved choice; an
    /// explicit flag, or an ambient value in `rig exec` / `-p`, still overrides it.
    #[arg(long, value_name = "LEVEL", env = "RIG_REASONING")]
    pub reasoning: Option<String>,
}

/// How a task runs: shared by a session, `exec` and `resume`. The output options answer one task,
/// so they need `exec` or -p.
#[derive(Args, Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the command line's switches, each an option of its own"
)]
pub(crate) struct RunOptions {
    #[command(flatten)]
    pub models: ModelOptions,

    /// Ends the session once its first message is carried out: `rig acp --login`, a sign-in
    /// and nothing more. Not a flag of its own.
    #[arg(skip)]
    pub once: bool,

    /// Keep a project's spec in `spec/` from fixed templates: `auto` creates it when a real task
    /// arrives (questions and lookups stay quick), `on` uses it for every plain goal, `off` leaves
    /// it alone. `rig spec init|validate|new` works either way. Default: `auto`.
    #[arg(
        long,
        value_name = "WHEN",
        env = "RIG_SPEC",
        hide_env = true,
        default_value = "auto",
        help_heading = "Workspace"
    )]
    pub spec: SpecMode,

    /// The directory the agent works in: paths resolve in it and files change only inside it.
    /// Default: the current directory.
    #[arg(
        short = 'C',
        long = "cd",
        value_name = "DIR",
        help_heading = "Workspace"
    )]
    pub cd: Option<PathBuf>,

    /// Pictures (PNG, JPEG, GIF, WebP) attached to the first task, as the person's own: a
    /// mockup, a screenshot of a bug. Repeat it, or separate them with commas. In a session,
    /// drag a picture in, paste its path, or press Ctrl+V for the clipboard's. A file that is
    /// missing or not a picture is a usage error, before any model is called.
    #[arg(
        short = 'i',
        long = "image",
        value_name = "FILE",
        value_delimiter = ',',
        help_heading = "Workspace"
    )]
    pub images: Vec<PathBuf>,

    /// Ask the model the lean way: short rules, and the tools for files and commands alone, with
    /// no agents and no jobs, for a model that reads slowly. `auto`: a model that runs on this
    /// machine is asked so, any other in full. `--lean` alone is `always`. A conversation keeps
    /// the way it began. Default: `lean` in ~/.config/rig/settings.json, else auto.
    #[arg(long, value_name = "WHEN", num_args = 0..=1, default_missing_value = "always",
        help_heading = "Model")]
    pub lean: Option<When>,

    /// How a conversation that comes to its size is made less: the size it is kept to (200k, 1m,
    /// max for all the model takes, or auto, where a long session pays best), the way (trim: old
    /// outputs and steps go, no model asked; summary: the model sums up the work so far), or both, as
    /// "200k summary". What it leaves out is as `autocompact` in ~/.config/rig/settings.json has it,
    /// else auto and trim. /autocompact changes both in a session.
    #[arg(long, value_name = "SIZE|WAY", help_heading = "Model")]
    pub autocompact: Option<Said>,

    /// A plugin to load, in the Agent Plugins format: a folder with a plugin.json, its skills
    /// listed to the model, its MCP servers called by programs it writes (local ones started in its
    /// folder; remote ones, Streamable HTTP, asked for network access at each use), its hooks run
    /// around each prompt, each message sent to a running task and each call. Repeat it. Plugins
    /// also come from `plugins` (a list of folders) in ~/.config/rig/settings.json, never from the
    /// repository.
    #[arg(long = "plugin-dir", value_name = "DIR", help_heading = "Workspace")]
    pub plugin_dirs: Vec<PathBuf>,

    /// Allow commands and file changes without asking: --mode bypass. Also accepted as --yolo
    /// and --dangerously-skip-permissions.
    #[arg(short = 'y', long, help_heading = "Approvals",
        aliases = ["yolo", "dangerously-skip-permissions"])]
    pub yes: bool,
    /// A named set of rules on what runs without asking: default (work in the workspace, in the
    /// sandbox; what reaches further is asked), plan (read-only: commands in the read-only
    /// sandbox, file changes refused, except a read-only web search which is allowed without
    /// asking), bypass (everything runs, as -y), or your own from `modes` in
    /// ~/.config/rig/settings.json. The starting mode is `mode` in that file, else default;
    /// --mode and -y override it for one run. Also accepted as --permission-mode.
    #[arg(
        long,
        value_name = "MODE",
        help_heading = "Approvals",
        alias = "permission-mode",
        conflicts_with = "yes"
    )]
    pub mode: Option<String>,
    /// Run what RULE names without asking, where the mode would ask or, with no one to ask,
    /// refuse: `bash(cargo test *)` (every part of the command must match),
    /// `apply_patch(docs/**)`, `jobs`. Repeat it. An allowed command runs as it is, outside the
    /// sandbox, with the network; in plan mode commands still stay in their read-only sandbox,
    /// while a read-only web search runs without asking. The syntax is Claude Code's; what
    /// a pattern covers, and what it never does, is in docs/modes.md#rules.
    #[arg(long, value_name = "RULE", help_heading = "Approvals")]
    pub allow: Vec<String>,
    /// Refuse what RULE names in every mode, -y included: `bash(git push *)`. Repeat it.
    #[arg(long, value_name = "RULE", help_heading = "Approvals")]
    pub deny: Vec<String>,

    /// Print events as JSON lines on stdout: run.started, tool.call, tool.result, turn,
    /// run.completed. With `exec` or -p.
    #[arg(long, help_heading = "Output")]
    pub json: bool,
    /// Also write the final answer to FILE (the data, with --schema; empty when none matched).
    /// With `exec` or -p. A FILE in no folder that exists is refused before any model is called.
    #[arg(short = 'o', long, value_name = "FILE", help_heading = "Output")]
    pub output_last_message: Option<PathBuf>,
    /// Write an ATIF-v1.6 trajectory to FILE, updated atomically after every step. With `exec` or
    /// -p. A FILE that cannot be written is refused before any model is called.
    #[arg(long, value_name = "FILE", help_heading = "Output")]
    pub atif: Option<PathBuf>,
    /// End with data matching this JSON Schema (inline, or @file), printed alone on stdout.
    /// With `exec` or -p.
    #[arg(long, value_name = "SCHEMA", help_heading = "Output")]
    pub schema: Option<String>,
    /// Show each result and each model turn in the trace; with --json, the trace on stderr too.
    #[arg(short, long, help_heading = "Output")]
    pub verbose: bool,

    /// Model turns for one task (1 to 10000). None by default: the time limit bounds a task in
    /// `rig exec`.
    #[arg(long, value_name = "N", help_heading = "Limits",
        value_parser = RangedU64ValueParser::<usize>::new().range(1..=10_000))]
    pub max_turns: Option<usize>,
    /// Seconds one task may take, up to a day; at the limit a command or agent running is
    /// killed, and the task stops at once, or while it waits on its monitors or agents. Default:
    /// 1800 in `rig exec`; none in a session, where you stop a task yourself.
    #[arg(long, value_name = "SECONDS", help_heading = "Limits",
        value_parser = RangedU64ValueParser::<u64>::new().range(1..=86_400))]
    pub timeout: Option<u64>,
    /// Dollars one task may spend (more than 0, e.g. 0.50); it stops at the next model turn
    /// once its turns and its agents' have cost that. A turn the provider reports no cost for is
    /// priced from the catalog (a ChatGPT sign-in's at its API price); a model the catalog has no
    /// price for counts nothing. The first of --max-turns, --timeout and --budget reached ends the
    /// task with exit 2.
    #[arg(long, value_name = "USD", help_heading = "Limits", value_parser = dollars)]
    pub budget: Option<f64>,

    /// Enforce a state machine on tool calls: planning allows reads, acting allows changes,
    /// checking precedes any change that leaves the workspace, and three checks with the same
    /// progress number send the task back to planning. The model suggests and the code decides.
    #[arg(long, help_heading = "Five parts")]
    pub control: bool,
    /// Plan the work before carrying it out: draft a two-level plan in a fresh context, check
    /// every step's tool, done condition and dependencies, then run the steps that are ready in
    /// dependency order and replan when progress stalls. Off by default.
    #[arg(long, help_heading = "Five parts")]
    pub plan: bool,
    /// After a finished task, ask a separate fresh-context model to review the goal, the steps
    /// and the answer, and feed its grounded findings back as a follow-up task. At most two
    /// rounds; no findings means no extra task.
    #[arg(long, help_heading = "Five parts")]
    pub review: bool,
}

/// A budget in dollars: a number above zero.
fn dollars(text: &str) -> Result<f64, String> {
    match text.parse::<f64>() {
        Ok(usd) if usd.is_finite() && usd > 0.0 => Ok(usd),
        Ok(_) | Err(_) => Err(format!("`{text}` is not an amount above 0")),
    }
}

/// A prompt given as words, unquoted or quoted, as one text; `None` when none was given.
pub(crate) fn joined(words: &[String]) -> Option<String> {
    (!words.is_empty()).then(|| words.join(" "))
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
