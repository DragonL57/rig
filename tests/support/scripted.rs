use std::collections::VecDeque;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use rig::error::{Result, RigError};
use rig::message::{EnvOutput, Message, ToolCall, ToolFunction};
use rig::model::{format_observation_messages, redact_secret, Model, QueryResult};

pub struct ScriptedModel {
    replies: Mutex<VecDeque<QueryResult>>,
    delay: Option<Duration>,
    secret: Option<String>,
    pub seen: Mutex<Vec<Vec<Message>>>,
}

impl ScriptedModel {
    pub fn new(replies: Vec<QueryResult>) -> Self {
        ScriptedModel {
            replies: Mutex::new(replies.into()),
            delay: None,
            secret: None,
            seen: Mutex::new(Vec::new()),
        }
    }

    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = Some(delay);
        self
    }

    pub fn with_secret(mut self, secret: &str) -> Self {
        self.secret = Some(secret.to_string());
        self
    }
}

impl Model for ScriptedModel {
    fn query(&self, messages: &[Message], _remaining: Option<Duration>) -> Result<QueryResult> {
        self.seen.lock().unwrap().push(messages.to_vec());
        if let Some(delay) = self.delay {
            thread::sleep(delay);
        }
        self.replies
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| RigError::Model("scripted model ran out of replies".into()))
    }

    fn format_observation_messages(&self, assistant: &Message, outputs: &[EnvOutput]) -> Vec<Message> {
        format_observation_messages(assistant, outputs, self.secret.as_deref())
    }

    fn redact(&self, text: &str) -> String {
        redact_secret(text, self.secret.as_deref())
    }

    fn serialize_info(&self) -> Value {
        json!({"model": "scripted", "api_base": "memory", "api_key": "<redacted>"})
    }
}

pub fn tool_reply(command: &str, id: &str) -> QueryResult {
    tool_reply_cost(command, id, 0.0)
}

pub fn tool_reply_cost(command: &str, id: &str, cost: f64) -> QueryResult {
    let call = ToolCall {
        id: id.to_string(),
        kind: "function".to_string(),
        function: ToolFunction {
            name: "bash".to_string(),
            arguments: json!({"command": command}).to_string(),
        },
    };
    let extra = json!({
        "actions": [{"command": command, "tool_call_id": id}],
        "cost": cost,
        "usage": {"prompt_tokens": 0, "completion_tokens": 0}
    });
    QueryResult::Message(Message::assistant(Some("running".to_string()), vec![call], extra))
}

pub fn format_error_reply(text: &str) -> QueryResult {
    QueryResult::FormatError(Message::user(text))
}
