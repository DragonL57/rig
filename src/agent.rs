use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::compact::{
    build_summary_prompt, plan_compaction, project_messages, should_compact, CompactionSettings,
    SummaryKind,
};
use crate::config::Limits;
use crate::env::{Environment, ExecOutcome};
use crate::error::{RigError, Result};
use crate::harness::AllowedSubagents;
use crate::message::{
    redact_json, Action, ActionKind, AgentRequest, CompactionRecord, CompactionState, EnvOutput,
    GetSubagentResultRequest, Message, ObservationDetail, SessionSnapshot, SteerSubagentRequest,
    SubagentObservation, Usage,
};
use crate::model::{Model, QueryResult, OFFLOAD_THRESHOLD_BYTES};
use crate::render::render;
use crate::subagent::{
    AgentStatus, ChildAccounting, GetOutcome, Notification, SpawnSpec, SteerOutcome,
    SubagentControl, SubagentManager, WaitAllOutcome,
};
use crate::transcript::Transcript;

pub const MAX_CONSECUTIVE_FORMAT_ERRORS: u32 = 3;

pub fn runs_dir(cwd: &Path) -> PathBuf {
    cwd.join(".rig").join("runs")
}

const OFFLOAD_FILE_CAP_BYTES: usize = 1_048_576;
const OFFLOAD_TRUNCATION_NOTE_RESERVE: usize = 64;

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct TrajectoryWriter {
    path: PathBuf,
}

fn char_boundary_at_or_before(text: &str, max_bytes: usize) -> usize {
    let mut end = max_bytes.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    end
}

fn cap_offload_output(text: &str) -> String {
    if text.len() <= OFFLOAD_FILE_CAP_BYTES {
        return text.to_string();
    }
    let end = char_boundary_at_or_before(
        text,
        OFFLOAD_FILE_CAP_BYTES.saturating_sub(OFFLOAD_TRUNCATION_NOTE_RESERVE),
    );
    let elided = text.len() - end;
    let mut capped = String::with_capacity(end + OFFLOAD_TRUNCATION_NOTE_RESERVE);
    capped.push_str(&text[..end]);
    capped.push_str(&format!("\n[output truncated: {elided} bytes elided]"));
    capped
}

