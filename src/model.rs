use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use time::format_description::well_known::Rfc2822;
use time::OffsetDateTime;

use crate::config::Limits;
use crate::error::{RigError, Result};
use crate::message::{
    redact_json, Action, ActionKind, AgentRequest, EnvOutput, GetSubagentResultRequest, Message,
    ObservationDetail, SteerSubagentRequest, ToolCall, ToolSet, Usage, TOOL_AGENT, TOOL_BASH,
    TOOL_GET_RESULT, TOOL_STEER,
};
use crate::render::render;


pub const OFFLOAD_THRESHOLD_BYTES: usize = 10_000;

const MAX_ERROR_DETAIL_BYTES: usize = 2048;

#[derive(Clone)]
pub struct ModelConfig {
    pub model: String,
    pub api_base: String,
    pub api_key: String,
    pub limits: Limits,
    pub session_id: String,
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

#[derive(Clone, Debug, PartialEq)]
pub struct SummaryCompletion {
    pub text: String,
    pub usage: Usage,
    pub cost_usd: f64,
}

pub trait Model: Send + Sync {
    fn query(&self, messages: &[Message], remaining: Option<Duration>) -> Result<QueryResult>;
    fn summarize(
        &self,
        model_override: Option<&str>,
        system: &str,
        user: &str,
        remaining: Option<Duration>,
    ) -> Result<SummaryCompletion>;
    fn format_observation_messages(&self, actions: &[Action], outputs: &[EnvOutput]) -> Vec<Message>;
    fn redact(&self, text: &str) -> String;
    fn serialize_info(&self) -> Value;
    fn rotate_session_id(&self) {}
}

pub fn new_session_id() -> String {
    let mut bytes = [0u8; 16];
    let from_os = std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .is_ok();
    if from_os {
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        return format!(
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
        );
    }
    fallback_session_id()
}

fn fallback_session_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::SeqCst);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut state = (std::process::id() as u128).rotate_left(64)
        ^ nanos.rotate_left(21)
        ^ (counter as u128).rotate_left(97);
    let mut bytes = [0u8; 16];
    for chunk in bytes.chunks_mut(8) {
        state = state
            .wrapping_mul(0x2360ed051fc65da44385df649fccf645)
            .wrapping_add(0x9e3779b97f4a7c15);
        let word = (state >> 64) as u64 ^ state as u64;
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_session_ids_are_unique_uuid_v4_and_bounded() {
        let first = fallback_session_id();
        let second = fallback_session_id();
        assert_ne!(first, second);
        for id in [&first, &second] {
            assert_eq!(id.len(), 36, "id: {id}");
            assert_eq!(id.as_bytes()[14], b'4', "version nibble: {id}");
            assert!(
                matches!(id.as_bytes()[19], b'8' | b'9' | b'a' | b'b'),
                "variant nibble: {id}"
            );
            assert!(id.bytes().all(|byte| (0x20..=0x7e).contains(&byte)), "not printable ASCII: {id}");
        }
    }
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

fn bash_parameters() -> Value {
    json!({
        "type": "object",
        "properties": {
            "command": {
                "type": "string",
                "description": "The bash command to execute"
            }
        },
        "required": ["command"],
        "additionalProperties": false
    })
}

fn agent_parameters() -> Value {
    json!({
        "type": "object",
        "properties": {
            "prompt": {"type": "string", "description": "The task prompt for the subagent"},
            "description": {"type": "string", "description": "A short description of the work"},
            "subagent_type": {"type": "string", "description": "The role name to run"},
            "name": {"type": "string", "description": "Optional unique name for the subagent"},
            "model": {"type": "string", "description": "Optional model override"},
            "max_turns": {"type": "integer", "minimum": 1, "description": "Optional turn limit for the child"},
            "run_in_background": {"type": "boolean", "default": true, "description": "Run without waiting inline"},
            "resume": {"type": "string", "description": "Finished agent id or name to resume"},
            "inherit_context": {"type": "boolean", "default": false, "description": "Seed the child with projected parent context"}
        },
        "required": ["prompt", "description", "subagent_type"],
        "additionalProperties": false
    })
}

fn get_result_parameters() -> Value {
    json!({
        "type": "object",
        "properties": {
            "agent_id": {"type": "string", "description": "Agent id or name"},
            "wait": {"type": "boolean", "default": false, "description": "Wait for the subagent to finish"},
            "verbose": {"type": "boolean", "default": false, "description": "Include the subagent's messages"}
        },
        "required": ["agent_id"],
        "additionalProperties": false
    })
}

fn steer_parameters() -> Value {
    json!({
        "type": "object",
        "properties": {
            "agent_id": {"type": "string", "description": "Agent id or name"},
            "message": {"type": "string", "description": "Steering message to queue"}
        },
        "required": ["agent_id", "message"],
        "additionalProperties": false
    })
}

fn parse_bash_arguments(value: &Value) -> std::result::Result<ActionKind, String> {
    let map = value
        .as_object()
        .ok_or_else(|| "Tool call arguments must be a JSON object.".to_string())?;
    if let Some(extra) = map.keys().find(|key| key.as_str() != "command") {
        return Err(format!("Unknown argument '{extra}' in bash tool call."));
    }
    match map.get("command") {
        Some(Value::String(command)) if !command.is_empty() => {
            Ok(ActionKind::Bash { command: command.clone() })
        }
        Some(Value::String(_)) => {
            Err("Bash tool call 'command' must be a non-empty string.".to_string())
        }
        Some(_) => Err("Bash tool call 'command' must be a string.".to_string()),
        None => Err("Missing 'command' argument in bash tool call.".to_string()),
    }
}

fn parse_arguments<T: serde::de::DeserializeOwned>(
    value: &Value,
    tool: &str,
) -> std::result::Result<T, String> {
    serde_json::from_value(value.clone())
        .map_err(|error| format!("Invalid arguments for tool '{tool}': {error}."))
}

fn parse_agent_arguments(value: &Value) -> std::result::Result<ActionKind, String> {
    let request: AgentRequest = parse_arguments(value, TOOL_AGENT)?;
    for (name, text) in [
        ("prompt", &request.prompt),
        ("description", &request.description),
        ("subagent_type", &request.subagent_type),
    ] {
        if text.is_empty() {
            return Err(format!("Agent tool call '{name}' must be a non-empty string."));
        }
    }
    for (name, text) in [
        ("name", &request.name),
        ("model", &request.model),
        ("resume", &request.resume),
    ] {
        if let Some(text) = text {
            if text.is_empty() {
                return Err(format!(
                    "Agent tool call '{name}' must be a non-empty string when provided."
                ));
            }
        }
    }
    if request.max_turns == Some(0) {
        return Err("Agent tool call 'max_turns' must be at least 1.".to_string());
    }
    Ok(ActionKind::Agent(request))
}

fn parse_get_arguments(value: &Value) -> std::result::Result<ActionKind, String> {
    let request: GetSubagentResultRequest = parse_arguments(value, TOOL_GET_RESULT)?;
    if request.agent_id.is_empty() {
        return Err("get_subagent_result tool call 'agent_id' must be a non-empty string.".to_string());
    }
    Ok(ActionKind::GetSubagentResult(request))
}

fn parse_steer_arguments(value: &Value) -> std::result::Result<ActionKind, String> {
    let request: SteerSubagentRequest = parse_arguments(value, TOOL_STEER)?;
    if request.agent_id.is_empty() {
        return Err("steer_subagent tool call 'agent_id' must be a non-empty string.".to_string());
    }
    if request.message.is_empty() {
        return Err("steer_subagent tool call 'message' must be a non-empty string.".to_string());
    }
    Ok(ActionKind::SteerSubagent(request))
}

struct ToolSpec {
    name: &'static str,
    description: &'static str,
    parameters: fn() -> Value,
    requires_subagents: bool,
    parse: fn(&Value) -> std::result::Result<ActionKind, String>,
}

impl ToolSpec {
    fn allowed(&self, allowed: &ToolSet) -> bool {
        !self.requires_subagents || allowed.subagents
    }

    fn schema(&self) -> Value {
        json!({
            "type": "function",
            "function": {
                "name": self.name,
                "description": self.description,
                "parameters": (self.parameters)()
            }
        })
    }

    fn parse_kind(&self, arguments: &Value) -> std::result::Result<ActionKind, String> {
        (self.parse)(arguments)
    }
}

static TOOL_SPECS: [ToolSpec; 4] = [
    ToolSpec {
        name: TOOL_BASH,
        description: "Run one bash command in the project working directory",
        parameters: bash_parameters,
        requires_subagents: false,
        parse: parse_bash_arguments,
    },
    ToolSpec {
        name: TOOL_AGENT,
        description: "Run a typed role subagent, optionally in the background",
        parameters: agent_parameters,
        requires_subagents: true,
        parse: parse_agent_arguments,
    },
    ToolSpec {
        name: TOOL_GET_RESULT,
        description: "Get the status or final result of a subagent",
        parameters: get_result_parameters,
        requires_subagents: true,
        parse: parse_get_arguments,
    },
    ToolSpec {
        name: TOOL_STEER,
        description: "Queue a steering message for a running subagent",
        parameters: steer_parameters,
        requires_subagents: true,
        parse: parse_steer_arguments,
    },
];

fn tool_specs(allowed: &ToolSet) -> Vec<&'static ToolSpec> {
    TOOL_SPECS.iter().filter(|spec| spec.allowed(allowed)).collect()
}

