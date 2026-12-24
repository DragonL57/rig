use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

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
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Action {
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct EnvOutput {
    pub output: String,
    pub returncode: i32,
    #[serde(default)]
    pub exception_info: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offload_path: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
}

impl Usage {
    pub fn cost_usd(&self, input_per_mtok: Option<f64>, output_per_mtok: Option<f64>) -> f64 {
        let input = input_per_mtok.unwrap_or(0.0);
        let output = output_per_mtok.unwrap_or(0.0);
        (self.prompt_tokens as f64 * input + self.completion_tokens as f64 * output) / 1_000_000.0
    }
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
            tool_calls: None,
            tool_call_id: Some(tool_call_id.into()),
            extra: Some(extra),
        }
    }

    pub fn exit(status: &str, submission: &str, content: impl Into<String>) -> Self {
        Message {
            role: "exit".into(),
            content: Some(content.into()),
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

    /// Validate `extra.actions` before an action is executed; callers that
    /// format observations use the lenient `actions()` below.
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

    /// Lenient view for observation formatting; callers validate with
    /// `try_actions()` before executing anything.
    pub fn actions(&self) -> Vec<Action> {
        self.try_actions().unwrap_or_default()
    }

    /// Wire shape for the chat completions API: extra fields stay local.
    pub fn api_value(&self) -> Value {
        let mut map = serde_json::Map::new();
        map.insert("role".into(), Value::String(self.role.clone()));
        if let Some(content) = &self.content {
            map.insert("content".into(), Value::String(content.clone()));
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