impl TrajectoryWriter {
    pub fn new(path: PathBuf) -> Self {
        TrajectoryWriter { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn run_dir(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new("."))
    }

    pub fn save(&self, data: &Value) -> Result<()> {
        let parent = match self.path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        };
        std::fs::create_dir_all(parent).map_err(|error| {
            RigError::io(
                format!("cannot create trajectory directory {}", parent.display()),
                error,
            )
        })?;
        let bytes = serde_json::to_vec_pretty(data)
            .map_err(|error| RigError::json("serialize trajectory", error))?;
        let file_name = self
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("trajectory.json");
        let sequence = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(
            ".{file_name}.tmp-{}-{sequence}",
            std::process::id()
        ));
        let result = std::fs::write(&temp_path, bytes)
            .and_then(|_| std::fs::rename(&temp_path, &self.path));
        if let Err(error) = result {
            let _ = std::fs::remove_file(&temp_path);
            return Err(RigError::io(
                format!("cannot write trajectory {}", self.path.display()),
                error,
            ));
        }
        Ok(())
    }

    pub fn offload_output(&self, step: u32, index: usize, redacted_output: &str) -> Result<String> {
        let outputs_dir = self.run_dir().join("outputs");
        std::fs::create_dir_all(&outputs_dir).map_err(|error| {
            RigError::io(
                format!("cannot create output directory {}", outputs_dir.display()),
                error,
            )
        })?;
        let content = cap_offload_output(redacted_output);
        let base = format!("step-{step}-{index}");
        let mut suffix = 0u64;
        loop {
            let file_name = if suffix == 0 {
                format!("{base}.txt")
            } else {
                format!("{base}-{suffix}.txt")
            };
            let path = outputs_dir.join(&file_name);
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    if let Err(error) = file.write_all(content.as_bytes()) {
                        drop(file);
                        let _ = std::fs::remove_file(&path);
                        return Err(RigError::io(
                            format!("cannot write offloaded output {}", path.display()),
                            error,
                        ));
                    }
                    return Ok(format!("outputs/{file_name}"));
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    suffix += 1;
                }
                Err(error) => {
                    return Err(RigError::io(
                        format!("cannot create offloaded output {}", path.display()),
                        error,
                    ))
                }
            }
        }
    }

    pub fn prune_runs(cwd: &Path, keep: usize) -> Result<()> {
        let runs_dir = runs_dir(cwd);
        let entries = match std::fs::read_dir(&runs_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(RigError::io(
                    format!("cannot read run directory {}", runs_dir.display()),
                    error,
                ))
            }
        };
        let mut run_dirs = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| {
                RigError::io(
                    format!("cannot read run directory {}", runs_dir.display()),
                    error,
                )
            })?;
            let file_type = entry.file_type().map_err(|error| {
                RigError::io(
                    format!("cannot inspect run entry {}", entry.path().display()),
                    error,
                )
            })?;
            if file_type.is_dir() {
                run_dirs.push(entry.path());
            }
        }
        run_dirs.sort();
        if run_dirs.len() <= keep {
            return Ok(());
        }
        for path in run_dirs.iter().take(run_dirs.len() - keep) {
            std::fs::remove_dir_all(path).map_err(|error| {
                RigError::io(
                    format!("cannot prune run directory {}", path.display()),
                    error,
                )
            })?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct AgentConfig {
    pub system_text: String,
    pub instance_template: String,
    pub limits: Limits,
    pub max_consecutive_format_errors: u32,
    pub trajectory: Option<TrajectoryWriter>,
}

#[derive(Clone, Debug)]
pub struct RunMetadata {
    pub model: String,
    pub task_id: String,
    pub cwd: PathBuf,
    pub harness_home: PathBuf,
}

struct ActionExecution {
    output: EnvOutput,
    submission: Option<String>,
}

enum ActionError {
    Env(String),
    Rig(RigError),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunOutcome {
    pub exit_status: String,
    pub submission: String,
    pub cost_usd: f64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_tokens: u64,
    pub steps: u32,
    pub messages: usize,
    pub trajectory_path: Option<String>,
}

pub struct Agent<M: Model, E: Environment> {
    model: M,
    env: E,
    config: AgentConfig,
    messages: Vec<Message>,
    cost_usd: f64,
    prompt_tokens: u64,
    completion_tokens: u64,
    cached_tokens: u64,
    n_calls: u32,
    total_calls: u32,
    compaction: Option<CompactionState>,
    compactions: Vec<CompactionRecord>,
    compaction_cost_usd: f64,
    subagent_calls: u32,
    subagent_steps: u32,
    subagent_cost_usd: f64,
    subagent_launcher: Option<Arc<SubagentManager>>,
    subagent_depth: u32,
    allowed_subagents: AllowedSubagents,
    run_metadata: Option<RunMetadata>,
    pending_restore: Option<SessionSnapshot>,
    pending_seed: Option<Vec<Message>>,
    session_mode: bool,
    // Invariant: transcript is Some exactly when session_mode is true.
    transcript: Option<Transcript>,
}

fn limits_value(limits: &Limits) -> Value {
    serde_json::json!({
        "max_steps": limits.max_steps,
        "time_limit_secs": limits.time_limit_secs,
        "command_timeout_secs": limits.command_timeout_secs,
        "request_timeout_secs": limits.request_timeout_secs,
        "max_output_tokens": limits.max_output_tokens,
        "max_response_bytes": limits.max_response_bytes,
        "retries": limits.retries,
        "retry_base_ms": limits.retry_base_ms,
        "cost_limit_usd": limits.cost_limit_usd,
        "input_cost_per_mtok": limits.input_cost_per_mtok,
        "output_cost_per_mtok": limits.output_cost_per_mtok,
        "cache_read_cost_per_mtok": limits.cache_read_cost_per_mtok,
        "keep_runs": limits.keep_runs,
        "context_window_tokens": limits.context_window_tokens,
        "compact_reserve_tokens": limits.compact_reserve_tokens,
        "compact_keep_tokens": limits.compact_keep_tokens,
        "compact_model": limits.compact_model,
        "reasoning_effort": limits.reasoning_effort,
        "max_subagents": limits.max_subagents,
        "subagent_depth": limits.subagent_depth,
    })
}

fn status_str(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Queued => "queued",
        AgentStatus::Running => "running",
        AgentStatus::Finished => "finished",
    }
}

fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push_str("...");
    out
}

fn subagent_observation(output: String, observation: SubagentObservation) -> EnvOutput {
    EnvOutput {
        output,
        offload_path: None,
        detail: ObservationDetail::Subagent(observation),
    }
}

fn subagent_error(message: String) -> EnvOutput {
    subagent_observation(
        message.clone(),
        SubagentObservation {
            status: "error".to_string(),
            message: Some(message),
            ..SubagentObservation::default()
        },
    )
}

impl<M: Model, E: Environment> Agent<M, E> {
    pub fn new(model: M, env: E, config: AgentConfig) -> Self {
        Agent {
            model,
            env,
            config,
            messages: Vec::new(),
            cost_usd: 0.0,
            prompt_tokens: 0,
            completion_tokens: 0,
            cached_tokens: 0,
            n_calls: 0,
            total_calls: 0,
            compaction: None,
            compactions: Vec::new(),
            compaction_cost_usd: 0.0,
            subagent_calls: 0,
            subagent_steps: 0,
            subagent_cost_usd: 0.0,
            subagent_launcher: None,
            subagent_depth: 0,
            allowed_subagents: AllowedSubagents::None,
            run_metadata: None,
            pending_restore: None,
            pending_seed: None,
            session_mode: false,
            transcript: None,
        }
    }

