use std::collections::VecDeque;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use rig::error::{Result, RigError};
use rig::message::{Action, EnvOutput, Message, ToolCall, ToolFunction};
use rig::model::{format_observation_messages, redact_secret, Model, QueryResult, SummaryCompletion};

pub struct ScriptedModel {
    replies: Mutex<VecDeque<QueryResult>>,
    summaries: Mutex<VecDeque<Result<SummaryCompletion>>>,
    delay: Option<Duration>,
    secret: Option<String>,
    pub seen: Mutex<Vec<Vec<Message>>>,
    pub summary_requests: Mutex<Vec<(Option<String>, String, String)>>,
}

impl ScriptedModel {
    pub fn new(replies: Vec<QueryResult>) -> Self {
        ScriptedModel {
            replies: Mutex::new(replies.into()),
            summaries: Mutex::new(VecDeque::new()),
            delay: None,
            secret: None,
            seen: Mutex::new(Vec::new()),
            summary_requests: Mutex::new(Vec::new()),
        }
    }

    pub fn with_summaries(mut self, summaries: Vec<Result<SummaryCompletion>>) -> Self {
        self.summaries = Mutex::new(summaries.into());
        self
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

    fn summarize(
        &self,
        model_override: Option<&str>,
        system: &str,
        user: &str,
        _remaining: Option<Duration>,
    ) -> Result<SummaryCompletion> {
        self.summary_requests
            .lock()
            .unwrap()
            .push((model_override.map(str::to_owned), system.to_string(), user.to_string()));
        self.summaries
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err(RigError::Model("scripted model ran out of summaries".into())))
    }

    fn format_observation_messages(&self, actions: &[Action], outputs: &[EnvOutput]) -> Vec<Message> {
        format_observation_messages(actions, outputs, self.secret.as_deref())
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
        "actions": [{"tool_call_id": id, "kind": {"tool": "bash", "command": command}}],
        "cost": cost,
        "usage": {"prompt_tokens": 0, "completion_tokens": 0}
    });
    QueryResult::Message(Message::assistant(Some("running".to_string()), vec![call], extra))
}

pub fn format_error_reply(text: &str) -> QueryResult {
    QueryResult::FormatError(Message::user(text))
}
