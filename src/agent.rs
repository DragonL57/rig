use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::Limits;
use crate::env::{Environment, ExecOutcome};
use crate::error::{RigError, Result};
use crate::message::{EnvOutput, Message};
use crate::model::{Model, QueryResult, OFFLOAD_THRESHOLD_BYTES};
use crate::render::render;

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunOutcome {
    pub exit_status: String,
    pub submission: String,
    pub cost_usd: f64,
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
    n_calls: u32,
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
        "keep_runs": limits.keep_runs,
    })
}

impl<M: Model, E: Environment> Agent<M, E> {
    pub fn new(model: M, env: E, config: AgentConfig) -> Self {
        Agent {
            model,
            env,
            config,
            messages: Vec::new(),
            cost_usd: 0.0,
            n_calls: 0,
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

    fn append_observations(&mut self, outputs: &[EnvOutput]) {
        if outputs.is_empty() {
            return;
        }
        let observations = match self.messages.last() {
            Some(assistant) => self.model.format_observation_messages(assistant, outputs),
            None => Vec::new(),
        };
        self.messages.extend(observations);
    }

    pub fn run(&mut self, task: &str, vars: &BTreeMap<String, String>) -> Result<RunOutcome> {
        let started = Instant::now();
        self.messages.clear();
        self.cost_usd = 0.0;
        self.n_calls = 0;

        let mut render_vars = vars.clone();
        render_vars.insert("task".to_string(), task.to_string());
        let user_prompt = render(&self.config.instance_template, &render_vars)?;
        self.messages.push(Message::system(self.config.system_text.clone()));
        self.messages.push(Message::user(user_prompt));

        let limits = self.config.limits.clone();
        let mut consecutive_format_errors: u32 = 0;

        loop {
            let elapsed = started.elapsed();
            if self.n_calls >= limits.max_steps {
                return self.finish("LimitsExceeded", "", "LimitsExceeded".to_string());
            }
            if limits.time_limit_secs > 0
                && elapsed >= Duration::from_secs(limits.time_limit_secs)
            {
                return self.finish("TimeExceeded", "", "TimeExceeded".to_string());
            }
            if let Some(limit) = limits.cost_limit_usd {
                if self.cost_usd >= limit {
                    return self.finish("LimitsExceeded", "", "LimitsExceeded".to_string());
                }
            }

            let remaining = Self::remaining_wall_time(&limits, started);
            let history: Vec<Message> = self
                .messages
                .iter()
                .filter(|message| message.role != "exit")
                .cloned()
                .collect();
            match self.model.query(&history, remaining) {
                Ok(QueryResult::FormatError(message)) => {
                    if let Some(cost) = message.extra_f64("cost") {
                        self.cost_usd += cost;
                    }
                    consecutive_format_errors += 1;
                    let cap = self.config.max_consecutive_format_errors;
                    let repeated = cap > 0 && consecutive_format_errors >= cap;
                    self.messages.push(message);
                    if repeated {
                        return self.finish(
                            "RepeatedFormatError",
                            "",
                            "RepeatedFormatError".to_string(),
                        );
                    }
                    self.save_trajectory("", "")?;
                }
                Ok(QueryResult::Message(message)) => {
                    let actions = match message.try_actions() {
                        Ok(actions) => actions,
                        Err(error) => {
                            let content = self.model.redact(&error);
                            self.messages.push(message);
                            return self.finish("ModelError", "", content);
                        }
                    };
                    self.n_calls += 1;
                    if let Some(cost) = message.extra_f64("cost") {
                        self.cost_usd += cost;
                    }
                    consecutive_format_errors = 0;
                    self.messages.push(message);
                    let mut outputs: Vec<EnvOutput> = Vec::new();
                    let mut submission: Option<String> = None;
                    for (index, action) in actions.iter().enumerate() {
                        let action_remaining = Self::remaining_wall_time(&limits, started);
                        match self.env.execute(action, action_remaining) {
                            Ok(ExecOutcome::Completed(mut output)) => {
                                output.output = self.model.redact(&output.output);
                                if let Some(writer) = &self.config.trajectory {
                                    if output.output.len() > OFFLOAD_THRESHOLD_BYTES {
                                        let path = writer.offload_output(
                                            self.n_calls,
                                            index,
                                            &output.output,
                                        )?;
                                        output.offload_path = Some(path);
                                    }
                                }
                                outputs.push(output);
                            }
                            Ok(ExecOutcome::Submitted {
                                submission: submitted,
                                output: _,
                            }) => {
                                submission = Some(self.model.redact(&submitted));
                                break;
                            }
                            Err(error) => {
                                self.append_observations(&outputs);
                                return self.finish("EnvError", "", error.to_string());
                            }
                        }
                    }

                    self.append_observations(&outputs);
                    if let Some(submission) = submission {
                        let content = submission.clone();
                        return self.finish("Submitted", &submission, content);
                    }
                    self.save_trajectory("", "")?;
                }
                Err(error) => {
                    return self.finish("ModelError", "", error.to_string());
                }
            }
        }
    }

    pub fn serialize(&self, exit_status: &str, submission: &str) -> Value {
        let raw = serde_json::json!({
            "trajectory_format": "rig-1.0",
            "info": {
                "exit_status": exit_status,
                "submission": submission,
                "stats": {
                    "cost_usd": self.cost_usd,
                    "model_calls": self.n_calls,
                    "messages": self.messages.len(),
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
            "messages": self.messages,
        });
        redact_json_strings(raw, &|text: &str| self.model.redact(text))
    }
}

fn redact_json_strings(value: Value, redact: &impl Fn(&str) -> String) -> Value {
    match value {
        Value::String(text) => Value::String(redact(&text)),
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|item| redact_json_strings(item, redact))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, item)| (key, redact_json_strings(item, redact)))
                .collect(),
        ),
        other => other,
    }
}