    pub fn set_subagent_launcher(&mut self, manager: Arc<SubagentManager>) {
        self.subagent_launcher = Some(manager);
    }

    pub fn set_session_mode(&mut self, enabled: bool) {
        self.session_mode = enabled;
        self.transcript = enabled.then(|| Transcript::new(std::io::stdout().is_terminal()));
    }

    pub fn set_subagent_scope(&mut self, depth: u32, allowed: AllowedSubagents) {
        self.subagent_depth = depth;
        self.allowed_subagents = allowed;
    }

    pub fn set_run_metadata(&mut self, metadata: RunMetadata) {
        self.run_metadata = Some(metadata);
    }

    pub fn restore_session(&mut self, snapshot: SessionSnapshot) {
        self.pending_restore = Some(snapshot);
    }

    pub fn seed_inherited_context(&mut self, messages: Vec<Message>) {
        self.pending_seed = Some(messages);
    }

    pub fn snapshot_session(&self) -> SessionSnapshot {
        SessionSnapshot {
            messages: self
                .messages
                .iter()
                .filter(|message| message.role != "exit")
                .cloned()
                .collect(),
            compaction: self.compaction.clone(),
            compactions: self.compactions.clone(),
        }
    }

    pub fn reset_session(&mut self) {
        if self.session_mode {
            if let Some(manager) = self.subagent_launcher.clone() {
                let _ = manager.cancel_all_and_join();
            }
        }
        self.model.rotate_session_id();
        self.messages = vec![Message::system(self.config.system_text.clone())];
        self.compaction = None;
        self.compactions.clear();
        self.compaction_cost_usd = 0.0;
        self.cost_usd = 0.0;
        self.prompt_tokens = 0;
        self.completion_tokens = 0;
        self.cached_tokens = 0;
        self.n_calls = 0;
        self.total_calls = 0;
        self.subagent_calls = 0;
        self.subagent_steps = 0;
        self.subagent_cost_usd = 0.0;
        self.pending_restore = None;
        self.pending_seed = None;
    }

    pub fn close_session(&mut self) {
        if !self.session_mode {
            return;
        }
        if let Some(manager) = self.subagent_launcher.clone() {
            let accounting = manager.cancel_all_and_join();
            self.apply_accounting(&accounting);
            manager.shutdown_workers();
        }
    }

    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    fn remaining_wall_time(limits: &Limits, started: Instant) -> Option<Duration> {
        if limits.time_limit_secs == 0 {
            None
        } else {
            Some(Duration::from_secs(limits.time_limit_secs).saturating_sub(started.elapsed()))
        }
    }

    fn save_trajectory(&self, exit_status: &str, submission: &str) -> Result<()> {
        if let Some(writer) = &self.config.trajectory {
            let data = self.serialize(exit_status, submission);
            writer.save(&data)?;
        }
        Ok(())
    }

    fn outcome(&self, exit_status: &str, submission: &str) -> RunOutcome {
        RunOutcome {
            exit_status: exit_status.to_string(),
            submission: submission.to_string(),
            cost_usd: self.cost_usd,
            steps: self.n_calls,
            prompt_tokens: self.prompt_tokens,
            completion_tokens: self.completion_tokens,
            cached_tokens: self.cached_tokens,
            messages: self.messages.len(),
            trajectory_path: self
                .config
                .trajectory
                .as_ref()
                .map(|writer| writer.path().to_string_lossy().into_owned()),
        }
    }

    fn finish(&mut self, exit_status: &str, submission: &str, content: String) -> Result<RunOutcome> {
        self.messages
            .push(Message::exit(exit_status, submission, content));
        self.save_trajectory(exit_status, submission)?;
        Ok(self.outcome(exit_status, submission))
    }

    fn apply_accounting(&mut self, accounting: &[ChildAccounting]) {
        for item in accounting {
            self.subagent_steps = self.subagent_steps.saturating_add(item.steps);
            self.subagent_cost_usd += item.cost_usd;
            self.cost_usd += item.cost_usd;
        }
    }

    fn record_usage(&mut self, usage: &Usage) {
        self.prompt_tokens = self.prompt_tokens.saturating_add(usage.prompt_tokens);
        self.completion_tokens = self.completion_tokens.saturating_add(usage.completion_tokens);
        self.cached_tokens = self.cached_tokens.saturating_add(usage.cached_tokens);
    }

    fn fatal_finish(&mut self, exit_status: &str, content: String, is_root: bool) -> Result<RunOutcome> {
        if is_root {
            if let Some(manager) = self.subagent_launcher.clone() {
                let accounting = manager.cancel_all_and_join();
                self.apply_accounting(&accounting);
                if !self.session_mode {
                    manager.shutdown_workers();
                }
            }
        }
        self.finish(exit_status, "", content)
    }

