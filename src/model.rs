use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use time::format_description::well_known::Rfc2822;
use time::OffsetDateTime;
use crate::config::Limits;
use crate::error::{RigError, Result};
use crate::message::{Action, EnvOutput, Message, ToolCall, Usage};
use crate::render::render;

pub const FORMAT_ERROR_TEMPLATE: &str = "Tool call error:\n\n<error>\n{{error}}\n</error>\n\nEvery response must call the bash tool with one command argument. To finish, issue `echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT` as the only command.";

pub const OFFLOAD_THRESHOLD_BYTES: usize = 10_000;

const MAX_ERROR_DETAIL_BYTES: usize = 2048;

#[derive(Clone)]
pub struct ModelConfig {
    pub model: String,
    pub api_base: String,
    pub api_key: String,
    pub limits: Limits,
}

impl fmt::Debug for ModelConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModelConfig")
            .field("model", &self.model)
            .field("api_base", &self.api_base)
            .field("api_key", &"<redacted>")
            .field("limits", &self.limits)
            .finish()
    }
}

impl ModelConfig {
    pub fn redacted(&self) -> Value {
        serde_json::json!({
            "model": self.model,
            "api_base": self.api_base,
            "api_key": "<redacted>",
            "max_output_tokens": self.limits.max_output_tokens,
            "request_timeout_secs": self.limits.request_timeout_secs,
            "retries": self.limits.retries,
            "max_response_bytes": self.limits.max_response_bytes,
        })
    }
}

pub enum QueryResult {
    Message(Message),
    FormatError(Message),
}

pub trait Model: Send + Sync {
    fn query(&self, messages: &[Message], remaining: Option<Duration>) -> Result<QueryResult>;
    fn format_observation_messages(&self, assistant: &Message, outputs: &[EnvOutput]) -> Vec<Message>;
    fn redact(&self, text: &str) -> String;
    fn serialize_info(&self) -> Value;
}

pub fn now_unix_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn redact_secret(text: &str, secret: Option<&str>) -> String {
    match secret {
        Some(secret) if !secret.is_empty() => text.replace(secret, "<redacted>"),
        _ => text.to_string(),
    }
}

fn parse_one_action(tool_call: &ToolCall) -> std::result::Result<Action, String> {
    let mut error = String::new();
    if tool_call.function.name != "bash" {
        error.push_str(&format!("Unknown tool '{}'.", tool_call.function.name));
    }
    let parsed = serde_json::from_str::<Value>(&tool_call.function.arguments);
    if let Err(parse_error) = &parsed {
        error.push_str(&format!("Error parsing tool call arguments: {parse_error}."));
    }
    let mut command = None;
    match &parsed {
        Ok(Value::Object(map)) => match map.get("command") {
            Some(Value::String(value)) if !value.is_empty() => command = Some(value.clone()),
            Some(Value::String(_)) => {
                error.push_str("Bash tool call 'command' must be a non-empty string.")
            }
            Some(_) => error.push_str("Bash tool call 'command' must be a string."),
            None => error.push_str("Missing 'command' argument in bash tool call."),
        },
        Ok(_) => error.push_str("Tool call arguments must be a JSON object."),
        Err(_) => {}
    }
    if !error.is_empty() {
        return Err(error.trim().to_string());
    }
    match command {
        Some(command) => Ok(Action {
            command,
            tool_call_id: Some(tool_call.id.clone()),
        }),
        None => Err("Missing 'command' argument in bash tool call.".to_string()),
    }
}

pub fn parse_actions(
    tool_calls: &[ToolCall],
    finish_reason: Option<&str>,
) -> std::result::Result<Vec<crate::message::Action>, String> {
    if tool_calls.is_empty() {
        return Err(match finish_reason {
            Some(reason) => format!(
                "No tool calls found in the response (finish_reason: {reason}). Every response MUST include at least one tool call."
            ),
            None => "No tool calls found in the response. Every response MUST include at least one tool call.".to_string(),
        });
    }
    let mut actions = Vec::with_capacity(tool_calls.len());
    for tool_call in tool_calls {
        actions.push(parse_one_action(tool_call)?);
    }
    Ok(actions)
}

