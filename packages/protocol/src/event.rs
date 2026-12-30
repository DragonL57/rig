//! What the server tells the interface happened, each in a session (a lane or an agent) or in
//! the server as a whole. Events are data the interface shows; none waits for an answer.

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The session's first row: the version and what it runs with.
    Header(Vec<String>),
    /// A quiet line; its rows are kept as they are.
    Note(String),
    Error(String),
    /// The mode changed: its name, `default` included.
    Mode(String),
    /// A task began, as the transcript shows it (`≋ ticks · tick 1` for a monitor's lines).
    TaskStarted(String),
    /// A call began: `call` is its id, the same on its result.
    Call {
        call: String,
        name: String,
        label: Label,
        on: WorksOn,
    },
    /// The call `call` ended, and how.
    Result {
        call: String,
        name: String,
        label: Label,
        outcome: Outcome,
    },
    /// One step under the call running (what an agent it started does). Live only: never saved
    /// with the session.
    Step(String),
    /// The model's reply as it is written, before it is said whole: what a growing answer is
    /// drawn from.
    Writing(Writing),
    /// The model's answer, or its words in a turn the task goes on from: when a reply was being
    /// written, its words whole.
    Answer(String),
    TaskEnded(End),
    /// A resumed session's tasks so far, oldest first.
    Earlier(Vec<Turn>),
    /// What is known of the session changed.
    Updated(Update),
    /// A session of the interface began.
    LaneStarted {
        id: String,
        name: String,
    },
    /// The session, a lane, ended: the interface lets it go, with its agents, and nothing more
    /// is said in it.
    LaneEnded,
    /// This directory's saved sessions, newest first, and how many older ones are left out.
    Saved(Vec<Saved>, usize),
    /// Show the session: it was opened, or asked for and open already.
    Show(String),
    /// The session started an agent.
    Started {
        id: String,
        name: String,
    },
    /// The agent was closed: it stays in the tree, dimmed.
    Closed,
    /// Tokens a model turn used, in and out: in an agent, one of its own; in a lane, one of its
    /// own or of its agents'.
    Spent(u64),
    /// What the session spent in all so far, its agents included: sent whole,
    /// never as a change, so nothing need track one.
    Total(Total),
    /// The lane's agents are gone: its conversation went back or began again, or new ones begin,
    /// those before them let go.
    AgentsCleared,
    /// Words put in the composer for the person to change and send (a rewound task).
    Prefill(String),
    /// The session's jobs, all of them, whenever they change.
    Jobs(Vec<JobRow>),
    /// What a job printed so far (a background command's output), as [`Command::JobOutput`]
    /// asked for it.
    ///
    /// [`Command::JobOutput`]: crate::Command::JobOutput
    JobOutput {
        job: String,
        text: String,
    },
    /// What waits in the lane: the person's words for the task running, their entries for after
    /// it, then what came back from the background (as the transcript will show it); `ready`
    /// when the lane waits for its next entry.
    Queue {
        ready: bool,
        steered: Vec<String>,
        queued: Vec<String>,
        background: Vec<String>,
    },
    /// The task running read what the person said to it: shown now as theirs.
    Steered(Vec<String>),
    /// Text for the person's clipboard (`/copy`): the clipboard is the person's, not the server's.
    Copy(String),
    /// The interface's work is over: the terminal is given back.
    Quit,
}

/// How a task ended.
#[derive(Debug, Clone, PartialEq)]
pub struct End {
    /// `done`, `no_data`, `exhausted`, `error`, `interrupted`.
    pub status: String,
    pub millis: u64,
    /// The model's turns, and how fast they were written, in tokens a second, where it is known.
    pub turns: u64,
    pub speed: Option<f64>,
    /// US dollars.
    pub cost: f64,
}