    fn append_observations(&mut self, actions: &[Action], outputs: &[EnvOutput]) {
        if outputs.is_empty() {
            return;
        }
        let observations = self.model.format_observation_messages(actions, outputs);
        self.messages.extend(observations);
        if let Some(transcript) = &self.transcript {
            let redact = |text: &str| self.model.redact(text);
            transcript.print_observations(actions, outputs, &redact);
        }
    }

    fn append_notifications(&mut self, notifications: &[Notification]) {
        if notifications.is_empty() {
            return;
        }
        let mut text = String::from("Background subagent results:");
        for notification in notifications {
            let name = notification.name.as_deref().unwrap_or("-");
            let result = truncate_chars(&notification.submission, 1000);
            text.push_str(&format!(
                "\n- {} ({}, {}) exit_status={} steps={} cost_usd={:.4} result: {}",
                notification.agent_id,
                name,
                notification.role,
                notification.exit_status,
                notification.total_steps,
                notification.total_cost_usd,
                result
            ));
            text.push_str(&format!(
                "\n  hint: call get_subagent_result with agent_id \"{}\" for the full result",
                notification.agent_id
            ));
        }
        self.messages.push(Message::user(self.model.redact(&text)));
        if let Some(transcript) = &self.transcript {
            let redact = |text: &str| self.model.redact(text);
            transcript.print_background(notifications, &redact);
        }
    }

    fn finalize_output(&self, output: &mut EnvOutput, step: u32, index: usize) -> Result<()> {
        output.output = self.model.redact(&output.output);
        if let Some(writer) = &self.config.trajectory {
            if output.output.len() > OFFLOAD_THRESHOLD_BYTES {
                let path = writer.offload_output(step, index, &output.output)?;
                output.offload_path = Some(path);
            }
        }
        Ok(())
    }

    fn compact_if_needed(
        &mut self,
        limits: &Limits,
        remaining: Option<Duration>,
    ) -> std::result::Result<bool, String> {
        let settings = CompactionSettings::from_limits(limits);
        if !should_compact(&self.messages, &settings) {
            return Ok(false);
        }
        let Some(plan) = plan_compaction(&self.messages, &settings, self.compaction.as_ref()) else {
            return Err("no cut point leaves a summarizable history while context exceeds the window".to_string());
        };
        if plan.history_end_index <= plan.history_start_index {
            return Err("the planned history span is empty while context exceeds the window".to_string());
        }
        let kind = if self.compaction.is_some() {
            SummaryKind::Update
        } else {
            SummaryKind::History
        };
        let previous = self.compaction.as_ref().map(|state| state.summary.clone());
        let (prompt, turn_prompt) = {
            let redact = |text: &str| self.model.redact(text);
            let prompt = build_summary_prompt(
                previous.as_deref(),
                &self.messages[plan.history_start_index..plan.history_end_index],
                kind,
                &redact,
            );
            let turn_prompt = if plan.split_turn {
                let turn_start = plan
                    .turn_start_index
                    .ok_or_else(|| "split turn plan is missing its turn start".to_string())?;
                Some(build_summary_prompt(
                    None,
                    &self.messages[turn_start..plan.first_kept_index],
                    SummaryKind::TurnPrefix,
                    &redact,
                ))
            } else {
                None
            };
            (prompt, turn_prompt)
        };
        let first = self
            .model
            .summarize(limits.compact_model.as_deref(), &prompt.system, &prompt.user, remaining)
            .map_err(|error| error.to_string())?;
        self.record_usage(&first.usage);
        let mut summary = first.text;
        let mut usage = first.usage;
        let mut cost = first.cost_usd;
        if let Some(turn_prompt) = turn_prompt {
            let second = self
                .model
                .summarize(
                    limits.compact_model.as_deref(),
                    &turn_prompt.system,
                    &turn_prompt.user,
                    remaining,
                )
                .map_err(|error| error.to_string())?;
            self.record_usage(&second.usage);
            summary = format!(
                "{summary}\n\n---\n\n**Turn Context (split turn):**\n\n{}",
                second.text
            );
            usage.prompt_tokens = usage.prompt_tokens.saturating_add(second.usage.prompt_tokens);
            usage.completion_tokens = usage
                .completion_tokens
                .saturating_add(second.usage.completion_tokens);
            usage.cached_tokens = usage
                .cached_tokens
                .saturating_add(second.usage.cached_tokens);
            cost += second.cost_usd;
        }
        let summary = self.model.redact(&summary);
        let model_name = limits
            .compact_model
            .clone()
            .or_else(|| self.run_metadata.as_ref().map(|metadata| metadata.model.clone()))
            .unwrap_or_else(|| "default".to_string());
        let record = CompactionRecord {
            first_kept_index: plan.first_kept_index,
            summarized_end_index: plan.first_kept_index,
            tokens_before: plan.tokens_before,
            summary: summary.clone(),
            usage,
            cost_usd: cost,
            model: model_name,
            prompt_version: plan.prompt_version.to_string(),
            split_turn: plan.split_turn,
        };
        self.compaction = Some(CompactionState {
            summary,
            first_kept_index: plan.first_kept_index,
        });
        self.compactions.push(record);
        self.cost_usd += cost;
        self.compaction_cost_usd += cost;
        Ok(true)
    }

