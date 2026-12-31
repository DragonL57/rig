//! What a run shows as it goes: each tool call, what it came to, and what each model turn cost.
//! The agent reports and never waits on the answer, so a live trace, a progress line or a test
//! can watch a run without changing it.

use contracts::chat::{Ending, ToolCall, Unread, Usage, Words};
use contracts::tool::{ToolError, ToolOutput, ToolSpec};

/// Watches a run. Every event has a default that does nothing, so a watcher implements only the
/// ones it shows.
pub trait Observer: Send + Sync {
    /// What a task's model is given before its goal: the system prompt, the context the app
    /// says (empty for none) and the tools, as they go with every request.
    fn offered(&self, _system: &str, _context: &str, _tools: &[ToolSpec]) {}
    /// What the run says to the model between its turns, as the model reads it: what reached it
    /// meanwhile (a job's end, a message), a hook's reasons, a nudge to go on.
    fn told(&self, _text: &str) {}
    /// The model asked for `call`; it is about to be carried out.
    fn call(&self, _call: &ToolCall) {}
    /// What `call` came to, as the model reads it: every call gets one, including a `result` that
    /// breaks its schema, an unknown tool and a call that ends the run.
    fn result(&self, _call: &ToolCall, _outcome: &Result<ToolOutput, ToolError>) {}
    /// What the model said in a turn the run goes on from (beside its calls, in a reply the
    /// output limit cut off, or while it waits on what is still to come): not its answer, which
    /// the run ends with.
    fn said(&self, _text: &str) {}
    /// Where each request's words go as the model writes them (`Request::words`): the core
    /// hands them on and reads none (C1). Nobody, by default.
    fn words(&self) -> &dyn Words {
        &Unread
    }
    /// What the model thought in a turn (reasoning content, streamed or returned whole).
    fn thought(&self, _text: &str) {}
    /// One model turn ended, and what it took.
    fn turn(&self, _usage: &Usage) {}
    /// How the turn's reply ended (after [`Observer::turn`]): whole, or cut off by the output
    /// limit.
    fn ended(&self, _ending: Ending) {}
    /// The conversation came to its size, and its model is asked to sum it up: until
    /// [`Observer::fitted`] no word of its reply is the task's.
    fn summing_up(&self) {}
    /// The conversation came to its size, and was made less: what each stage did.
    fn fitted(&self, _report: &crate::history::Report) {}
}