fn must_call_tools(allowed: &ToolSet) -> String {
    let names: Vec<&str> = tool_specs(allowed).iter().map(|spec| spec.name).collect();
    if names.len() == 1 {
        format!("the {} tool with one command argument", names[0])
    } else {
        format!("at least one available tool: {}", names.join(", "))
    }
}

fn format_error_template(allowed: &ToolSet) -> String {
    let mut template = String::from("Tool call error:\n\n<error>\n");
    template.push_str("{{error}}");
    template.push_str("\n</error>\n\nEvery response must call ");
    template.push_str(&must_call_tools(allowed));
    template.push_str(
        ". To finish, issue `echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT` as the only command.",
    );
    template
}

fn parse_one_action(tool_call: &ToolCall, allowed: &ToolSet) -> std::result::Result<Action, String> {
    let Some(spec) = TOOL_SPECS.iter().find(|spec| spec.name == tool_call.function.name) else {
        return Err(format!("Unknown tool '{}'.", tool_call.function.name));
    };
    if !spec.allowed(allowed) {
        return Err(format!("Tool '{}' is not available in this session.", spec.name));
    }
    let value = serde_json::from_str::<Value>(&tool_call.function.arguments)
        .map_err(|error| format!("Error parsing tool call arguments: {error}."))?;
    if !value.is_object() {
        return Err("Tool call arguments must be a JSON object.".to_string());
    }
    let kind = spec.parse_kind(&value)?;
    Ok(Action { tool_call_id: Some(tool_call.id.clone()), kind })
}

