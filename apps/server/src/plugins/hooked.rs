//! The hooks as one agent of a session meets them (G5): `PreToolUse` before each call, before the
//! gate is asked (a `deny` refuses the call, an `allow` settles what the gate would ask, never a
//! rule's refusal or the sandbox: [`settled`]), `PostToolUse` after its result, what it adds
//! appended to the result as data (C5); `Stop` when the root agent would end its task.
//!
//! The host's mapping (§7.3.6): `tool_name` is rig's own, `tool_input` the call's arguments as the
//! model sent them; `bash` running a command has the shell profile, `apply_patch` the
//! file-modification one, and a call that a program of `mcp` makes the MCP one, or the shell's where
//! it runs a command; no other call has a profile.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use ::plugins::Event;
use ::plugins::answer::Answer;
use ::plugins::input::{Common, Profile};
use contracts::chat::ToolCall;
use contracts::hooks::{Hooks, Outcome};
use contracts::tool::ToolError;
use serde_json::{Value, json};
use tools::fs::Operation;

use super::{Plugins, contexts, denials, tagged};

/// The calls the hooks were shown in this process: what makes each `tool_use_id` unique in its
/// session (§7.3.6), whatever ids the model gave (some give the same one each turn).
static CALLS: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// Whether the call running on this thread had its permission satisfied by an `allow`.
    static SETTLED: AtomicBool = const { AtomicBool::new(false) };
    /// Whether the gate refused the call running on this thread: it never ran, so no
    /// `PostToolUse` follows it (§7.3.7).
    static REFUSED: AtomicBool = const { AtomicBool::new(false) };
}

/// The gate refused the call running on this thread.
pub(crate) fn refused() {
    REFUSED.with(|refused| refused.store(true, Ordering::SeqCst));
}

/// Whether the call running on this thread had a hook's `allow`: the gate answers what it would
/// ask with yes.
pub(crate) fn settled() -> bool {
    SETTLED.with(|settled| settled.load(Ordering::SeqCst))
}

/// Puts the thread's mark back when the call ends, however it ends.
struct Settling;

impl Drop for Settling {
    fn drop(&mut self) {
        SETTLED.with(|settled| settled.store(false, Ordering::SeqCst));
        REFUSED.with(|refused| refused.store(false, Ordering::SeqCst));
    }
}

/// Which agent the hooks are for: `Stop` is the root agent's alone (§7.3.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Who {
    Root,
    Agent,
}

/// The hooks of one agent of the session `session`, whose workspace is `cwd`; their handlers are
/// stopped with the task (`interrupt`).
pub(crate) struct Hooked<'a> {
    pub plugins: &'static Plugins,
    pub session: String,
    pub cwd: PathBuf,
    pub who: Who,
    pub interrupt: &'a crate::interrupt::Interrupt,
    /// Tells the person of a hook that did not start.
    pub say: Box<dyn Fn(&str) + Send + Sync + 'a>,
}

impl Hooked<'_> {
    fn stop(&self) -> impl Fn() -> bool + Sync + '_ {
        || self.interrupt.stopped()
    }

    /// The handlers' answers to `event`, the person told of one that did not start.
    fn answers(&self, event: Event, input: &Value) -> Vec<Answer> {
        let answers = (self.plugins).run(&self.session, event, input, &self.stop());
        if let Some(said) = self.plugins.unstarted(&self.session) {
            (self.say)(&said);
        }
        answers
    }

    fn common(&self) -> (String, &str) {
        (self.cwd.display().to_string(), &self.session)
    }
}

