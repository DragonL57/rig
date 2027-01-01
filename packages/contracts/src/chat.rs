//! The chat-model port: a conversation and the tools on offer in, the model's next message out.
//! The conversation is typed here, not in any provider's wire format: an adapter maps it.

use serde_json::Value;

use crate::pace::{Pace, Rate};
use crate::tool::{Image, Seen, ToolSpec};

/// One message of a conversation.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The standing instructions.
    System(String),
    User(String),
    /// What the model said: text, tool calls, or both.
    Assistant {
        text: Option<String>,
        calls: Vec<ToolCall>,
        /// What the provider asked to have sent back with this turn, as it gave it, opaque to
        /// everyone else: a model's reasoning, sealed, that it would otherwise lose between turns.
        /// Each value names, in its `model` field, the model it goes back to: no provider sends
        /// another model's, so after a switch of model the agent lets them go.
        carried: Vec<Value>,
    },
    /// What a tool call returned, for the call with `id`: what the model reads of it, and what it
    /// sees; `failed` when it did nothing useful.
    ToolResult {
        id: String,
        content: String,
        seen: Vec<Seen>,
        failed: bool,
    },
    /// A picture the person attached to their message. `caption`, sent beside it, says what it
    /// is (its name, its size).
    Image {
        caption: String,
        image: Image,
    },
}

impl Message {
    /// What the person said, if this is their message: a conversation's first words name it to a
    /// provider that keeps one's requests together (a session, a prompt cache's key).
    #[must_use]
    pub fn said(&self) -> Option<&str> {
        match self {
            Self::User(said) => Some(said),
            Self::System(_)
            | Self::Assistant { .. }
            | Self::Image { .. }
            | Self::ToolResult { .. } => None,
        }
    }

    /// What it gave to see beside its words, if it is a call's result.
    #[must_use]
    pub fn seen(&self) -> &[Seen] {
        if let Self::ToolResult { seen, .. } = self {
            return seen;
        }
        &[]
    }
}

/// The model asking to use a tool.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// The arguments as the model wrote them: an object (the text itself for a text tool), or
    /// the text itself when they did not parse.
    pub arguments: Value,
}

/// The model's next message, and what it cost.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Completion {
    pub text: Option<String>,
    pub calls: Vec<ToolCall>,
    /// What goes back with this turn (`Message::Assistant::carried`).
    pub carried: Vec<Value>,
    /// The model's reasoning as readable text, when the host gives it so; a host reads `carried`,
    /// and may drop it once a user message follows.
    pub thought: Option<String>,
    /// Why the model would not answer, in its own words, where the host says it apart from the
    /// text.
    pub refusal: Option<String>,
    pub usage: Usage,
    pub ending: Ending,
}

/// How a completion ended.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Ending {
    /// The model ended it.
    #[default]
    Whole,
    /// The model's output limit cut it off: its text, or a call's arguments, may stop midway.
    Cut,
}

impl Completion {
    /// The completion as a message to append to the conversation.
    pub fn message(&self) -> Message {
        Message::Assistant {
            text: self.text.clone(),
            calls: self.calls.clone(),
            carried: self.carried.clone(),
        }
    }
}

/// What one completion took.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    /// The model that answered, as the provider names it.
    pub model: String,
    /// US dollars.
    pub cost: f64,
    /// How long the completion took.
    pub millis: u64,
    /// How fast it went; `None` where nothing of it was seen to arrive.
    pub pace: Option<Pace>,
    pub input_tokens: u64,
    /// Input tokens read from the provider's prompt cache: counted in `input_tokens` too.
    pub cached_tokens: u64,
    /// Input tokens written to the provider's prompt cache, where it bills them apart (at more
    /// than the input's price): counted in `input_tokens` too.
    pub written_tokens: u64,
    pub output_tokens: u64,
    /// Of `output_tokens`, the model's reasoning, where the provider counts it apart; `None` where
    /// it does not (a trajectory then cannot split what the model wrote from what it thought).
    pub reasoning_tokens: Option<u64>,
    /// Who served the completion, where a router says it (the host behind it);
    /// empty where the host serves it itself.
    pub provider: String,
}

impl Usage {
    /// The clock's word of the reply, where some of it was seen to arrive: its first piece
    /// `first_ms` after it was asked for, all of it in `written_ms` from there. `unseen` tokens
    /// were written before that piece (a reasoning the host keeps to itself). The speed a host says
    /// itself stands.
    pub fn clocked(&mut self, seen: Option<(u64, u64)>, unseen: u64) {
        let Some((first_ms, written_ms)) = seen else {
            return;
        };
        let pace = self.pace.get_or_insert_default();
        pace.first_ms = first_ms;
        if pace.writing.is_empty() {
            pace.writing = Rate {
                tokens: self.output_tokens.saturating_sub(unseen),
                millis: written_ms,
            };
        }
    }
}

/// What a model spent over a run: its calls' usage, summed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spend {
    /// The model that answered last, as its provider names it.
    pub model: String,
    pub calls: u64,
    pub cost: f64,
    pub millis: u64,
    /// What of the prompts was read, and what was written, where how fast is known.
    pub reading: Rate,
    pub writing: Rate,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

impl Spend {
    /// One more call's usage. An answer that names no model keeps the one before.
    pub fn add(&mut self, usage: &Usage) {
        if !usage.model.is_empty() {
            self.model.clone_from(&usage.model);
        }
        self.calls += 1;
        self.cost += usage.cost;
        self.millis += usage.millis;
        let pace = usage.pace.unwrap_or_default();
        self.reading.add(pace.reading);
        self.writing.add(pace.writing);
        self.input_tokens += usage.input_tokens;
        self.cached_tokens += usage.cached_tokens;
        self.output_tokens += usage.output_tokens;
    }