/// A reply as the model writes it. Pieces are sent at most a few times a frame, gathered where
/// they are read; a person who is shown them reads them as one text.
#[derive(Debug, Clone, PartialEq)]
pub enum Writing {
    /// More of its words, after what came before.
    More(String),
    /// More of what the model says of its reasoning, after what came before: it comes before
    /// the reply's words. The summary a host gives, never kept with the session.
    Thought(String),
    /// How far it is, as a host on the person's machine says it while it works.
    Pace(Pace),
    /// What came of it is void: the request is asked again, and its words come again.
    Again,
    /// It is not the task's: the model sums up the conversation, which came to its size, and what it
    /// writes is not shown.
    SummingUp,
    /// It could not be asked for, as `why` says, and is asked again in `millis`.
    Waits { why: String, millis: u64 },
    /// The reply is over. An [`Event::Answer`] with its words whole may come next; anything
    /// else leaves them as they were shown.
    Over,
}

/// How far a reply is, in tokens, and how fast it goes, in tokens a second once there is enough to
/// say it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pace {
    /// The prompt is read: `read` of its tokens so far, those the host's cache held among them.
    Reading {
        prompt: u64,
        read: u64,
        speed: Option<f64>,
    },
    /// The reply is written: its words, its reasoning or a call.
    Writing { speed: Option<f64> },
}

/// What a call does, in a few words, as the server that knows the tool says it: the verb while
/// it runs and once done, and its subject (`Running`/`Ran` `cargo test`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Label {
    pub doing: String,
    pub done: String,
    pub subject: String,
}

/// What a call works on, as data and as the model wrote it: for a reader that runs or opens it,
/// where a [`Label`] is only read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum WorksOn {
    /// A shell command, and the directory it names to run in (empty for the workspace).
    Command { command: String, directory: String },
    /// The files a patch names.
    Files(Vec<String>),
    #[default]
    Other,
}

/// Tokens and money, in all, with the main agent's last request size, the model's window and
/// rig's auto-compaction ceiling for the interface's live context fill.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Total {
    pub input_tokens: u64,
    /// Input tokens read from the provider's prompt cache.
    pub cached_tokens: u64,
    pub output_tokens: u64,
    /// US dollars.
    pub cost: f64,
    /// The last request's `input_tokens + output_tokens`, the tokens the model's window held.
    pub context_used: u64,
    /// The model's `limit.input` (`ModelEntry.context`), `0` when unknown.
    pub context_window: u64,
    /// Rig's auto-compaction ceiling in tokens (`0` when unknown).
    pub context_ceiling: u64,
}

/// How a call ended, as the interface shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done {
        report: String,
        /// What only the person reads under the call (an edit's diff); empty for none.
        shown: String,
        pictures: Vec<Picture>,
    },
    /// The model is told why; `declined` when the person refused the call.
    Failed {
        why: String,
        declined: bool,
        pictures: Vec<Picture>,
    },
}

/// A picture the model was given to see, for an interface that draws one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// `image/png`, `image/jpeg`.
    pub media_type: String,
    /// Its file, in base64.
    pub data: String,
}

/// A task of a session as the transcript shows it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    /// What was asked, as shown.
    pub goal: String,
    pub answer: String,
    pub status: String,
}

/// A change to a session's facts; a field left `None` stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Update {
    pub title: Option<String>,
}

/// A saved session, as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub id: String,
    /// Its title, else its first task.
    pub title: String,
    /// When it ran and how many tasks it has (`2 h ago · 4 tasks`).
    pub meta: String,
}

/// What kind of job a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    Monitor,
    Schedule,
    /// A command `bash` runs in the background.
    Shell,
}

/// A job as the list under the composer shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRow {
    pub id: String,
    pub name: String,
    pub kind: JobKind,
    /// Its command, or its cron and prompt.
    pub detail: String,
    /// A monitor's or a background command's deadline, milliseconds since the epoch.
    pub until_at: Option<u64>,
    /// A schedule's next run, as a clock shows it (`14:05`).
    pub next: Option<String>,
    /// Checks a monitor ran.
    pub events: usize,
    /// How a background command or a monitor ended, while it is still listed after; `None`
    /// while it runs.
    pub ended: Option<JobEnd>,
}

/// How a background command or a monitor ended (`Exit code: 1`, `Stopped: by the person`,
/// `met after 4 checks (32 s)`), and whether that is a failure, a stop among them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobEnd {
    pub how: String,
    pub failed: bool,
}
