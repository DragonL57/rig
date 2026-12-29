//! The input each event gives its handlers (§7.3.3-§7.3.8): the common fields, then the event's
//! own, and nothing the specification does not define. The tool profiles rig gives (§7.3.6): the
//! shell profile for a command, the file-modification profile for a patch, the MCP profile for a
//! call of an MCP tool; none for any other call.

use contracts::chat::ToolCall;
use serde_json::{Value, json};

use crate::hooks::Event;

/// What every input holds besides its event: the root session's id, and where the agent works.
#[derive(Debug, Clone, Copy)]
pub struct Common<'a> {
    pub session: &'a str,
    /// The agent's working directory, absolute.
    pub cwd: &'a str,
}

impl Common<'_> {
    fn of(self, event: Event) -> Value {
        json!({
            "hook_event_name": event.name(),
            "session_id": self.session,
            "cwd": self.cwd,
        })
    }

    /// `SessionStart`'s input.
    #[must_use]
    pub fn session_start(self) -> Value {
        self.of(Event::SessionStart)
    }

    /// `UserPromptSubmit`'s, for `prompt`.
    #[must_use]
    pub fn prompt(self, prompt: &str) -> Value {
        let mut input = self.of(Event::UserPromptSubmit);
        input["prompt"] = prompt.into();
        input
    }

    /// `Stop`'s; `continuing`: the answer is to a turn a `continue` asked for.
    #[must_use]
    pub fn stop(self, continuing: bool) -> Value {
        let mut input = self.of(Event::Stop);
        input["continuation_active"] = continuing.into();
        input
    }

    /// `PreToolUse`'s, for `call` (its arguments as the model sent them) and its profile.
    #[must_use]
    pub fn pre_tool(self, call: &ToolCall, profile: Option<&Profile>) -> Value {
        let mut input = self.of(Event::PreToolUse);
        input["tool_use_id"] = call.id.as_str().into();
        input["tool_name"] = call.name.as_str().into();
        input["tool_input"] = call.arguments.clone();
        if let Some(profile) = profile {
            input["tool_profile"] = json!({"name": profile.name, "input": profile.input});
        }
        input
    }

    /// `PostToolUse`'s: `pre`'s call, its `result`, and its profile's `after` (the result as the
    /// profile says it), when it has one.
    #[must_use]
    pub fn post_tool(self, pre: &Value, result: Value, after: Option<(&Profile, Value)>) -> Value {
        let mut input = self.of(Event::PostToolUse);
        for key in ["tool_use_id", "tool_name", "tool_input"] {
            input[key] = pre[key].clone();
        }
        input["tool_result"] = result;
        if let Some((profile, result)) = after {
            input["tool_profile"] =
                json!({"name": profile.name, "input": profile.input, "result": result});
        }
        input
    }
}

/// A portable profile of a call: its name (`shell`, `file.modify`, `mcp`) and its input.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: &'static str,
    pub input: Value,
}

impl Profile {
    /// The shell profile of `command`, exactly as the shell would be given it.
    #[must_use]
    pub fn shell(command: &str) -> Self {
        Self {
            name: "shell",
            input: json!({ "command": command }),
        }
    }

    /// The MCP profile of a call of `tool` with `arguments`, as `tools/call` would carry them.
    #[must_use]
    pub fn mcp(tool: &str, arguments: &Value) -> Self {
        Self {
            name: "mcp",
            input: json!({"name": tool, "arguments": arguments}),
        }
    }

    /// The file-modification profile of `operations` (each `{"kind": .., "path"|"from","to"}`).
    #[must_use]
    pub fn files(operations: &[Value]) -> Self {
        Self {
            name: "file.modify",
            input: json!({ "operations": operations }),
        }
    }
}
