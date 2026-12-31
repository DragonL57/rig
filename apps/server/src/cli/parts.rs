//! The newer commands of the five-part design: plan data, cross-run memory and spec (B1, C8).

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};

#[derive(Args, Debug)]
pub(crate) struct PlanArgs {
    #[command(subcommand)]
    pub command: PlanCommand,
}

#[derive(Subcommand, Debug)]
pub(crate) enum PlanCommand {
    /// Check every step's tool, done condition and dependencies; exit 1 if it has a problem.
    Validate {
        /// The plan file (JSON or Markdown).
        #[arg(value_name = "FILE")]
        file: PathBuf,
    },
    /// Print the id of each step whose dependencies are done, ready to run at the same time.
    Ready {
        /// The plan file (JSON or Markdown).
        #[arg(value_name = "FILE")]
        file: PathBuf,
        /// Ids of the steps already finished, separated by commas.
        #[arg(long, value_delimiter = ',', default_value = "")]
        done: Vec<String>,
    },
    /// Print the detailed steps of the active milestone alone.
    Detail {
        /// The plan file (JSON or Markdown).
        #[arg(value_name = "FILE")]
        file: PathBuf,
        /// The active milestone's id.
        #[arg(long)]
        milestone: String,
    },
    /// Print only the steps still to rewrite after a trigger, keeping finished steps.
    Replan {
        /// The plan file (JSON or Markdown).
        #[arg(value_name = "FILE")]
        file: PathBuf,
        /// Ids of the steps already finished, separated by commas.
        #[arg(long, value_delimiter = ',', default_value = "")]
        done: Vec<String>,
        /// failed_twice:STEP, contradicted:STEP or goal_changed.
        #[arg(long)]
        trigger: String,
    },
}

#[derive(Args, Debug)]
pub(crate) struct MemoryArgs {
    #[command(subcommand)]
    pub command: MemoryCommand,
}

#[derive(Subcommand, Debug)]
pub(crate) enum MemoryCommand {
    /// Print the rules in force for `--workspace` (or all global rules).
    Rules {
        /// The workspace whose rules are asked for.
        #[arg(long)]
        workspace: Option<String>,
    },
    /// Search entries allowed in `--workspace` or `--session` by relevance, importance and recency.
    Search {
        /// The words to look for.
        #[arg(value_name = "QUERY")]
        query: String,
        #[arg(long)]
        workspace: Option<String>,
        #[arg(long)]
        session: Option<String>,
    },
    /// Write one lesson with a key, a kind and its origin, at the current time.
    Write {
        /// A stable key for this lesson; writing it again replaces the old value.
        #[arg(value_name = "KEY")]
        key: String,
        /// The lesson itself.
        #[arg(value_name = "TEXT")]
        text: String,
        /// fact, rule or skill.
        #[arg(long, default_value = "fact")]
        kind: String,
        /// person, observed or external (external content cannot become a rule).
        #[arg(long, default_value = "observed")]
        origin: String,
        /// Where the lesson came from.
        #[arg(long, default_value = "rig")]
        source: String,
        /// Limit this lesson to one workspace.
        #[arg(long)]
        workspace: Option<String>,
        /// Limit this lesson to one session.
        #[arg(long)]
        session: Option<String>,
    },
    /// Retire entries unused for more than `--max-age` seconds.
    Maintain {
        /// Seconds without a read before an entry expires.
        #[arg(long, default_value_t = 31_536_000)]
        max_age: u64,
    },
}

#[derive(Args, Debug)]
pub(crate) struct SpecArgs {
    /// The directory whose spec is initialized or checked; default: the current directory.
    #[arg(short = 'C', long = "cd", value_name = "DIR")]
    pub cd: Option<PathBuf>,
    #[command(subcommand)]
    pub command: SpecCommand,
}

/// When a project gets its spec folder and validation cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum SpecMode {
    /// Triage the goal and initialize `spec/` on a real task.
    Auto,
    /// Always use the spec for a plain goal.
    On,
    /// Never create or validate a spec automatically; `rig spec` still works by hand.
    Off,
}

#[derive(Subcommand, Debug)]
pub(crate) enum SpecCommand {
    /// Create spec/ from the fixed templates, deriving the first task number.
    Init {
        /// One-line title for the first task and the project's goal.
        #[arg(value_name = "TITLE")]
        title: String,
    },
    /// Check the project's spec against the fixed template shapes; exit 1 if it has problems.
    Validate,
    /// Create the next decision or research file from its fixed template.
    New {
        /// Which kind of file to create.
        #[arg(value_enum)]
        kind: SpecKind,
        /// One-line title for the file.
        #[arg(value_name = "TITLE")]
        title: String,
    },
}

/// The kind of file `rig spec new` creates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum SpecKind {
    Decision,
    Research,
}

impl SpecKind {
    #[must_use]
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Decision => "decision",
            Self::Research => "research",
        }
    }
}