impl Hooks for Hooked<'_> {
    fn call(&self, call: &ToolCall, run: &dyn Fn() -> Outcome) -> Outcome {
        let (before, after) = (Event::PreToolUse, Event::PostToolUse);
        if !self.plugins.hooks(before) && !self.plugins.hooks(after) {
            return run();
        }
        let (cwd, session) = self.common();
        let common = Common { session, cwd: &cwd };
        let profile = profile(call, &self.cwd);
        let call = ToolCall {
            id: format!("{}.{}", CALLS.fetch_add(1, Ordering::Relaxed), call.id),
            ..call.clone()
        };
        let pre = common.pre_tool(&call, profile.as_ref());
        let mut allowed = false;
        if self.plugins.hooks(before) {
            let answers = self.answers(before, &pre);
            let refused = denials(&answers);
            if !refused.is_empty() {
                return Err(ToolError::Failed(format!(
                    "refused by the person's plugin hooks: {}",
                    refused.join(" ")
                )));
            }
            allowed = answers.contains(&Answer::Allow);
        }
        let (outcome, refused) = {
            let _settling = Settling;
            SETTLED.with(|settled| settled.store(allowed, Ordering::SeqCst));
            REFUSED.with(|refused| refused.store(false, Ordering::SeqCst));
            let outcome = run();
            (
                outcome,
                REFUSED.with(|refused| refused.load(Ordering::SeqCst)),
            )
        };
        // A call the gate refused never ran: it does not reach `PostToolUse` (§7.3.7).
        let ran = !refused || outcome.is_ok();
        if !self.plugins.hooks(after) || !ran || matches!(outcome, Err(ToolError::Fatal(_))) {
            return outcome;
        }
        let result = match &outcome {
            Ok(output) => Value::String(output.report.clone()),
            Err(error) => json!({ "error": error.to_string() }),
        };
        let projected =
            (profile.as_ref()).and_then(|profile| Some((profile, projected(profile, &outcome)?)));
        let input = common.post_tool(&pre, result, projected);
        let added = tagged(&contexts(self.answers(after, &input)));
        match (outcome, added.is_empty()) {
            (outcome, true) => outcome,
            (Ok(mut output), false) => {
                output.report = format!("{}\n\n{added}", output.report);
                Ok(output)
            }
            (Err(error), false) => Err(error.told(|why| format!("{why}\n\n{added}"))),
        }
    }

    fn stop(&self, continuing: bool) -> Vec<String> {
        if self.who == Who::Agent || !self.plugins.hooks(Event::Stop) {
            return vec![];
        }
        let (cwd, session) = self.common();
        let common = Common { session, cwd: &cwd };
        let answers = self.answers(Event::Stop, &common.stop(continuing));
        let reason = |answer| match answer {
            Answer::Continue(reason) => Some(reason),
            Answer::Nothing
            | Answer::Failed(_)
            | Answer::Context(_)
            | Answer::Allow
            | Answer::Deny(_) => None,
        };
        answers.into_iter().filter_map(reason).collect()
    }
}

/// The portable profile of `call`, made in the workspace `root`, when one applies.
fn profile(call: &ToolCall, root: &Path) -> Option<Profile> {
    match call.name.as_str() {
        "bash" => call.arguments["command"].as_str().map(Profile::shell),
        // A call a program makes, as rig writes it; the program itself, a text, has none.
        "mcp" => {
            let tool = call.arguments["tool"].as_str()?;
            Some(Profile::mcp(tool, &call.arguments["arguments"]))
        }
        "apply_patch" => {
            let source = (call.arguments.as_str()).or_else(|| call.arguments["input"].as_str())?;
            let operations = operations(source, root);
            (!operations.is_empty()).then(|| Profile::files(&operations))
        }
        _ => None,
    }
}

/// The `CallToolResult` a completed MCP call returned to the agent: the result rig wrote, its
/// server's secrets already taken out (§7.3.7); `None` for a failure with no result (a server that
/// broke off, a call given up).
fn returned(text: &str) -> Option<Value> {
    let result: Value = serde_json::from_str(text).ok()?;
    result["content"].is_array().then_some(result)
}

/// The result of `outcome` as `profile` says it; `None` when it cannot (a command killed).
fn projected(profile: &Profile, outcome: &Outcome) -> Option<Value> {
    match (profile.name, outcome) {
        ("mcp", Ok(output)) => returned(&output.report),
        ("mcp", Err(ToolError::Failed(why))) => returned(why),
        ("shell", Ok(output)) => {
            let report = &output.report;
            let code = tools::shell::exit_code(report)?;
            let output = report
                .split_once("Output:\n")
                .map_or("", |(_, output)| output);
            Some(json!({"output": output, "exit_code": code}))
        }
        ("file.modify", Ok(_)) => Some(json!({})),
        ("file.modify", Err(error)) => Some(json!({ "error": error.to_string() })),
        _ => None,
    }
}

/// The operations a patch's `source` asks for, as the patch is read when it is carried out, each
/// path absolute in `root` (§7.3.6).
fn operations(source: &str, root: &Path) -> Vec<Value> {
    // Where the patch tool reads each path, `~` too (§7.3.6: the path that would be modified).
    let at = |path: &str| tools::workspace::resolve(root, path).display().to_string();
    (tools::fs::operations(source).into_iter())
        .map(|operation| match operation {
            Operation::Write(path) => json!({"kind": "write", "path": at(&path)}),
            Operation::Delete(path) => json!({"kind": "delete", "path": at(&path)}),
            Operation::Edit(path) => json!({"kind": "edit", "path": at(&path)}),
            Operation::Move { from, to } => {
                json!({"kind": "move", "from": at(&from), "to": at(&to)})
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "hooked_tests.rs"]
mod tests;