    /// Add what another run spent (an agent this one started): its turns and tokens count here.
    pub fn absorb(&mut self, other: &Spend) {
        if self.model.is_empty() {
            self.model.clone_from(&other.model);
        }
        self.calls += other.calls;
        self.cost += other.cost;
        self.millis += other.millis;
        self.reading.add(other.reading);
        self.writing.add(other.writing);
        self.input_tokens += other.input_tokens;
        self.cached_tokens += other.cached_tokens;
        self.output_tokens += other.output_tokens;
    }
}

/// Why no completion came back.
#[derive(Debug, Clone, PartialEq)]
pub enum ChatError {
    /// The model could not be reached or refused the call (network, key, quota).
    Unavailable(String),
    /// The host refused the request for what is in it: as it is, it would be refused again.
    Refused(String),
    /// It answered, but not with something usable.
    Invalid(String),
    /// The conversation is longer than the model takes: a shorter one may be asked again.
    TooLong(String),
    /// The task was stopped, `why`, in the middle of the reply: what the reply had said by then.
    Stopped { why: String, said: String },
}

impl std::fmt::Display for ChatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(message)
            | Self::Refused(message)
            | Self::Invalid(message)
            | Self::TooLong(message)
            | Self::Stopped { why: message, .. } => f.write_str(message),
        }
    }
}

impl std::error::Error for ChatError {}

/// One request: the conversation so far and the tools the model may call.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub conversation: &'a [Message],
    /// Offered on every request, so the conversation's earlier calls stay valid.
    pub tools: &'a [ToolSpec],
    /// Which of them it may call now.
    pub calling: Calling<'a>,
    /// The latest moment the caller still wants an answer; `None`: the provider's own limit.
    pub deadline: Option<std::time::Instant>,
    /// The task it is part of: a provider that routes a task's requests to where its cache is
    /// keeps them together by it.
    pub task: TaskId,
    /// The first `n` messages of `conversation` are the preceding request's, and what follows is
    /// an instruction or new turns about them: keep the preceding request's cache marks on those
    /// `n` messages, so the shared prefix is byte-identical and only what was added is prefilled.
    pub preserve_prefix: Option<usize>,
    /// Where the reply's words go as the model writes them, before the completion is whole:
    /// [`Unread`] when nobody reads them.
    pub words: &'a dyn Words,
}

impl<'a> Request<'a> {
    /// The rules it opens with, the same in every session: a host that keeps its cache by a name is
    /// given one of these (C4).
    #[must_use]
    pub fn rules(&self) -> Option<&str> {
        let first = self.conversation.first()?;
        if let Message::System(rules) = first {
            return Some(rules);
        }
        None
    }

    /// `conversation` asked on its own: no tool, deadline, level or task, nobody reading along.
    #[must_use]
    pub fn of(conversation: &'a [Message]) -> Self {
        Self {
            conversation,
            tools: &[],
            calling: Calling::Any,
            deadline: None,
            task: TaskId::NONE,
            preserve_prefix: None,
            words: &Unread,
        }
    }
}

/// The reply's words as they arrive, for whoever shows them while the model writes (P1): its
/// answer's text, and the summary of its reasoning where the host gives one in words, never its
/// calls or a sealed reasoning. A provider that reads its reply whole says nothing here; the
/// completion stays what the request comes to.
pub trait Words: Send + Sync {
    /// More of the reply's text, after what came before.
    fn more(&self, text: &str);
    /// More of what the model says of its reasoning, after what came before: it comes before the
    /// words of the same reply.
    fn thought(&self, text: &str);
    /// What came of the reply so far is void: the request is asked again from its start (a
    /// retry, a refresh), and its words come again.
    fn again(&self);
    /// How far the reply is and how fast it goes, where its host says it as it works: the prompt
    /// while it is read, then the tokens written so far, of a call too.
    fn pace(&self, _pace: Pace) {}
    /// The request waits `pause` before it is asked again, because of `why`.
    fn waits(&self, _why: &str, _pause: std::time::Duration) {}
    /// Whether nobody wants the reply any more (the person stopped the task): the request is
    /// given up where it is, its host's silence or its pause before another attempt cut short.
    fn unwanted(&self) -> bool {
        false
    }
}

/// Words nobody reads: a check, a title, a decision.
pub struct Unread;

impl Words for Unread {
    fn more(&self, _text: &str) {}
    fn thought(&self, _text: &str) {}
    fn again(&self) {}
}

impl std::fmt::Debug for dyn Words + '_ {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Words")
    }
}

/// Which task a request is part of: the same for every request of one task, a new one for each
/// task, never given twice in a process (a rewind's task and the one it replaces are two).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TaskId(pub u64);

impl TaskId {
    /// A request of no task: a one-off (a check, a title).
    pub const NONE: Self = Self(0);
}

/// What a request lets the model call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Calling<'a> {
    /// Any of the tools, or none: the model decides.
    Any,
    /// None: the request asks for an answer.
    Nothing,
    /// The one tool named, and nothing else: the reply is that call.
    Only(&'a str),
}

pub trait Chat: Send + Sync {
    fn complete(&self, request: Request) -> Result<Completion, ChatError>;
}

#[cfg(test)]
#[path = "chat_tests.rs"]
mod tests;