fn truncate_head(text: &str, max_bytes: usize) -> (&str, usize) {
    if text.len() <= max_bytes {
        return (text, 0);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], text[end..].chars().count())
}

pub fn format_observation_messages(
    assistant: &Message,
    outputs: &[EnvOutput],
    secret: Option<&str>,
) -> Vec<Message> {
    // Observation formatting only sees assistant messages Agent::run validated with try_actions.
    let actions = assistant.actions();
    let mut messages = Vec::with_capacity(outputs.len());
    for (index, output) in outputs.iter().enumerate() {
        let action = actions.get(index);
        let command = redact_secret(action.map(|action| action.command.as_str()).unwrap_or(""), secret);
        let tool_call_id = action
            .and_then(|action| action.tool_call_id.clone())
            .unwrap_or_default();
        let redacted_output = redact_secret(&output.output, secret);
        let (visible_output, elided_chars) = truncate_head(&redacted_output, OFFLOAD_THRESHOLD_BYTES);
        let exception_info = redact_secret(&output.exception_info, secret);
        let timestamp = now_unix_secs();

        let mut content = serde_json::Map::new();
        content.insert("command".to_string(), Value::String(command));
        content.insert("returncode".to_string(), json!(output.returncode));
        content.insert("output".to_string(), Value::String(visible_output.to_string()));
        content.insert(
            "exception_info".to_string(),
            Value::String(exception_info.clone()),
        );
        content.insert("timestamp".to_string(), json!(timestamp));
        if elided_chars > 0 {
            content.insert("elided_chars".to_string(), json!(elided_chars));
        }
        if let Some(path) = &output.offload_path {
            content.insert("offloaded_path".to_string(), Value::String(path.clone()));
        }
        let content_json = Value::Object(content).to_string();
        let extra = json!({
            "raw_output": redacted_output,
            "returncode": output.returncode,
            "exception_info": exception_info,
            "timestamp": timestamp,
        });
        messages.push(Message::tool(tool_call_id, content_json, extra));
    }
    messages
}

pub struct OpenAiModel {
    config: ModelConfig,
    agent: ureq::Agent,
}

enum AttemptOutcome {
    Body(Vec<u8>),
    Retryable {
        message: String,
        retry_after: Option<Duration>,
    },
    Fatal(String),
}

enum BodyReadError {
    Oversized(usize),
    Transport(ureq::Error),
}

fn read_body_capped(
    response: &mut ureq::http::Response<ureq::Body>,
    max_bytes: usize,
) -> std::result::Result<Vec<u8>, BodyReadError> {
    response
        .body_mut()
        .with_config()
        .limit(max_bytes as u64)
        .read_to_vec()
        .map_err(|error| match error {
            ureq::Error::BodyExceedsLimit(_) => BodyReadError::Oversized(max_bytes),
            other => BodyReadError::Transport(other),
        })
}

fn truncate_detail(text: String) -> String {
    if text.len() <= MAX_ERROR_DETAIL_BYTES {
        return text;
    }
    let mut end = MAX_ERROR_DETAIL_BYTES;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = text[..end].to_string();
    out.push_str("...");
    out
}

fn extract_error_message(value: &Value) -> Option<String> {
    match value.get("error")? {
        Value::String(message) if !message.is_empty() => Some(message.clone()),
        Value::Object(map) => map
            .get("message")
            .and_then(Value::as_str)
            .filter(|message| !message.is_empty())
            .map(str::to_owned),
        _ => None,
    }
}

fn error_detail_from_body(bytes: &[u8], status: u16) -> String {
    if let Ok(value) = serde_json::from_slice::<Value>(bytes) {
        if let Some(message) = extract_error_message(&value) {
            return truncate_detail(message);
        }
    }
    let text = String::from_utf8_lossy(bytes).trim().to_string();
    if !text.is_empty() {
        return truncate_detail(text);
    }
    ureq::http::StatusCode::from_u16(status)
        .ok()
        .and_then(|code| code.canonical_reason())
        .unwrap_or("")
        .to_string()
}