    fn run_agent_action(
        &mut self,
        request: &AgentRequest,
        remaining: Option<Duration>,
        parent_projection: &[Message],
    ) -> EnvOutput {
        let Some(manager) = self.subagent_launcher.clone() else {
            return subagent_error("subagents are not available in this session".to_string());
        };
        let Some(metadata) = self.run_metadata.clone() else {
            return subagent_error("run metadata is not set; cannot spawn a subagent".to_string());
        };
        let remaining_cost_usd = self
            .config
            .limits
            .cost_limit_usd
            .map(|limit| (limit - self.cost_usd).max(0.0));
        let spec = SpawnSpec {
            parent_depth: self.subagent_depth,
            parent_allowed: self.allowed_subagents.clone(),
            parent_model: metadata.model.clone(),
            parent_limits: self.config.limits.clone(),
            parent_messages: if request.inherit_context {
                parent_projection.to_vec()
            } else {
                Vec::new()
            },
            request: request.clone(),
            remaining_wall: remaining,
            remaining_cost_usd,
            task_id: metadata.task_id.clone(),
            cwd: metadata.cwd.clone(),
            harness_home: metadata.harness_home.clone(),
        };
        if request.run_in_background {
            match manager.spawn_background(spec) {
                Ok(handle) => {
                    self.subagent_calls = self.subagent_calls.saturating_add(1);
                    let status = status_str(handle.status).to_string();
                    let output = format!("subagent {} started in background", handle.agent_id);
                    subagent_observation(
                        output,
                        SubagentObservation {
                            agent_id: Some(handle.agent_id),
                            name: handle.name,
                            role: Some(handle.role),
                            status,
                            ..SubagentObservation::default()
                        },
                    )
                }
                Err(error) => subagent_error(self.model.redact(&error.to_string())),
            }
        } else {
            match manager.run_foreground(spec) {
                Ok(outcome) => {
                    self.subagent_calls = self.subagent_calls.saturating_add(1);
                    self.apply_accounting(std::slice::from_ref(&outcome.accounting));
                    let record = outcome.record;
                    let output = record.submission.clone().unwrap_or_default();
                    subagent_observation(
                        output,
                        SubagentObservation {
                            agent_id: Some(record.agent_id),
                            name: record.name,
                            role: Some(record.role),
                            status: "finished".to_string(),
                            exit_status: record.exit_status,
                            steps: Some(record.steps),
                            cost_usd: Some(record.cost_usd),
                            trajectory: record.trajectory,
                            message: None,
                            verbose_messages: None,
                        },
                    )
                }
                Err(error) => subagent_error(self.model.redact(&error.to_string())),
            }
        }
    }

    fn run_get_action(
        &mut self,
        request: &GetSubagentResultRequest,
        remaining: Option<Duration>,
    ) -> EnvOutput {
        let Some(manager) = self.subagent_launcher.clone() else {
            return subagent_error("subagents are not available in this session".to_string());
        };
        let deadline = remaining.map(|duration| Instant::now() + duration);
        match manager.get_result(&request.agent_id, request.wait, request.verbose, deadline) {
            GetOutcome::Finished(record) => {
                let output = record.submission.clone().unwrap_or_default();
                subagent_observation(
                    output,
                    SubagentObservation {
                        agent_id: Some(record.agent_id),
                        name: record.name,
                        role: Some(record.role),
                        status: "finished".to_string(),
                        exit_status: record.exit_status,
                        steps: Some(record.steps),
                        cost_usd: Some(record.cost_usd),
                        trajectory: record.trajectory,
                        message: None,
                        verbose_messages: record.messages,
                    },
                )
            }
            GetOutcome::Pending {
                agent_id,
                name,
                role,
                status,
            } => {
                let status_text = status_str(status).to_string();
                let output = format!("subagent {agent_id} is still {status_text}");
                subagent_observation(
                    output,
                    SubagentObservation {
                        agent_id: Some(agent_id),
                        name,
                        role: Some(role),
                        status: status_text,
                        ..SubagentObservation::default()
                    },
                )
            }
            GetOutcome::Error { message } => subagent_error(self.model.redact(&message)),
        }
    }

