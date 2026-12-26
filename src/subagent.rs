use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::config::Limits;
use crate::error::{RigError, Result};
use crate::harness::{load_role, AllowedSubagents, RoleSpec};
use crate::message::{redact_json, AgentRequest, Message, SessionSnapshot};

pub type Redactor = Arc<dyn Fn(&str) -> String + Send + Sync>;

pub struct SubagentControl {
    steering: Mutex<VecDeque<String>>,
    cancel: AtomicBool,
}

impl SubagentControl {
    pub fn new() -> Self {
        SubagentControl {
            steering: Mutex::new(VecDeque::new()),
            cancel: AtomicBool::new(false),
        }
    }

    pub fn push_steering(&self, message: String) {
        self.steering.lock().unwrap().push_back(message);
    }

    pub fn take_steering(&self) -> Vec<String> {
        let mut queue = self.steering.lock().unwrap();
        queue.drain(..).collect()
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Debug)]
pub struct SpawnSpec {
    pub parent_depth: u32,
    pub parent_allowed: AllowedSubagents,
    pub parent_model: String,
    pub parent_limits: Limits,
    pub parent_messages: Vec<Message>,
    pub request: AgentRequest,
    pub remaining_wall: Option<Duration>,
    pub remaining_cost_usd: Option<f64>,
    pub task_id: String,
    pub cwd: PathBuf,
    pub harness_home: PathBuf,
}

#[derive(Clone, Debug)]
pub struct LaunchRequest {
    pub agent_id: String,
    pub role: RoleSpec,
    pub prompt: String,
    pub task_id: String,
    pub model: String,
    pub max_turns: u32,
    pub parent_messages: Vec<Message>,
    pub depth: u32,
    pub limits: Limits,
    pub trajectory_path: PathBuf,
    pub cwd: PathBuf,
    pub harness_home: PathBuf,
    pub resume_state: Option<SessionSnapshot>,
}

#[derive(Clone, Debug)]
pub struct ChildOutcome {
    pub exit_status: String,
    pub submission: String,
    pub steps: u32,
    pub cost_usd: f64,
    pub trajectory: Option<String>,
    pub session: SessionSnapshot,
}