fn parse_token_field(value: Option<&Value>, name: &str) -> std::result::Result<u64, String> {
    match value {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Number(number)) => number
            .as_u64()
            .ok_or_else(|| format!("Model response usage.{name} must be a non-negative integer.")),
        Some(_) => Err(format!(
            "Model response usage.{name} must be a non-negative integer."
        )),
    }
}

fn parse_usage(value: Option<&Value>) -> std::result::Result<Usage, String> {
    let Some(value) = value else {
        return Ok(Usage::default());
    };
    if value.is_null() {
        return Ok(Usage::default());
    }
    let Some(map) = value.as_object() else {
        return Err("Model response usage must be an object.".to_string());
    };
    let prompt_tokens = parse_token_field(map.get("prompt_tokens"), "prompt_tokens")?;
    let completion_tokens = parse_token_field(map.get("completion_tokens"), "completion_tokens")?;
    Ok(Usage {
        prompt_tokens,
        completion_tokens,
    })
}

fn usage_json(usage: &Usage) -> Value {
    json!({
        "prompt_tokens": usage.prompt_tokens,
        "completion_tokens": usage.completion_tokens,
    })
}

fn format_error_result(
    reason: &str,
    cost: f64,
    usage: &Usage,
    response: Option<Value>,
) -> QueryResult {
    let mut vars = BTreeMap::new();
    vars.insert("error".to_string(), reason.to_string());
    let content = render(FORMAT_ERROR_TEMPLATE, &vars)
        .expect("FORMAT_ERROR_TEMPLATE only uses the error variable");
    let mut extra = serde_json::Map::new();
    extra.insert("interrupt_type".to_string(), Value::String("FormatError".to_string()));
    extra.insert("cost".to_string(), json!(cost));
    extra.insert("usage".to_string(), usage_json(usage));
    if let Some(response) = response {
        extra.insert("response".to_string(), response);
    }
    let mut message = Message::user(content);
    message.extra = Some(Value::Object(extra));
    QueryResult::FormatError(message)
}

fn retry_after_from_headers(headers: &ureq::http::HeaderMap) -> Option<Duration> {
    let raw = headers.get("retry-after")?.to_str().ok()?.trim();
    if let Ok(seconds) = raw.parse::<u64>() {
        return Some(Duration::from_secs(seconds.min(30)));
    }
    let when = OffsetDateTime::parse(raw, &Rfc2822).ok()?;
    let wait = when - OffsetDateTime::now_utc();
    if !wait.is_positive() {
        return None;
    }
    let seconds = wait.whole_seconds().clamp(0, 30) as u64;
    Some(Duration::from_secs(seconds))
}

impl OpenAiModel {
    pub fn new(config: ModelConfig) -> Result<Self> {
        // Status codes are inspected manually so an HTTP error body can be reported without
        // echoing headers; certificate verification stays at ureq's rustls default.
        let config_builder = ureq::Agent::config_builder().http_status_as_error(false);
        let agent = ureq::Agent::new_with_config(config_builder.build());
        Ok(OpenAiModel { config, agent })
    }

    fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.config.api_base.trim_end_matches('/'))
    }

    fn redact_text(&self, text: &str) -> String {
        redact_secret(text, Some(&self.config.api_key))
    }

    fn model_error(&self, text: impl AsRef<str>) -> RigError {
        RigError::Model(self.redact_text(text.as_ref()))
    }

    fn effective_timeout(&self, remaining: Option<Duration>) -> Duration {
        let request_timeout = Duration::from_secs(self.config.limits.request_timeout_secs.max(1));
        let timeout = match remaining {
            Some(remaining) => request_timeout.min(remaining.max(Duration::from_secs(1))),
            None => request_timeout,
        };
        timeout.max(Duration::from_secs(1))
    }

    fn request_body(&self, messages: &[Message]) -> Value {
        let api_messages: Vec<Value> = messages
            .iter()
            .filter(|message| message.role != "exit")
            .map(Message::api_value)
            .collect();
        let tools = json!([{
            "type": "function",
            "function": {
                "name": "bash",
                "description": "Run one bash command in the project working directory",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": {
                            "type": "string",
                            "description": "The bash command to execute"
                        }
                    },
                    "required": ["command"]
                }
            }
        }]);
        json!({
            "model": self.config.model,
            "messages": api_messages,
            "tools": tools,
            "max_tokens": self.config.limits.max_output_tokens,
            "temperature": 0,
        })
    }

    fn transport_failure(&self, error: ureq::Error) -> AttemptOutcome {
        let message = self.redact_text(&format!("request failed: {error}"));
        let retryable = matches!(
            error,
            ureq::Error::Timeout(_)
                | ureq::Error::Io(_)
                | ureq::Error::ConnectionFailed
                | ureq::Error::HostNotFound
                | ureq::Error::Protocol(_)
        );
        if retryable {
            AttemptOutcome::Retryable {
                message,
                retry_after: None,
            }
        } else {
            AttemptOutcome::Fatal(message)
        }
    }

    fn attempt(
        &self,
        url: &str,
        body: &Value,
        timeout: Duration,
        max_response_bytes: usize,
    ) -> AttemptOutcome {
        let authorization = format!("Bearer {}", self.config.api_key);
        let request = self
            .agent
            .post(url)
            .header("Authorization", authorization.as_str())
            .config()
            .timeout_global(Some(timeout))
            .timeout_connect(Some(timeout))
            .build();
        let mut response = match request.send_json(body) {
            Ok(response) => response,
            Err(error) => return self.transport_failure(error),
        };

        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            let retry_after = retry_after_from_headers(response.headers());
            let detail = match read_body_capped(&mut response, max_response_bytes) {
                Ok(bytes) => error_detail_from_body(&bytes, status),
                Err(BodyReadError::Oversized(limit)) => {
                    return AttemptOutcome::Fatal(self.redact_text(&format!(
                        "HTTP {status}: response body exceeds {limit} bytes"
                    )))
                }
                Err(BodyReadError::Transport(error)) => format!("{error}"),
            };
            let message = self.redact_text(&format!("HTTP {status}: {detail}"));
            if status == 429 || (500..600).contains(&status) {
                return AttemptOutcome::Retryable {
                    message,
                    retry_after,
                };
            }
            return AttemptOutcome::Fatal(message);
        }

        match read_body_capped(&mut response, max_response_bytes) {
            Ok(bytes) => AttemptOutcome::Body(bytes),
            Err(BodyReadError::Oversized(limit)) => AttemptOutcome::Fatal(self.redact_text(
                &format!("response body exceeds {limit} bytes"),
            )),
            Err(BodyReadError::Transport(error)) => self.transport_failure(error),
        }
    }

    fn retry_delay(&self, attempt: u32, retry_after: Option<Duration>) -> Duration {
        const MAX_DELAY_MS: u64 = 30_000;
        let factor = 1u64.checked_shl(attempt).unwrap_or(u64::MAX);
        let backoff_ms = self
            .config
            .limits
            .retry_base_ms
            .saturating_mul(factor)
            .min(MAX_DELAY_MS);
        let jitter_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| u64::from(duration.subsec_nanos() % 251))
            .unwrap_or(0);
        let delay_ms = backoff_ms
            .saturating_add(jitter_ms)
            .min(MAX_DELAY_MS);
        let retry_after_ms = retry_after
            .map(|duration| duration.as_millis().min(MAX_DELAY_MS as u128) as u64)
            .unwrap_or(0);
        Duration::from_millis(delay_ms.max(retry_after_ms))
    }

    fn parse_response(&self, bytes: &[u8]) -> QueryResult {
        let value: Value = match serde_json::from_slice(bytes) {
            Ok(value) => value,
            Err(error) => {
                return format_error_result(
                    &format!("Invalid JSON in model response: {error}"),
                    0.0,
                    &Usage::default(),
                    None,
                )
            }
        };
        let usage = match parse_usage(value.get("usage")) {
            Ok(usage) => usage,
            Err(reason) => return format_error_result(&reason, 0.0, &Usage::default(), Some(value)),
        };
        let cost = usage.cost_usd(
            self.config.limits.input_cost_per_mtok,
            self.config.limits.output_cost_per_mtok,
        );
        let Some(choices) = value.get("choices").and_then(Value::as_array) else {
            return format_error_result(
                "Model response has no choices array.",
                cost,
                &usage,
                Some(value),
            );
        };
        let Some(choice) = choices.first() else {
            return format_error_result(
                "Model response choices array is empty.",
                cost,
                &usage,
                Some(value),
            );
        };
        let Some(message_value) = choice.get("message") else {
            return format_error_result(
                "Model response choice has no message object.",
                cost,
                &usage,
                Some(value),
            );
        };
        if !message_value.is_object() {
            return format_error_result(
                "Model response choice message is not an object.",
                cost,
                &usage,
                Some(value),
            );
        }
        let finish_reason = match choice.get("finish_reason") {
            None | Some(Value::Null) => None,
            Some(Value::String(reason)) => Some(reason.as_str()),
            Some(_) => {
                return format_error_result(
                    "Model response finish_reason must be a string or null.",
                    cost,
                    &usage,
                    Some(value),
                )
            }
        };
        let content = match message_value.get("content") {
            None | Some(Value::Null) => None,
            Some(Value::String(content)) => Some(content.clone()),
            Some(_) => {
                return format_error_result(
                    "Model response message content must be a string or null.",
                    cost,
                    &usage,
                    Some(value),
                )
            }
        };
        let tool_calls = match message_value.get("tool_calls") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(_)) => {
                let raw = message_value.get("tool_calls").cloned().unwrap_or(Value::Null);
                match serde_json::from_value::<Vec<ToolCall>>(raw) {
                    Ok(tool_calls) => tool_calls,
                    Err(error) => {
                        return format_error_result(
                            &format!("Invalid tool_calls in model response: {error}"),
                            cost,
                            &usage,
                            Some(value),
                        )
                    }
                }
            }
            Some(_) => {
                return format_error_result(
                    "Model response message tool_calls must be an array.",
                    cost,
                    &usage,
                    Some(value),
                )
            }
        };
        if tool_calls.is_empty() {
            let reason = match finish_reason {
                Some("stop") => {
                    "Model stopped without calling a tool; every response must call the bash tool with one command argument.".to_string()
                }
                Some(reason) => {
                    format!("No tool calls found in the response (finish_reason: {reason}).")
                }
                None => "No tool calls found in the response.".to_string(),
            };
            return format_error_result(&reason, cost, &usage, Some(value));
        }
        let actions = match parse_actions(&tool_calls, finish_reason) {
            Ok(actions) => actions,
            Err(reason) => return format_error_result(&reason, cost, &usage, Some(value)),
        };
        let extra = json!({
            "actions": actions,
            "cost": cost,
            "usage": usage_json(&usage),
            "response": value,
        });
        QueryResult::Message(Message::assistant(content, tool_calls, extra))
    }
}