    fn run_steer_action(&mut self, request: &SteerSubagentRequest) -> EnvOutput {
        let Some(manager) = self.subagent_launcher.clone() else {
            return subagent_error("subagents are not available in this session".to_string());
        };
        match manager.steer(&request.agent_id, &request.message) {
            SteerOutcome::Steered => {
                let message = format!("steering message queued for {}", request.agent_id);
                subagent_observation(
                    message.clone(),
                    SubagentObservation {
                        agent_id: Some(request.agent_id.clone()),
                        status: "steered".to_string(),
                        message: Some(message),
                        ..SubagentObservation::default()
                    },
                )
            }
            SteerOutcome::Rejected { reason } => {
                let reason = self.model.redact(&reason);
                subagent_observation(
                    reason.clone(),
                    SubagentObservation {
                        agent_id: Some(request.agent_id.clone()),
                        status: "rejected".to_string(),
                        message: Some(reason),
                        ..SubagentObservation::default()
                    },
                )
            }
        }
    }

    fn take_steering(&mut self, control: &Option<Arc<SubagentControl>>) {
        let Some(control) = control else {
            return;
        };
        for message in control.take_steering() {
            self.messages
                .push(Message::user(self.model.redact(&message)));
        }
    }

    fn drain_root_notifications(&mut self, is_root: bool) {
        if !is_root {
            return;
        }
        let Some(manager) = self.subagent_launcher.clone() else {
            return;
        };
        let drain = manager.drain_notifications();
        self.apply_accounting(&drain.accounting);
        self.append_notifications(&drain.notifications);
    }

    pub fn run(&mut self, task: &str, vars: &BTreeMap<String, String>) -> Result<RunOutcome> {
        self.run_with_control(task, vars, None)
    }

    fn initialize_messages(&mut self, user_prompt: String) {
        self.messages.clear();
        if let Some(snapshot) = self.pending_restore.take() {
            self.messages = snapshot
                .messages
                .into_iter()
                .filter(|message| message.role != "exit")
                .collect();
            self.compaction = snapshot.compaction;
            self.compactions = snapshot.compactions;
            self.messages.push(Message::user(user_prompt));
            return;
        }
        self.compaction = None;
        self.compactions.clear();
        self.messages.push(Message::system(self.config.system_text.clone()));
        if let Some(seed) = self.pending_seed.take() {
            self.messages.extend(
                seed.into_iter()
                    .filter(|message| message.role != "exit" && message.role != "system"),
            );
        }
        self.messages.push(Message::user(user_prompt));
    }

