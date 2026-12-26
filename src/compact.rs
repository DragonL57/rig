use crate::config::Limits;
use crate::message::{CompactionState, Message};

pub const COMPACTION_PROMPT_VERSION: &str = "compaction-1";

const TOOL_RESULT_CHAR_LIMIT: usize = 2000;

const SUMMARY_SECTIONS: &str = "\
Produce a structured summary with exactly these sections:
## Goal
## Constraints & Preferences
## Progress
### Done
### In Progress
### Blocked
## Key Decisions
## Next Steps
## Critical Context";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompactionSettings {
    pub context_window_tokens: u64,
    pub reserve_tokens: u64,
    pub keep_tokens: u64,
}

impl CompactionSettings {
    pub fn from_limits(limits: &Limits) -> Self {
        CompactionSettings {
            context_window_tokens: limits.context_window_tokens,
            reserve_tokens: limits.compact_reserve_tokens,
            keep_tokens: limits.compact_keep_tokens,
        }
    }

    pub fn enabled(&self) -> bool {
        self.context_window_tokens > 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SummaryKind {
    History,
    Update,
    TurnPrefix,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SummaryPrompt {
    pub system: String,
    pub user: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompactionPlan {
    pub history_start_index: usize,
    pub history_end_index: usize,
    pub first_kept_index: usize,
    pub turn_start_index: Option<usize>,
    pub split_turn: bool,
    pub tokens_before: u64,
    pub prompt_version: &'static str,
}

fn ceil_div4(chars: usize) -> u64 {
    (chars as u64).div_ceil(4)
}

fn estimate_message_tokens(message: &Message) -> u64 {
    let content_chars = message
        .content
        .as_deref()
        .map(|text| text.chars().count())
        .unwrap_or(0);
    let reasoning_chars = message
        .reasoning_content
        .as_deref()
        .map(|text| text.chars().count())
        .unwrap_or(0);
    let tool_calls_chars: usize = message
        .tool_calls
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|call| {
            serde_json::to_string(&call.function)
                .map(|text| text.chars().count())
                .unwrap_or(0)
        })
        .sum();
    let tool_call_id_chars = message
        .tool_call_id
        .as_deref()
        .map(|id| id.chars().count())
        .unwrap_or(0);
    ceil_div4(content_chars)
        + ceil_div4(reasoning_chars)
        + ceil_div4(tool_calls_chars)
        + ceil_div4(tool_call_id_chars)
}

fn usage_baseline(message: &Message) -> Option<u64> {
    if message.role != "assistant" {
        return None;
    }
    let usage = message.extra.as_ref()?.get("usage")?.as_object()?;
    let prompt_tokens = usage.get("prompt_tokens")?.as_u64()?;
    let completion_tokens = usage.get("completion_tokens")?.as_u64()?;
    let total = prompt_tokens.saturating_add(completion_tokens);
    if total == 0 {
        return None;
    }
    Some(total)
}

pub fn estimate_context_tokens(messages: &[Message]) -> u64 {
    let baseline = messages
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, message)| message.role != "exit")
        .find_map(|(index, message)| usage_baseline(message).map(|tokens| (index, tokens)));
    match baseline {
        Some((index, tokens)) => {
            let trailing: u64 = messages[index + 1..]
                .iter()
                .filter(|message| message.role != "exit")
                .map(estimate_message_tokens)
                .sum();
            tokens.saturating_add(trailing)
        }
        None => messages
            .iter()
            .filter(|message| message.role != "exit")
            .map(estimate_message_tokens)
            .sum(),
    }
}

pub fn should_compact(messages: &[Message], settings: &CompactionSettings) -> bool {
    if !settings.enabled() || settings.context_window_tokens <= settings.reserve_tokens {
        return false;
    }
    estimate_context_tokens(messages) > settings.context_window_tokens - settings.reserve_tokens
}

fn is_cut_point(message: &Message) -> bool {
    message.role == "user" || message.role == "assistant"
}

pub fn plan_compaction(
    messages: &[Message],
    settings: &CompactionSettings,
    previous: Option<&CompactionState>,
) -> Option<CompactionPlan> {
    if messages.len() <= 1 || messages[0].role != "system" || !settings.enabled() {
        return None;
    }
    let start = previous.map(|state| state.first_kept_index).unwrap_or(1);
    if start >= messages.len() {
        return None;
    }
    let mut accumulated: u64 = 0;
    let mut chosen: Option<usize> = None;
    for index in (start..messages.len()).rev() {
        let message = &messages[index];
        if message.role == "exit" {
            continue;
        }
        accumulated = accumulated.saturating_add(estimate_message_tokens(message));
        if is_cut_point(message) && accumulated >= settings.keep_tokens {
            chosen = Some(index);
            break;
        }
    }
    let first_kept_index = match chosen {
        Some(index) => index,
        None => (start..messages.len()).find(|&index| is_cut_point(&messages[index]))?,
    };
    if first_kept_index <= start {
        return None;
    }
    let (split_turn, turn_start_index, history_end_index) =
        if messages[first_kept_index].role == "assistant" {
            match (start..first_kept_index)
                .rev()
                .find(|&index| messages[index].role == "user")
            {
                Some(user_index) if user_index > start => (true, Some(user_index), user_index),
                _ => (false, None, first_kept_index),
            }
        } else {
            (false, None, first_kept_index)
        };
    if history_end_index <= start {
        return None;
    }
    Some(CompactionPlan {
        history_start_index: start,
        history_end_index,
        first_kept_index,
        turn_start_index,
        split_turn,
        tokens_before: estimate_context_tokens(messages),
        prompt_version: COMPACTION_PROMPT_VERSION,
    })
}

fn truncate_tool_result(text: &str) -> String {
    let total = text.chars().count();
    if total <= TOOL_RESULT_CHAR_LIMIT {
        return text.to_string();
    }
    let head: String = text.chars().take(TOOL_RESULT_CHAR_LIMIT).collect();
    let remaining = total - TOOL_RESULT_CHAR_LIMIT;
    format!("{head}...[truncated {remaining} chars]")
}

fn serialize_messages(messages: &[Message], redact: &dyn Fn(&str) -> String) -> String {
    let mut lines: Vec<String> = Vec::new();
    for message in messages {
        match message.role.as_str() {
            "exit" => {}
            "user" => {
                let content = redact(message.content.as_deref().unwrap_or(""));
                lines.push(format!("[User]: {content}"));
            }
            "assistant" => {
                if let Some(content) = message.content.as_deref() {
                    if !content.is_empty() {
                        lines.push(format!("[Assistant]: {}", redact(content)));
                    }
                }
                if let Some(calls) = &message.tool_calls {
                    for call in calls {
                        let name = redact(&call.function.name);
                        let arguments = redact(&call.function.arguments);
                        lines.push(format!("[Assistant tool calls]: {name} {arguments}"));
                    }
                }
            }
            "tool" => {
                let content = redact(message.content.as_deref().unwrap_or(""));
                lines.push(format!("[Tool result]: {}", truncate_tool_result(&content)));
            }
            _ => {}
        }
    }
    lines.join("\n")
}

pub fn build_summary_prompt(
    previous_summary: Option<&str>,
    messages: &[Message],
    kind: SummaryKind,
    redact: &dyn Fn(&str) -> String,
) -> SummaryPrompt {
    let system = match kind {
        SummaryKind::History => format!(
            "You summarize conversation history for an AI coding agent so it can continue work within its context window.\n{SUMMARY_SECTIONS}\nKeep concrete file paths, commands, identifiers, errors, and decisions. Do not invent facts.\nPrompt version: {COMPACTION_PROMPT_VERSION}"
        ),
        SummaryKind::Update => format!(
            "You update an existing conversation summary for an AI coding agent so it can continue work within its context window.\n{SUMMARY_SECTIONS}\nPreserve accurate information from the previous summary, remove stale details, and add new facts, decisions, and progress from the new messages.\nPrompt version: {COMPACTION_PROMPT_VERSION}"
        ),
        SummaryKind::TurnPrefix => format!(
            "You summarize the partial turn that was cut off before the kept conversation for an AI coding agent.\n{SUMMARY_SECTIONS}\nFocus on what the assistant was doing, the tool calls it made, and what remains to be done in this turn.\nPrompt version: {COMPACTION_PROMPT_VERSION}"
        ),
    };
    let serialized = serialize_messages(messages, redact);
    let user = match (kind, previous_summary) {
        (SummaryKind::Update, Some(previous)) => {
            let previous = redact(previous);
            format!("<previous-summary>\n{previous}\n</previous-summary>\n\n{serialized}")
        }
        _ => serialized,
    };
    SummaryPrompt { system, user }
}

pub fn project_messages(messages: &[Message], state: Option<&CompactionState>) -> Vec<Message> {
    match state {
        None => messages
            .iter()
            .filter(|message| message.role != "exit")
            .cloned()
            .collect(),
        Some(state) => {
            if messages.is_empty() {
                return Vec::new();
            }
            let first_kept_index = state.first_kept_index.min(messages.len());
            let mut projected = Vec::with_capacity(messages.len() - first_kept_index + 2);
            projected.push(messages[0].clone());
            projected.push(Message::user(format!(
                "The conversation history before this point was compacted into the following summary:\n\n<summary>\n{}\n</summary>",
                state.summary
            )));
            projected.extend(
                messages[first_kept_index..]
                    .iter()
                    .filter(|message| message.role != "exit")
                    .cloned(),
            );
            projected
        }
    }
}