impl Model for OpenAiModel {
    fn query(&self, messages: &[Message], remaining: Option<Duration>) -> Result<QueryResult> {
        let body = self.request_body(messages);
        let url = self.endpoint();
        let timeout = self.effective_timeout(remaining);
        let max_response_bytes = self.config.limits.max_response_bytes;
        let mut last_error = String::new();
        for attempt in 0..=self.config.limits.retries {
            match self.attempt(&url, &body, timeout, max_response_bytes) {
                AttemptOutcome::Body(bytes) => return Ok(self.parse_response(&bytes)),
                AttemptOutcome::Retryable {
                    message,
                    retry_after,
                } => {
                    last_error = message;
                    if attempt >= self.config.limits.retries {
                        break;
                    }
                    let delay = self.retry_delay(attempt, retry_after);
                    if !delay.is_zero() {
                        std::thread::sleep(delay);
                    }
                }
                AttemptOutcome::Fatal(message) => return Err(self.model_error(message)),
            }
        }
        Err(self.model_error(format!(
            "request failed after {} attempt(s): {}",
            self.config.limits.retries + 1,
            last_error
        )))
    }

    fn format_observation_messages(&self, assistant: &Message, outputs: &[EnvOutput]) -> Vec<Message> {
        format_observation_messages(assistant, outputs, Some(&self.config.api_key))
    }

    fn redact(&self, text: &str) -> String {
        redact_secret(text, Some(&self.config.api_key))
    }

    fn serialize_info(&self) -> Value {
        self.config.redacted()
    }
}
