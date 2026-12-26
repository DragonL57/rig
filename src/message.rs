use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const TOOL_BASH: &str = "bash";
pub const TOOL_AGENT: &str = "Agent";
pub const TOOL_GET_RESULT: &str = "get_subagent_result";
pub const TOOL_STEER: &str = "steer_subagent";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolSet {
    pub subagents: bool,
}

impl ToolSet {
    pub fn bash_only() -> Self {
        ToolSet { subagents: false }
    }

    pub fn all() -> Self {
        ToolSet { subagents: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolFunction {
    pub name: String,
    pub arguments: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub function: ToolFunction,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Message {
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<Value>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AgentRequest {
    pub prompt: String,
    pub description: String,
    pub subagent_type: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub max_turns: Option<u32>,
    #[serde(default = "default_true")]
    pub run_in_background: bool,
    #[serde(default)]
    pub resume: Option<String>,
    #[serde(default)]
    pub inherit_context: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GetSubagentResultRequest {
    pub agent_id: String,
    #[serde(default)]
    pub wait: bool,
    #[serde(default)]
    pub verbose: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SteerSubagentRequest {
    pub agent_id: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "tool")]
pub enum ActionKind {
    #[serde(rename = "bash")]
    Bash { command: String },
    #[serde(rename = "Agent")]
    Agent(AgentRequest),
    #[serde(rename = "get_subagent_result")]
    GetSubagentResult(GetSubagentResultRequest),
    #[serde(rename = "steer_subagent")]
    SteerSubagent(SteerSubagentRequest),
}

impl ActionKind {
    pub fn tool_name(&self) -> &'static str {
        match self {
            ActionKind::Bash { .. } => TOOL_BASH,
            ActionKind::Agent(_) => TOOL_AGENT,
            ActionKind::GetSubagentResult(_) => TOOL_GET_RESULT,
            ActionKind::SteerSubagent(_) => TOOL_STEER,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Action {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    pub kind: ActionKind,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct SubagentObservation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trajectory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verbose_messages: Option<Vec<Message>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum ObservationDetail {
    Bash { returncode: i32, exception_info: String },
    Subagent(SubagentObservation),
    Skipped { tool: String, reason: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EnvOutput {
    pub output: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offload_path: Option<String>,
    pub detail: ObservationDetail,
}

pub fn redact_json(value: Value, redact: &dyn Fn(&str) -> String) -> Value {
    match value {
        Value::String(text) => Value::String(redact(&text)),
        Value::Array(items) => {
            Value::Array(items.into_iter().map(|item| redact_json(item, redact)).collect())
        }
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, item)| (key, redact_json(item, redact)))
                .collect(),
        ),
        other => other,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
    #[serde(default)]
    pub cached_tokens: u64,
}

impl Usage {
    pub fn cost_usd(
        &self,
        input_per_mtok: Option<f64>,
        output_per_mtok: Option<f64>,
        cache_read_per_mtok: Option<f64>,
    ) -> f64 {
        let input = input_per_mtok.unwrap_or(0.0);
        let output = output_per_mtok.unwrap_or(0.0);
        let cache_read = cache_read_per_mtok.unwrap_or(input);
        let cached = self.cached_tokens.min(self.prompt_tokens);
        let uncached = self.prompt_tokens.saturating_sub(cached);
        (uncached as f64 * input + cached as f64 * cache_read + self.completion_tokens as f64 * output)
            / 1_000_000.0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct CompactionState {
    pub summary: String,
    pub first_kept_index: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct CompactionRecord {
    pub first_kept_index: usize,
    pub summarized_end_index: usize,
    pub tokens_before: u64,
    pub summary: String,
    pub usage: Usage,
    pub cost_usd: f64,
    pub model: String,
    pub prompt_version: String,
    pub split_turn: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct SessionSnapshot {
    pub messages: Vec<Message>,
    pub compaction: Option<CompactionState>,
    pub compactions: Vec<CompactionRecord>,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Self {
        Message {
            role: "system".into(),
            content: Some(content.into()),
            ..Message::default()
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Message {
            role: "user".into(),
            content: Some(content.into()),
            ..Message::default()
        }
    }

    pub fn assistant(content: Option<String>, tool_calls: Vec<ToolCall>, extra: Value) -> Self {
        Message {
            role: "assistant".into(),
            content,
            reasoning_content: None,
            tool_calls: if tool_calls.is_empty() {
                None
            } else {
                Some(tool_calls)
            },
            tool_call_id: None,
            extra: Some(extra),
        }
    }

    pub fn tool(tool_call_id: impl Into<String>, content: impl Into<String>, extra: Value) -> Self {
        Message {
            role: "tool".into(),
            content: Some(content.into()),
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: Some(tool_call_id.into()),
            extra: Some(extra),
        }
    }

    pub fn exit(status: &str, submission: &str, content: impl Into<String>) -> Self {
        Message {
            role: "exit".into(),
            content: Some(content.into()),
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: None,
            extra: Some(json!({"exit_status": status, "submission": submission})),
        }
    }

    pub fn exit_status(&self) -> Option<&str> {
        self.extra.as_ref()?.get("exit_status")?.as_str()
    }

    pub fn submission(&self) -> Option<String> {
        self.extra
            .as_ref()?
            .get("submission")?
            .as_str()
            .map(str::to_owned)
    }

    pub fn extra_f64(&self, key: &str) -> Option<f64> {
        self.extra.as_ref()?.get(key)?.as_f64()
    }

    pub fn extra_usage(&self) -> Usage {
        let Some(usage) = self.extra.as_ref().and_then(|extra| extra.get("usage")) else {
            return Usage::default();
        };
        Usage {
            prompt_tokens: usage.get("prompt_tokens").and_then(Value::as_u64).unwrap_or(0),
            completion_tokens: usage.get("completion_tokens").and_then(Value::as_u64).unwrap_or(0),
            cached_tokens: usage.get("cached_tokens").and_then(Value::as_u64).unwrap_or(0),
        }
    }

    /// Validate `extra.actions` before an action is executed or formatted.
    pub fn try_actions(&self) -> std::result::Result<Vec<Action>, String> {
        let Some(extra) = self.extra.as_ref() else {
            return Ok(Vec::new());
        };
        let Some(actions) = extra.get("actions") else {
            return Ok(Vec::new());
        };
        serde_json::from_value::<Vec<Action>>(actions.clone())
            .map_err(|error| format!("malformed extra.actions: {error}"))
    }

    /// Wire shape for the chat completions API: extra fields stay local.
    pub fn api_value(&self) -> Value {
        let mut map = serde_json::Map::new();
        map.insert("role".into(), Value::String(self.role.clone()));
        if let Some(content) = &self.content {
            map.insert("content".into(), Value::String(content.clone()));
        }
        if let Some(reasoning) = &self.reasoning_content {
            map.insert("reasoning_content".into(), Value::String(reasoning.clone()));
        }
        if let Some(calls) = &self.tool_calls {
            map.insert("tool_calls".into(), json!(calls));
        }
        if let Some(id) = &self.tool_call_id {
            map.insert("tool_call_id".into(), Value::String(id.clone()));
        }
        Value::Object(map)
    }
}