pub trait SubagentLauncher: Send + Sync {
    fn launch(
        &self,
        request: LaunchRequest,
        control: Arc<SubagentControl>,
        manager: Arc<SubagentManager>,
    ) -> Result<ChildOutcome>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentStatus {
    Queued,
    Running,
    Finished,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentHandle {
    pub agent_id: String,
    pub name: Option<String>,
    pub role: String,
    pub status: AgentStatus,
    pub background: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentRecord {
    pub agent_id: String,
    pub name: Option<String>,
    pub role: String,
    pub description: String,
    pub status: AgentStatus,
    pub exit_status: Option<String>,
    pub submission: Option<String>,
    pub steps: u32,
    pub cost_usd: f64,
    pub trajectory: Option<String>,
    pub messages: Option<Vec<Message>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChildAccounting {
    pub agent_id: String,
    pub cost_usd: f64,
    pub steps: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ForegroundOutcome {
    pub record: AgentRecord,
    pub accounting: ChildAccounting,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub agent_id: String,
    pub name: Option<String>,
    pub role: String,
    pub exit_status: String,
    pub submission: String,
    pub total_steps: u32,
    pub total_cost_usd: f64,
    pub trajectory: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DrainOutcome {
    pub notifications: Vec<Notification>,
    pub accounting: Vec<ChildAccounting>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GetOutcome {
    Finished(AgentRecord),
    Pending {
        agent_id: String,
        name: Option<String>,
        role: String,
        status: AgentStatus,
    },
    Error {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SteerOutcome {
    Steered,
    Rejected { reason: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitAllOutcome {
    Finished,
    TimedOut,
}

struct Record {
    agent_id: String,
    name: Option<String>,
    role: String,
    description: String,
    status: AgentStatus,
    background: bool,
    exit_status: Option<String>,
    submission: Option<String>,
    trajectory: Option<String>,
    session: SessionSnapshot,
    delivered: bool,
    total_cost_usd: f64,
    total_steps: u32,
    accounted_cost_usd: f64,
    accounted_steps: u32,
    control: Arc<SubagentControl>,
    trajectory_path: PathBuf,
    result_path: PathBuf,
}

struct Job {
    agent_id: String,
    request: LaunchRequest,
    control: Arc<SubagentControl>,
}

struct State {
    records: Vec<Record>,
    queue: VecDeque<Job>,
    next_id: u32,
    idle_workers: usize,
    shutdown: bool,
}

struct Prepared {
    role: RoleSpec,
    name: Option<String>,
    description: String,
    prompt: String,
    model: String,
    max_turns: u32,
    limits: Limits,
    parent_messages: Vec<Message>,
    resume_of: Option<(String, SessionSnapshot)>,
}

pub struct SubagentManager {
    subagents_dir: PathBuf,
    launcher: Arc<dyn SubagentLauncher>,
    max_background: usize,
    max_depth: u32,
    redactor: Redactor,
    state: Mutex<State>,
    cv: Condvar,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

fn valid_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 {
        return false;
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

fn redact_message(message: &Message, redactor: &Redactor) -> Message {
    let mut out = message.clone();
    out.content = message.content.as_deref().map(|text| redactor(text));
    out.reasoning_content = message.reasoning_content.as_deref().map(|text| redactor(text));
    out.tool_call_id = message.tool_call_id.as_deref().map(|text| redactor(text));
    out.tool_calls = message.tool_calls.as_ref().map(|calls| {
        calls
            .iter()
            .map(|call| {
                let mut copy = call.clone();
                copy.id = redactor(&call.id);
                copy.function.name = redactor(&call.function.name);
                copy.function.arguments = redactor(&call.function.arguments);
                copy
            })
            .collect()
    });
    out.extra = message
        .extra
        .as_ref()
        .map(|extra| redact_json(extra.clone(), &|text: &str| redactor(text)));
    out
}

fn redact_session(session: &SessionSnapshot, redactor: &Redactor) -> SessionSnapshot {
    SessionSnapshot {
        messages: session.messages.iter().map(|m| redact_message(m, redactor)).collect(),
        compaction: session.compaction.as_ref().map(|state| crate::message::CompactionState {
            summary: redactor(&state.summary),
            first_kept_index: state.first_kept_index,
        }),
        compactions: session
            .compactions
            .iter()
            .map(|record| {
                let mut copy = record.clone();
                copy.summary = redactor(&record.summary);
                copy.model = redactor(&record.model);
                copy
            })
            .collect(),
    }
}

impl SubagentManager {
    pub fn new(
        run_dir: PathBuf,
        launcher: Arc<dyn SubagentLauncher>,
        max_background: usize,
        max_depth: u32,
        redactor: Redactor,
    ) -> Arc<Self> {
        let subagents_dir = run_dir.join("subagents");
        let manager = Arc::new(SubagentManager {
            subagents_dir,
            launcher,
            max_background: max_background.max(1),
            max_depth,
            redactor,
            state: Mutex::new(State {
                records: Vec::new(),
                queue: VecDeque::new(),
                next_id: 0,
                idle_workers: 0,
                shutdown: false,
            }),
            cv: Condvar::new(),
            workers: Mutex::new(Vec::new()),
        });
        let mut handles = Vec::new();
        for index in 0..manager.max_background {
            let weak = Arc::downgrade(&manager);
            let handle = thread::Builder::new()
                .name(format!("rig-subagent-worker-{index}"))
                .spawn(move || worker_loop(weak))
                .expect("spawn subagent worker");
            handles.push(handle);
        }
        *manager.workers.lock().unwrap() = handles;
        let mut state = manager.state.lock().unwrap();
        while state.idle_workers < manager.max_background {
            state = manager.cv.wait(state).unwrap();
        }
        drop(state);
        manager
    }

    fn redact(&self, text: &str) -> String {
        (self.redactor)(text)
    }

    fn check_allowed(&self, spec: &SpawnSpec, role: &RoleSpec) -> Result<()> {
        let allowed = match &spec.parent_allowed {
            AllowedSubagents::All => return Ok(()),
            AllowedSubagents::List(list) => list.contains(&role.name),
            AllowedSubagents::None => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(RigError::Role(format!(
                "subagent role '{}' is not allowed by this role's allowed_subagents",
                role.name
            )))
        }
    }

    fn check_budget(&self, spec: &SpawnSpec) -> Result<()> {
        if spec.parent_depth >= self.max_depth {
            return Err(RigError::Role(format!(
                "subagent depth limit {} reached; raise RIG_SUBAGENT_DEPTH to allow deeper nesting",
                self.max_depth
            )));
        }
        if spec.remaining_wall.is_some_and(|wall| wall.is_zero()) {
            return Err(RigError::Role("no wall time remaining for subagent".into()));
        }
        if spec.remaining_cost_usd.is_some_and(|cost| cost <= 0.0) {
            return Err(RigError::Role("cost limit reached; no budget for subagent".into()));
        }
        Ok(())
    }

    fn resolve_resume(
        &self,
        spec: &SpawnSpec,
        role: &RoleSpec,
        name: Option<&str>,
    ) -> Result<Option<(String, SessionSnapshot)>> {
        let state = self.state.lock().unwrap();
        let resume_record = match &spec.request.resume {
            Some(resume_ref) => Some(
                state
                    .records
                    .iter()
                    .find(|record| {
                        record.agent_id == *resume_ref
                            || record.name.as_deref() == Some(resume_ref.as_str())
                    })
                    .ok_or_else(|| RigError::Role(format!("unknown subagent '{resume_ref}'")))?,
            ),
            None => None,
        };
        if let Some(name) = name {
            let duplicate = state.records.iter().any(|record| {
                record.name.as_deref() == Some(name)
                    && resume_record
                        .map(|resumed| resumed.agent_id != record.agent_id)
                        .unwrap_or(true)
            });
            if duplicate {
                return Err(RigError::Role(format!("subagent name '{name}' is already in use")));
            }
        }
        if let (Some(resumed), Some(name)) = (resume_record, name) {
            if resumed.name.as_deref() != Some(name) {
                return Err(RigError::Role(format!(
                    "resumed subagent '{}' keeps its name {:?}",
                    resumed.agent_id, resumed.name
                )));
            }
        }
        let Some(resume_ref) = &spec.request.resume else {
            return Ok(None);
        };
        if spec.request.inherit_context {
            return Err(RigError::Role(
                "inherit_context cannot be combined with resume".into(),
            ));
        }
        let record = resume_record
            .ok_or_else(|| RigError::Role(format!("unknown subagent '{resume_ref}'")))?;
        if record.status != AgentStatus::Finished {
            return Err(RigError::Role(format!(
                "subagent '{}' is not finished and cannot be resumed",
                record.agent_id
            )));
        }
        if record.role != role.name {
            return Err(RigError::Role(format!(
                "subagent '{}' has role '{}', not '{}'",
                record.agent_id, record.role, role.name
            )));
        }
        Ok(Some((record.agent_id.clone(), record.session.clone())))
    }

    fn prepare(&self, spec: &SpawnSpec) -> Result<Prepared> {
        let role = load_role(&spec.harness_home, &spec.request.subagent_type)?;
        self.check_allowed(spec, &role)?;
        self.check_budget(spec)?;
        let name = spec.request.name.clone();
        if let Some(name) = &name {
            if !valid_name(name) {
                return Err(RigError::Role(format!(
                    "subagent name {name:?} must match ^[A-Za-z0-9][A-Za-z0-9_-]*$ and be at most 64 characters"
                )));
            }
        }
        let resume_of = self.resolve_resume(spec, &role, name.as_deref())?;
        let model = role
            .model
            .clone()
            .or_else(|| spec.request.model.clone())
            .unwrap_or_else(|| spec.parent_model.clone());
        let max_turns = if role.max_turns_explicit {
            // An explicit card ceiling is owner-controlled: a request lowers it, never raises it.
            spec.request.max_turns.unwrap_or(role.max_turns).min(role.max_turns)
        } else {
            spec.request.max_turns.unwrap_or(role.max_turns)
        };
        let mut limits = spec.parent_limits.clone();
        limits.max_steps = max_turns;
        if let Some(wall) = spec.remaining_wall {
            limits.time_limit_secs = wall.as_secs().max(1);
        }
        if let Some(cost) = spec.remaining_cost_usd {
            limits.cost_limit_usd = Some(cost);
        }
        let parent_messages = if spec.request.inherit_context {
            spec.parent_messages
                .iter()
                .map(|message| redact_message(message, &self.redactor))
                .collect()
        } else {
            Vec::new()
        };
        Ok(Prepared {
            role,
            name: name.map(|value| self.redact(&value)),
            description: self.redact(&spec.request.description),
            prompt: self.redact(&spec.request.prompt),
            model,
            max_turns,
            limits,
            parent_messages,
            resume_of,
        })
    }

    fn insert_record(
        &self,
        state: &mut State,
        prepared: &Prepared,
        background: bool,
        status: AgentStatus,
    ) -> Result<(String, Arc<SubagentControl>, PathBuf, PathBuf)> {
        let (agent_id, control, trajectory_path, result_path) = match &prepared.resume_of {
            Some((agent_id, _)) => {
                let record = record_mut(state, agent_id)
                    .ok_or_else(|| RigError::Role(format!("unknown subagent '{agent_id}'")))?;
                record.status = status;
                record.background = background;
                record.description = prepared.description.clone();
                record.exit_status = None;
                record.submission = None;
                record.trajectory = None;
                record.delivered = !background;
                record.control = Arc::new(SubagentControl::new());
                (
                    record.agent_id.clone(),
                    record.control.clone(),
                    record.trajectory_path.clone(),
                    record.result_path.clone(),
                )
            }
            None => {
                state.next_id += 1;
                let agent_id = format!("{}-{}", prepared.role.name, state.next_id);
                let dir = self.subagents_dir.join(&agent_id);
                std::fs::create_dir_all(&dir).map_err(|error| {
                    RigError::io(format!("cannot create subagent directory {}", dir.display()), error)
                })?;
                let trajectory_path = dir.join("trajectory.json");
                let result_path = dir.join("result.json");
                let control = Arc::new(SubagentControl::new());
                state.records.push(Record {
                    agent_id: agent_id.clone(),
                    name: prepared.name.clone(),
                    role: prepared.role.name.clone(),
                    description: prepared.description.clone(),
                    status,
                    background,
                    exit_status: None,
                    submission: None,
                    trajectory: None,
                    session: SessionSnapshot::default(),
                    delivered: !background,
                    total_cost_usd: 0.0,
                    total_steps: 0,
                    accounted_cost_usd: 0.0,
                    accounted_steps: 0,
                    control: control.clone(),
                    trajectory_path: trajectory_path.clone(),
                    result_path: result_path.clone(),
                });
                (agent_id, control, trajectory_path, result_path)
            }
        };
        Ok((agent_id, control, trajectory_path, result_path))
    }

    fn launch_request(
        &self,
        spec: &SpawnSpec,
        prepared: &Prepared,
        agent_id: &str,
        trajectory_path: &Path,
    ) -> LaunchRequest {
        LaunchRequest {
            agent_id: agent_id.to_string(),
            role: prepared.role.clone(),
            prompt: prepared.prompt.clone(),
            task_id: spec.task_id.clone(),
            model: prepared.model.clone(),
            max_turns: prepared.max_turns,
            parent_messages: prepared.parent_messages.clone(),
            depth: spec.parent_depth + 1,
            limits: prepared.limits.clone(),
            trajectory_path: trajectory_path.to_path_buf(),
            cwd: spec.cwd.clone(),
            harness_home: spec.harness_home.clone(),
            resume_state: prepared.resume_of.as_ref().map(|(_, session)| session.clone()),
        }
    }

    pub fn spawn_background(self: &Arc<Self>, spec: SpawnSpec) -> Result<AgentHandle> {
        {
            let state = self.state.lock().unwrap();
            if state.queue.len() >= self.max_background * 4 {
                return Err(RigError::Role("subagent queue full".into()));
            }
        }
        let prepared = self.prepare(&spec)?;
        let mut state = self.state.lock().unwrap();
        if state.queue.len() >= self.max_background * 4 {
            return Err(RigError::Role("subagent queue full".into()));
        }
        let status = if state.queue.is_empty() && state.idle_workers > 0 {
            AgentStatus::Running
        } else {
            AgentStatus::Queued
        };
        let (agent_id, control, trajectory_path, _) =
            self.insert_record(&mut state, &prepared, true, status)?;
        let request = self.launch_request(&spec, &prepared, &agent_id, &trajectory_path);
        let name = prepared.name.clone();
        let role = prepared.role.name.clone();
        state.queue.push_back(Job {
            agent_id: agent_id.clone(),
            request,
            control,
        });
        self.cv.notify_one();
        drop(state);
        Ok(AgentHandle {
            agent_id,
            name,
            role,
            status,
            background: true,
        })
    }

    pub fn run_foreground(self: &Arc<Self>, spec: SpawnSpec) -> Result<ForegroundOutcome> {
        let prepared = self.prepare(&spec)?;
        let (agent_id, control, trajectory_path, _) = {
            let mut state = self.state.lock().unwrap();
            self.insert_record(&mut state, &prepared, false, AgentStatus::Running)?
        };
        let request = self.launch_request(&spec, &prepared, &agent_id, &trajectory_path);
        let outcome = self.launcher.launch(request, control, Arc::clone(self));
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(error) => {
                let message = self.redact(&error.to_string());
                self.finish_error(&agent_id, message, true);
                return Err(error);
            }
        };
        let accounting = {
            let mut state = self.state.lock().unwrap();
            let record = record_mut(&mut state, &agent_id)
                .ok_or_else(|| RigError::Role(format!("unknown subagent '{agent_id}'")))?;
            record.exit_status = Some(self.redact(&outcome.exit_status));
            record.submission = Some(self.redact(&outcome.submission));
            record.trajectory = outcome.trajectory.clone();
            record.session = redact_session(&outcome.session, &self.redactor);
            record.total_steps = record.total_steps.saturating_add(outcome.steps);
            record.total_cost_usd += outcome.cost_usd;
            record.delivered = true;
            take_accounting(record)
                .unwrap_or_else(|| ChildAccounting {
                    agent_id: record.agent_id.clone(),
                    cost_usd: 0.0,
                    steps: 0,
                })
        };
        if let Err(error) = self.write_result(&agent_id) {
            let message = self.redact(&error.to_string());
            self.finish_error(&agent_id, message, true);
            return Err(error);
        }
        let record = {
            let mut state = self.state.lock().unwrap();
            let record = record_mut(&mut state, &agent_id)
                .ok_or_else(|| RigError::Role(format!("unknown subagent '{agent_id}'")))?;
            record.status = AgentStatus::Finished;
            let view = record_view(record, false);
            self.cv.notify_all();
            view
        };
        Ok(ForegroundOutcome { record, accounting })
    }

    fn run_job(self: &Arc<Self>, job: Job) {
        if job.control.is_cancelled() {
            self.finish_cancelled_queued(&job.agent_id);
            return;
        }
        {
            let mut state = self.state.lock().unwrap();
            if let Some(record) = record_mut(&mut state, &job.agent_id) {
                record.status = AgentStatus::Running;
            }
            self.cv.notify_all();
        }
        let outcome = self.launcher.launch(job.request, job.control, Arc::clone(self));
        match outcome {
            Ok(outcome) => {
                {
                    let mut state = self.state.lock().unwrap();
                    if let Some(record) = record_mut(&mut state, &job.agent_id) {
                        record.exit_status = Some(self.redact(&outcome.exit_status));
                        record.submission = Some(self.redact(&outcome.submission));
                        record.session = redact_session(&outcome.session, &self.redactor);
                        record.trajectory = outcome.trajectory;
                        record.total_steps = record.total_steps.saturating_add(outcome.steps);
                        record.total_cost_usd += outcome.cost_usd;
                        record.delivered = false;
                    }
                }
                if let Err(error) = self.write_result(&job.agent_id) {
                    let message = self.redact(&error.to_string());
                    self.finish_error(&job.agent_id, message, false);
                    return;
                }
                let mut state = self.state.lock().unwrap();
                if let Some(record) = record_mut(&mut state, &job.agent_id) {
                    record.status = AgentStatus::Finished;
                }
                self.cv.notify_all();
            }
            Err(error) => {
                let message = self.redact(&error.to_string());
                self.finish_error(&job.agent_id, message, false);
            }
        }
    }

    fn finish_error(&self, agent_id: &str, message: String, delivered: bool) {
        {
            let mut state = self.state.lock().unwrap();
            if let Some(record) = record_mut(&mut state, agent_id) {
                record.exit_status = Some("Error".to_string());
                record.submission = Some(message);
                record.delivered = delivered;
            }
        }
        if let Err(error) = self.write_result(agent_id) {
            let message = self.redact(&error.to_string());
            let mut state = self.state.lock().unwrap();
            if let Some(record) = record_mut(&mut state, agent_id) {
                record.submission = Some(message);
            }
        }
        let mut state = self.state.lock().unwrap();
        if let Some(record) = record_mut(&mut state, agent_id) {
            record.status = AgentStatus::Finished;
        }
        self.cv.notify_all();
    }

    fn finish_cancelled_queued(&self, agent_id: &str) {
        {
            let mut state = self.state.lock().unwrap();
            if let Some(record) = record_mut(&mut state, agent_id) {
                record.exit_status = Some("Cancelled".to_string());
                record.submission = Some(String::new());
                record.trajectory = None;
                record.delivered = true;
            }
        }
        if let Err(error) = self.write_result(agent_id) {
            let message = self.redact(&error.to_string());
            let mut state = self.state.lock().unwrap();
            if let Some(record) = record_mut(&mut state, agent_id) {
                record.exit_status = Some("Error".to_string());
                record.submission = Some(message);
            }
        }
        let mut state = self.state.lock().unwrap();
        if let Some(record) = record_mut(&mut state, agent_id) {
            record.status = AgentStatus::Finished;
        }
        self.cv.notify_all();
    }

    fn write_result(&self, agent_id: &str) -> Result<()> {
        let (result_path, payload) = {
            let state = self.state.lock().unwrap();
            let record = state
                .records
                .iter()
                .find(|record| record.agent_id == agent_id)
                .ok_or_else(|| RigError::Role(format!("unknown subagent '{agent_id}'")))?;
            let payload = json!({
                "agent_id": record.agent_id,
                "name": record.name,
                "role": record.role,
                "description": record.description,
                "exit_status": record.exit_status,
                "submission": record.submission,
                "steps": record.total_steps,
                "cost_usd": record.total_cost_usd,
                "trajectory": record.trajectory,
            });
            (record.result_path.clone(), payload)
        };
        if let Some(parent) = result_path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                RigError::io(format!("cannot create subagent directory {}", parent.display()), error)
            })?;
        }
        let text = serde_json::to_string_pretty(&payload)
            .map_err(|error| RigError::json("serialize subagent result", error))?;
        std::fs::write(&result_path, format!("{text}\n")).map_err(|error| {
            RigError::io(format!("cannot write subagent result {}", result_path.display()), error)
        })
    }

    fn resolve_index(state: &State, agent_ref: &str) -> Option<usize> {
        state
            .records
            .iter()
            .position(|record| record.agent_id == agent_ref || record.name.as_deref() == Some(agent_ref))
    }

    pub fn get_result(
        &self,
        agent_ref: &str,
        wait: bool,
        verbose: bool,
        deadline: Option<Instant>,
    ) -> GetOutcome {
        let mut state = self.state.lock().unwrap();
        loop {
            let Some(index) = Self::resolve_index(&state, agent_ref) else {
                return GetOutcome::Error {
                    message: format!("unknown subagent '{agent_ref}'"),
                };
            };
            let record = &state.records[index];
            if record.status == AgentStatus::Finished {
                return GetOutcome::Finished(record_view(record, verbose));
            }
            if !wait {
                return GetOutcome::Pending {
                    agent_id: record.agent_id.clone(),
                    name: record.name.clone(),
                    role: record.role.clone(),
                    status: record.status,
                };
            }
            match deadline {
                Some(deadline) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return GetOutcome::Error {
                            message: "wait timed out".to_string(),
                        };
                    }
                    let (guard, timeout) = self.cv.wait_timeout(state, deadline - now).unwrap();
                    state = guard;
                    if timeout.timed_out() {
                        if let Some(index) = Self::resolve_index(&state, agent_ref) {
                            if state.records[index].status != AgentStatus::Finished {
                                return GetOutcome::Error {
                                    message: "wait timed out".to_string(),
                                };
                            }
                        }
                    }
                }
                None => {
                    state = self.cv.wait(state).unwrap();
                }
            }
        }
    }

    pub fn steer(&self, agent_ref: &str, message: &str) -> SteerOutcome {
        let state = self.state.lock().unwrap();
        let Some(index) = Self::resolve_index(&state, agent_ref) else {
            return SteerOutcome::Rejected {
                reason: format!("unknown subagent '{agent_ref}'"),
            };
        };
        let record = &state.records[index];
        if record.status == AgentStatus::Finished {
            return SteerOutcome::Rejected {
                reason: "subagent is finished".to_string(),
            };
        }
        record.control.push_steering(self.redact(message));
        SteerOutcome::Steered
    }

    pub fn drain_notifications(&self) -> DrainOutcome {
        let mut state = self.state.lock().unwrap();
        let mut notifications = Vec::new();
        let mut accounting = Vec::new();
        for record in state.records.iter_mut() {
            if !record.background || record.status != AgentStatus::Finished || record.delivered {
                continue;
            }
            record.delivered = true;
            notifications.push(Notification {
                agent_id: record.agent_id.clone(),
                name: record.name.clone(),
                role: record.role.clone(),
                exit_status: record.exit_status.clone().unwrap_or_default(),
                submission: record.submission.clone().unwrap_or_default(),
                total_steps: record.total_steps,
                total_cost_usd: record.total_cost_usd,
                trajectory: record.trajectory.clone(),
            });
            if let Some(item) = take_accounting(record) {
                accounting.push(item);
            }
        }
        DrainOutcome {
            notifications,
            accounting,
        }
    }

    pub fn has_pending_work(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.records.iter().any(|record| {
            record.background
                && (record.status == AgentStatus::Queued
                    || record.status == AgentStatus::Running
                    || (record.status == AgentStatus::Finished && !record.delivered))
        })
    }

    pub fn wait_all(&self, deadline: Option<Instant>) -> WaitAllOutcome {
        let mut state = self.state.lock().unwrap();
        loop {
            let active = state.records.iter().any(|record| {
                record.background
                    && (record.status == AgentStatus::Queued || record.status == AgentStatus::Running)
            });
            if !active {
                return WaitAllOutcome::Finished;
            }
            match deadline {
                Some(deadline) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return WaitAllOutcome::TimedOut;
                    }
                    let (guard, timeout) = self.cv.wait_timeout(state, deadline - now).unwrap();
                    state = guard;
                    if timeout.timed_out() {
                        let still_active = state.records.iter().any(|record| {
                            record.background
                                && (record.status == AgentStatus::Queued
                                    || record.status == AgentStatus::Running)
                        });
                        if still_active {
                            return WaitAllOutcome::TimedOut;
                        }
                    }
                }
                None => {
                    state = self.cv.wait(state).unwrap();
                }
            }
        }
    }

    pub fn cancel_all_and_join(&self) -> Vec<ChildAccounting> {
        let mut state = self.state.lock().unwrap();
        for record in state.records.iter() {
            if record.background
                && (record.status == AgentStatus::Queued || record.status == AgentStatus::Running)
            {
                record.control.request_cancel();
            }
        }
        self.cv.notify_all();
        loop {
            let active = state.records.iter().any(|record| {
                record.background
                    && (record.status == AgentStatus::Queued || record.status == AgentStatus::Running)
            });
            if !active {
                break;
            }
            state = self.cv.wait(state).unwrap();
        }
        let mut accounting = Vec::new();
        for record in state.records.iter_mut() {
            if let Some(item) = take_accounting(record) {
                accounting.push(item);
            }
        }
        accounting
    }

    pub fn shutdown_workers(&self) {
        {
            let mut state = self.state.lock().unwrap();
            state.shutdown = true;
            self.cv.notify_all();
        }
        let handles: Vec<JoinHandle<()>> = {
            let mut workers = self.workers.lock().unwrap();
            workers.drain(..).collect()
        };
        for handle in handles {
            let _ = handle.join();
        }
    }
}

impl Drop for SubagentManager {
    fn drop(&mut self) {
        let mut state = self.state.lock().unwrap();
        state.shutdown = true;
        self.cv.notify_all();
    }
}

fn record_mut<'a>(state: &'a mut State, agent_id: &str) -> Option<&'a mut Record> {
    state
        .records
        .iter_mut()
        .find(|record| record.agent_id == agent_id)
}

fn take_accounting(record: &mut Record) -> Option<ChildAccounting> {
    let delta_cost = record.total_cost_usd - record.accounted_cost_usd;
    let delta_steps = record.total_steps.saturating_sub(record.accounted_steps);
    record.accounted_cost_usd = record.total_cost_usd;
    record.accounted_steps = record.total_steps;
    if delta_cost != 0.0 || delta_steps != 0 {
        Some(ChildAccounting {
            agent_id: record.agent_id.clone(),
            cost_usd: delta_cost,
            steps: delta_steps,
        })
    } else {
        None
    }
}

fn record_view(record: &Record, verbose: bool) -> AgentRecord {
    AgentRecord {
        agent_id: record.agent_id.clone(),
        name: record.name.clone(),
        role: record.role.clone(),
        description: record.description.clone(),
        status: record.status,
        exit_status: record.exit_status.clone(),
        submission: record.submission.clone(),
        steps: record.total_steps,
        cost_usd: record.total_cost_usd,
        trajectory: record.trajectory.clone(),
        messages: if verbose {
            Some(record.session.messages.clone())
        } else {
            None
        },
    }
}

fn worker_loop(weak: Weak<SubagentManager>) {
    loop {
        let Some(manager) = weak.upgrade() else {
            return;
        };
        let job = {
            let mut state = manager.state.lock().unwrap();
            state.idle_workers += 1;
            manager.cv.notify_all();
            loop {
                if state.shutdown {
                    state.idle_workers = state.idle_workers.saturating_sub(1);
                    return;
                }
                if let Some(job) = state.queue.pop_front() {
                    state.idle_workers = state.idle_workers.saturating_sub(1);
                    break Some(job);
                }
                state = manager.cv.wait(state).unwrap();
            }
        };
        if let Some(job) = job {
            manager.run_job(job);
        }
    }
}