pub fn parse_actions(
    tool_calls: &[ToolCall],
    finish_reason: Option<&str>,
    allowed: &ToolSet,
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
        actions.push(parse_one_action(tool_call, allowed)?);
    }
    Ok(actions)
}

pub(crate) fn truncate_head(text: &str, max_bytes: usize) -> (&str, usize) {
    if text.len() <= max_bytes {
        return (text, 0);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], text[end..].chars().count())
}

fn insert_optional_string(
    content: &mut serde_json::Map<String, Value>,
    key: &str,
    value: &Option<String>,
    secret: Option<&str>,
) {
    if let Some(text) = value {
        content.insert(key.to_string(), Value::String(redact_secret(text, secret)));
    }
}

pub fn format_observation_messages(
    actions: &[Action],
    outputs: &[EnvOutput],
    secret: Option<&str>,
) -> Vec<Message> {
    let mut messages = Vec::with_capacity(outputs.len());
    for (index, output) in outputs.iter().enumerate() {
        let action = actions.get(index);
        let tool_call_id = action
            .and_then(|action| action.tool_call_id.clone())
            .unwrap_or_default();
        let redacted_output = redact_secret(&output.output, secret);
        let (visible_output, elided_chars) = truncate_head(&redacted_output, OFFLOAD_THRESHOLD_BYTES);
        let offload_path = output
            .offload_path
            .as_deref()
            .map(|path| redact_secret(path, secret));
        let timestamp = now_unix_secs();
        let (content, extra) = match &output.detail {
            ObservationDetail::Bash { returncode, exception_info } => {
                let command = match action.map(|action| &action.kind) {
                    Some(ActionKind::Bash { command }) => redact_secret(command, secret),
                    _ => String::new(),
                };
                let exception_info = redact_secret(exception_info, secret);
                let mut content = serde_json::Map::new();
                content.insert("command".to_string(), Value::String(command));
                content.insert("returncode".to_string(), json!(returncode));
                content.insert("output".to_string(), Value::String(visible_output.to_string()));
                content.insert("exception_info".to_string(), Value::String(exception_info.clone()));
                content.insert("timestamp".to_string(), json!(timestamp));
                if elided_chars > 0 {
                    content.insert("elided_chars".to_string(), json!(elided_chars));
                }
                if let Some(path) = &offload_path {
                    content.insert("offloaded_path".to_string(), Value::String(path.clone()));
                }
                let extra = json!({
                    "raw_output": redacted_output,
                    "returncode": returncode,
                    "exception_info": exception_info,
                    "timestamp": timestamp,
                });
                (Value::Object(content), extra)
            }
            ObservationDetail::Subagent(observation) => {
                let tool = action.map(|action| action.kind.tool_name()).unwrap_or("");
                let mut content = serde_json::Map::new();
                content.insert("tool".to_string(), Value::String(tool.to_string()));
                insert_optional_string(&mut content, "agent_id", &observation.agent_id, secret);
                insert_optional_string(&mut content, "name", &observation.name, secret);
                insert_optional_string(&mut content, "role", &observation.role, secret);
                content.insert(
                    "status".to_string(),
                    Value::String(redact_secret(&observation.status, secret)),
                );
                insert_optional_string(&mut content, "exit_status", &observation.exit_status, secret);
                if let Some(steps) = observation.steps {
                    content.insert("steps".to_string(), json!(steps));
                }
                if let Some(cost) = observation.cost_usd {
                    if let Some(number) = serde_json::Number::from_f64(cost) {
                        content.insert("cost_usd".to_string(), Value::Number(number));
                    }
                }
                insert_optional_string(&mut content, "trajectory", &observation.trajectory, secret);
                insert_optional_string(&mut content, "message", &observation.message, secret);
                if let Some(verbose) = &observation.verbose_messages {
                    let value = serde_json::to_value(verbose).unwrap_or(Value::Null);
                    let redact = |text: &str| redact_secret(text, secret);
                    content.insert("messages".to_string(), redact_json(value, &redact));
                }
                match observation.status.as_str() {
                    "finished" => {
                        content.insert(
                            "result".to_string(),
                            Value::String(visible_output.to_string()),
                        );
                    }
                    "error" | "rejected" => {
                        if !visible_output.is_empty() {
                            content.insert(
                                "error".to_string(),
                                Value::String(visible_output.to_string()),
                            );
                        }
                    }
                    _ => {
                        if !visible_output.is_empty() && !content.contains_key("message") {
                            content.insert(
                                "message".to_string(),
                                Value::String(visible_output.to_string()),
                            );
                        }
                    }
                }
                if elided_chars > 0 {
                    content.insert("elided_chars".to_string(), json!(elided_chars));
                }
                if let Some(path) = &offload_path {
                    content.insert("offloaded_path".to_string(), Value::String(path.clone()));
                }
                let mut extra_map = serde_json::Map::new();
                if !redacted_output.is_empty() {
                    extra_map.insert("raw_output".to_string(), Value::String(redacted_output));
                }
                extra_map.insert("tool".to_string(), Value::String(tool.to_string()));
                extra_map.insert("timestamp".to_string(), json!(timestamp));
                (Value::Object(content), Value::Object(extra_map))
            }
            ObservationDetail::Skipped { tool: detail_tool, reason } => {
                let tool = action
                    .map(|action| action.kind.tool_name().to_string())
                    .unwrap_or_else(|| detail_tool.clone());
                let tool = redact_secret(&tool, secret);
                let mut content = serde_json::Map::new();
                content.insert("tool".to_string(), Value::String(tool.clone()));
                content.insert("status".to_string(), Value::String("skipped".to_string()));
                content.insert(
                    "reason".to_string(),
                    Value::String(redact_secret(reason, secret)),
                );
                let extra = json!({"tool": tool, "timestamp": timestamp});
                (Value::Object(content), extra)
            }
        };
        messages.push(Message::tool(tool_call_id, content.to_string(), extra));
    }
    messages
}