    fn check_limits(&self, limits: &Limits, started: Instant) -> Option<&'static str> {
        if self.n_calls >= limits.max_steps {
            return Some("LimitsExceeded");
        }
        if limits.time_limit_secs > 0 && started.elapsed() >= Duration::from_secs(limits.time_limit_secs) {
            return Some("TimeExceeded");
        }
        if limits.cost_limit_usd.is_some_and(|limit| self.cost_usd >= limit) {
            return Some("LimitsExceeded");
        }
        None
    }

    fn record_format_error(
        &mut self,
        message: Message,
        consecutive: &mut u32,
        is_root: bool,
    ) -> Result<Option<RunOutcome>> {
        let usage = message.extra_usage();
        self.record_usage(&usage);
        if let Some(cost) = message.extra_f64("cost") {
            self.cost_usd += cost;
        }
        *consecutive += 1;
        let cap = self.config.max_consecutive_format_errors;
        let repeated = cap > 0 && *consecutive >= cap;
        if let Some(transcript) = &self.transcript {
            let redact = |text: &str| self.model.redact(text);
            if let Some(content) = &message.content {
                transcript.print_format_error(content, &redact);
            }
        }
        self.messages.push(message);
        if repeated {
            return Ok(Some(self.fatal_finish(
                "RepeatedFormatError",
                "RepeatedFormatError".to_string(),
                is_root,
            )?));
        }
        self.save_trajectory("", "")?;
        Ok(None)
    }

    fn execute_action(
        &mut self,
        action: &Action,
        remaining: Option<Duration>,
        parent_projection: &[Message],
        step: u32,
        index: usize,
    ) -> std::result::Result<ActionExecution, ActionError> {
        match &action.kind {
            ActionKind::Bash { .. } => match self.env.execute(action, remaining) {
                Ok(ExecOutcome::Completed(mut output)) => {
                    self.finalize_output(&mut output, step, index).map_err(ActionError::Rig)?;
                    Ok(ActionExecution { output, submission: None })
                }
                Ok(ExecOutcome::Submitted { submission, output: mut submitted_output }) => {
                    self.finalize_output(&mut submitted_output, step, index)
                        .map_err(ActionError::Rig)?;
                    Ok(ActionExecution {
                        output: submitted_output,
                        submission: Some(self.model.redact(&submission)),
                    })
                }
                Err(error) => Err(ActionError::Env(error.to_string())),
            },
            ActionKind::Agent(request) => Ok(ActionExecution {
                output: self.run_agent_action(request, remaining, parent_projection),
                submission: None,
            }),
            ActionKind::GetSubagentResult(request) => Ok(ActionExecution {
                output: self.run_get_action(request, remaining),
                submission: None,
            }),
            ActionKind::SteerSubagent(request) => Ok(ActionExecution {
                output: self.run_steer_action(request),
                submission: None,
            }),
        }
    }

    fn pending_manager(&self, is_root: bool) -> Option<Arc<SubagentManager>> {
        if !is_root || self.session_mode {
            return None;
        }
        let manager = self.subagent_launcher.clone()?;
        if manager.has_pending_work() {
            Some(manager)
        } else {
            None
        }
    }

    fn defer_submit(
        &mut self,
        manager: &Arc<SubagentManager>,
        actions: &[Action],
        outputs: &mut Vec<EnvOutput>,
        submit_index: usize,
        limits: &Limits,
        started: Instant,
    ) -> Result<Option<RunOutcome>> {
        for action in actions.iter().skip(submit_index + 1) {
            outputs.push(EnvOutput {
                output: String::new(),
                offload_path: None,
                detail: ObservationDetail::Skipped {
                    tool: action.kind.tool_name().to_string(),
                    reason: "submit deferred until background subagent results are processed"
                        .to_string(),
                },
            });
        }
        self.append_observations(actions, outputs);
        let deadline = Self::remaining_wall_time(limits, started)
            .map(|duration| Instant::now() + duration);
        if manager.wait_all(deadline) == WaitAllOutcome::TimedOut {
            let accounting = manager.cancel_all_and_join();
            self.apply_accounting(&accounting);
            if !self.session_mode {
                manager.shutdown_workers();
            }
            return Ok(Some(self.finish("TimeExceeded", "", "TimeExceeded".to_string())?));
        }
        let drain = manager.drain_notifications();
        self.apply_accounting(&drain.accounting);
        self.append_notifications(&drain.notifications);
        self.save_trajectory("", "")?;
        Ok(None)
    }

    fn parent_projection(&self, actions: &[Action]) -> Vec<Message> {
        let inherits = actions
            .iter()
            .any(|action| matches!(&action.kind, ActionKind::Agent(request) if request.inherit_context));
        if !inherits {
            return Vec::new();
        }
        let mut projected = project_messages(&self.messages, self.compaction.as_ref());
        if projected
            .first()
            .map(|message| message.role == "system")
            .unwrap_or(false)
        {
            projected.remove(0);
        }
        projected.retain(|message| message.role != "exit");
        projected
    }

    fn handle_assistant_message(
        &mut self,
        message: Message,
        control: &Option<Arc<SubagentControl>>,
        is_root: bool,
        limits: &Limits,
        started: Instant,
    ) -> Result<Option<RunOutcome>> {
        let actions = match message.try_actions() {
            Ok(actions) => actions,
            Err(error) => {
                let content = self.model.redact(&error);
                self.messages.push(message);
                return Ok(Some(self.fatal_finish("ModelError", content, is_root)?));
            }
        };
        let parent_projection = self.parent_projection(&actions);
        self.n_calls += 1;
        self.total_calls = self.total_calls.saturating_add(1);
        let usage = message.extra_usage();
        self.record_usage(&usage);
        if let Some(cost) = message.extra_f64("cost") {
            self.cost_usd += cost;
        }
        if let Some(transcript) = &self.transcript {
            let redact = |text: &str| self.model.redact(text);
            transcript.print_step(self.n_calls, self.cost_usd, &message, &actions, &redact);
        }
        self.messages.push(message);
        let step = self.n_calls;
        let mut outputs: Vec<EnvOutput> = Vec::new();
        let mut submission: Option<String> = None;
        let mut submit_index: Option<usize> = None;
        for (index, action) in actions.iter().enumerate() {
            let remaining = Self::remaining_wall_time(limits, started);
            match self.execute_action(action, remaining, &parent_projection, step, index) {
                Ok(executed) => {
                    outputs.push(executed.output);
                    if let Some(submitted) = executed.submission {
                        submission = Some(submitted);
                        submit_index = Some(index);
                        break;
                    }
                }
                Err(ActionError::Env(message)) => {
                    self.append_observations(&actions, &outputs);
                    return Ok(Some(self.fatal_finish("EnvError", message, is_root)?));
                }
                Err(ActionError::Rig(error)) => return Err(error),
            }
        }
        if let Some(submit_index) = submit_index {
            if let Some(manager) = self.pending_manager(is_root) {
                if let Some(outcome) = self.defer_submit(
                    &manager,
                    &actions,
                    &mut outputs,
                    submit_index,
                    limits,
                    started,
                )? {
                    return Ok(Some(outcome));
                }
                return Ok(None);
            }
            self.append_observations(&actions, &outputs);
            if is_root && !self.session_mode {
                if let Some(manager) = &self.subagent_launcher {
                    manager.shutdown_workers();
                }
            }
            let submission = submission.unwrap_or_default();
            return Ok(Some(self.finish("Submitted", &submission, submission.clone())?));
        }
        self.append_observations(&actions, &outputs);
        self.take_steering(control);
        self.drain_root_notifications(is_root);
        if control.as_ref().is_some_and(|control| control.is_cancelled()) {
            return Ok(Some(self.finish("Cancelled", "", "Cancelled".to_string())?));
        }
        self.save_trajectory("", "")?;
        Ok(None)
    }

    pub fn run_turn(&mut self, task: &str, vars: &BTreeMap<String, String>) -> Result<RunOutcome> {
        let user_prompt = self.task_prompt(task, vars)?;
        self.n_calls = 0;
        self.messages.retain(|message| message.role != "exit");
        if self.messages.is_empty() {
            self.messages.push(Message::system(self.config.system_text.clone()));
        }
        self.messages.push(Message::user(user_prompt));
        self.run_loop(None, Instant::now())
    }

    pub fn run_with_control(
        &mut self,
        task: &str,
        vars: &BTreeMap<String, String>,
        control: Option<Arc<SubagentControl>>,
    ) -> Result<RunOutcome> {
        let user_prompt = self.task_prompt(task, vars)?;
        self.cost_usd = 0.0;
        self.prompt_tokens = 0;
        self.completion_tokens = 0;
        self.cached_tokens = 0;
        self.n_calls = 0;
        self.total_calls = 0;
        self.compaction_cost_usd = 0.0;
        self.subagent_calls = 0;
        self.subagent_steps = 0;
        self.subagent_cost_usd = 0.0;
        self.initialize_messages(user_prompt);
        self.run_loop(control, Instant::now())
    }

    fn task_prompt(&self, task: &str, vars: &BTreeMap<String, String>) -> Result<String> {
        let mut render_vars = vars.clone();
        render_vars.insert("task".to_string(), task.to_string());
        let prompt = render(&self.config.instance_template, &render_vars)?;
        Ok(self.model.redact(&prompt))
    }

    fn run_loop(
        &mut self,
        control: Option<Arc<SubagentControl>>,
        started: Instant,
    ) -> Result<RunOutcome> {
        let is_root = control.is_none();
        let limits = self.config.limits.clone();
        let mut consecutive_format_errors: u32 = 0;

        loop {
            if control.as_ref().is_some_and(|control| control.is_cancelled()) {
                return self.finish("Cancelled", "", "Cancelled".to_string());
            }
            if let Some(status) = self.check_limits(&limits, started) {
                return self.fatal_finish(status, status.to_string(), is_root);
            }
            self.take_steering(&control);
            self.drain_root_notifications(is_root);

            let remaining = Self::remaining_wall_time(&limits, started);
            if let Err(detail) = self.compact_if_needed(&limits, remaining) {
                let content = self.model.redact(&format!("compaction failed: {detail}"));
                return self.fatal_finish("ModelError", content, is_root);
            }

            let remaining = Self::remaining_wall_time(&limits, started);
            let history = project_messages(&self.messages, self.compaction.as_ref());
            let outcome = match self.model.query(&history, remaining) {
                Ok(QueryResult::FormatError(message)) => {
                    self.record_format_error(message, &mut consecutive_format_errors, is_root)?
                }
                Ok(QueryResult::Message(message)) => {
                    consecutive_format_errors = 0;
                    self.handle_assistant_message(message, &control, is_root, &limits, started)?
                }
                Err(error) => Some(self.fatal_finish("ModelError", error.to_string(), is_root)?),
            };
            if let Some(outcome) = outcome {
                return Ok(outcome);
            }
        }
    }

    pub fn serialize(&self, exit_status: &str, submission: &str) -> Value {
        let raw = serde_json::json!({
            "trajectory_format": "rig-1.1",
            "info": {
                "exit_status": exit_status,
                "submission": submission,
                "stats": {
                    "cost_usd": self.cost_usd,
                    "model_calls": self.total_calls,
                    "messages": self.messages.len(),
                    "compactions": self.compactions.len(),
                    "compaction_cost_usd": self.compaction_cost_usd,
                    "subagent_calls": self.subagent_calls,
                    "subagent_steps": self.subagent_steps,
                    "subagent_cost_usd": self.subagent_cost_usd,
                    "prompt_tokens": self.prompt_tokens,
                    "completion_tokens": self.completion_tokens,
                    "cached_tokens": self.cached_tokens,
                },
                "agent": {
                    "config": {
                        "max_consecutive_format_errors": self.config.max_consecutive_format_errors,
                        "limits": limits_value(&self.config.limits),
                    }
                },
                "model": self.model.serialize_info(),
                "env": self.env.serialize_info(),
            },
            "compactions": self.compactions,
            "messages": self.messages,
        });
        let redact = |text: &str| self.model.redact(text);
        redact_json(raw, &redact)
    }
}