pub struct OpenAiModel {
    config: ModelConfig,
    allowed_tools: ToolSet,
    agent: ureq::Agent,
    session_id: Mutex<String>,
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
    let cached_tokens = match map.get("prompt_tokens_details") {
        None | Some(Value::Null) => 0,
        Some(Value::Object(details)) => parse_token_field(
            details.get("cached_tokens"),
            "prompt_tokens_details.cached_tokens",
        )?,
        Some(_) => {
            return Err("Model response usage.prompt_tokens_details must be an object.".to_string())
        }
    };
    if cached_tokens > prompt_tokens {
        return Err(format!(
            "Model response usage.prompt_tokens_details.cached_tokens must not exceed prompt_tokens ({cached_tokens} > {prompt_tokens})."
        ));
    }
    Ok(Usage {
        prompt_tokens,
        completion_tokens,
        cached_tokens,
    })
}

fn usage_json(usage: &Usage) -> Value {
    json!({
        "prompt_tokens": usage.prompt_tokens,
        "completion_tokens": usage.completion_tokens,
        "cached_tokens": usage.cached_tokens,
    })
}

fn format_error_result(
    reason: &str,
    cost: f64,
    usage: &Usage,
    response: Option<Value>,
    allowed: &ToolSet,
) -> QueryResult {
    let mut vars = BTreeMap::new();
    vars.insert("error".to_string(), reason.to_string());
    let template = format_error_template(allowed);
    let content = render(&template, &vars)
        .expect("format error template only uses the error variable");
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
        let session_id = if config.session_id.is_empty() {
            new_session_id()
        } else {
            config.session_id.clone()
        };
        Ok(OpenAiModel {
            config,
            allowed_tools: ToolSet::bash_only(),
            agent,
            session_id: Mutex::new(session_id),
        })
    }

    pub fn with_allowed_tools(mut self, allowed: ToolSet) -> Self {
        self.allowed_tools = allowed;
        self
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
        let tools: Vec<Value> = tool_specs(&self.allowed_tools)
            .into_iter()
            .map(ToolSpec::schema)
            .collect();
        let mut body = json!({
            "model": self.config.model,
            "messages": api_messages,
            "tools": tools,
            "max_tokens": self.config.limits.max_output_tokens,
            "temperature": 0,
        });
        self.apply_reasoning_effort(&mut body);
        body
    }

    fn apply_reasoning_effort(&self, body: &mut Value) {
        if let Some(effort) = &self.config.limits.reasoning_effort {
            body["reasoning_effort"] = json!(effort);
        }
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
        let session_id = self
            .session_id
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let request = self
            .agent
            .post(url)
            .header("Authorization", authorization.as_str())
            .header("CommandCode-Session-Id", session_id.as_str())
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

    fn parse_summary(&self, bytes: &[u8]) -> Result<SummaryCompletion> {
        let value: Value = serde_json::from_slice(bytes)
            .map_err(|error| self.model_error(format!("Invalid JSON in summarization response: {error}")))?;
        let usage = parse_usage(value.get("usage"))
            .map_err(|reason| self.model_error(reason))?;
        let cost = usage.cost_usd(
            self.config.limits.input_cost_per_mtok,
            self.config.limits.output_cost_per_mtok,
            self.config.limits.cache_read_cost_per_mtok,
        );
        let choice = value
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
            .ok_or_else(|| self.model_error("Summarization response has no choices."))?;
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            if reason == "length" {
                return Err(self.model_error("Summarization response stopped at the length limit."));
            }
        }
        let message = choice
            .get("message")
            .and_then(Value::as_object)
            .ok_or_else(|| self.model_error("Summarization response has no message object."))?;
        if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
            if !calls.is_empty() {
                return Err(self.model_error("Summarization response must not contain tool calls."));
            }
        }
        let text = match message.get("content") {
            Some(Value::String(text)) => text.trim().to_string(),
            Some(Value::Null) | None => String::new(),
            Some(_) => return Err(self.model_error("Summarization response content must be a string.")),
        };
        if text.is_empty() {
            return Err(self.model_error("Summarization response content is empty."));
        }
        Ok(SummaryCompletion { text, usage, cost_usd: cost })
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
                    &self.allowed_tools,
                )
            }
        };
        let usage = match parse_usage(value.get("usage")) {
            Ok(usage) => usage,
            Err(reason) => return format_error_result(&reason, 0.0, &Usage::default(), Some(value), &self.allowed_tools),
        };
        let cost = usage.cost_usd(
            self.config.limits.input_cost_per_mtok,
            self.config.limits.output_cost_per_mtok,
            self.config.limits.cache_read_cost_per_mtok,
        );
        let Some(choices) = value.get("choices").and_then(Value::as_array) else {
            return format_error_result(
                "Model response has no choices array.",
                cost,
                &usage,
                Some(value),
                &self.allowed_tools,
            );
        };
        let Some(choice) = choices.first() else {
            return format_error_result(
                "Model response choices array is empty.",
                cost,
                &usage,
                Some(value),
                &self.allowed_tools,
            );
        };
        let Some(message_value) = choice.get("message") else {
            return format_error_result(
                "Model response choice has no message object.",
                cost,
                &usage,
                Some(value),
                &self.allowed_tools,
            );
        };
        if !message_value.is_object() {
            return format_error_result(
                "Model response choice message is not an object.",
                cost,
                &usage,
                Some(value),
                &self.allowed_tools,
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
                    &self.allowed_tools,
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
                    &self.allowed_tools,
                )
            }
        };
        let reasoning_content = match message_value.get("reasoning_content") {
            None | Some(Value::Null) => None,
            Some(Value::String(reasoning)) => Some(reasoning.clone()),
            Some(_) => {
                return format_error_result(
                    "Model response message reasoning_content must be a string or null.",
                    cost,
                    &usage,
                    Some(value),
                    &self.allowed_tools,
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
                            &self.allowed_tools,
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
                    &self.allowed_tools,
                )
            }
        };
        if tool_calls.is_empty() {
            let reason = match finish_reason {
                Some("stop") => {
                    format!("Model stopped without calling a tool; every response must call {}.", must_call_tools(&self.allowed_tools))
                }
                Some(reason) => {
                    format!("No tool calls found in the response (finish_reason: {reason}).")
                }
                None => "No tool calls found in the response.".to_string(),
            };
            return format_error_result(&reason, cost, &usage, Some(value), &self.allowed_tools);
        }
        let actions = match parse_actions(&tool_calls, finish_reason, &self.allowed_tools) {
            Ok(actions) => actions,
            Err(reason) => return format_error_result(&reason, cost, &usage, Some(value), &self.allowed_tools),
        };
        let extra = json!({
            "actions": actions,
            "cost": cost,
            "usage": usage_json(&usage),
            "response": value,
        });
        let mut message = Message::assistant(content, tool_calls, extra);
        message.reasoning_content = reasoning_content;
        QueryResult::Message(message)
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

    fn summarize(
        &self,
        model_override: Option<&str>,
        system: &str,
        user: &str,
        remaining: Option<Duration>,
    ) -> Result<SummaryCompletion> {
        let model = model_override
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(&self.config.model)
            .to_string();
        let mut body = json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user},
            ],
            "max_tokens": self.config.limits.max_output_tokens,
            "temperature": 0,
        });
        self.apply_reasoning_effort(&mut body);
        let url = self.endpoint();
        let timeout = self.effective_timeout(remaining);
        let max_response_bytes = self.config.limits.max_response_bytes;
        let mut last_error = String::new();
        let mut bytes = None;
        for attempt in 0..=self.config.limits.retries {
            match self.attempt(&url, &body, timeout, max_response_bytes) {
                AttemptOutcome::Body(body) => {
                    bytes = Some(body);
                    break;
                }
                AttemptOutcome::Retryable { message, retry_after } => {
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
        let Some(bytes) = bytes else {
            return Err(self.model_error(format!(
                "summarization request failed after {} attempt(s): {}",
                self.config.limits.retries + 1,
                last_error
            )));
        };
        self.parse_summary(&bytes)
    }

    fn format_observation_messages(&self, actions: &[Action], outputs: &[EnvOutput]) -> Vec<Message> {
        format_observation_messages(actions, outputs, Some(&self.config.api_key))
    }

    fn redact(&self, text: &str) -> String {
        redact_secret(text, Some(&self.config.api_key))
    }

    fn serialize_info(&self) -> Value {
        let mut info = self.config.redacted();
        if let Some(map) = info.as_object_mut() {
            let session_id = self
                .session_id
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            map.insert("session_id".to_string(), json!(session_id));
        }
        info
    }

    fn rotate_session_id(&self) {
        let mut session_id = self
            .session_id
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *session_id = new_session_id();
    }
}
