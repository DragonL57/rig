use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::agent::{
    runs_dir, Agent, AgentConfig, RunMetadata, RunOutcome, TrajectoryWriter,
    MAX_CONSECUTIVE_FORMAT_ERRORS,
};
use crate::config::{Config, Overrides};
use crate::env::{EnvConfig, LocalEnvironment};
use crate::error::{RigError, Result};
use crate::harness::{self, AllowedSubagents};
use crate::message::ToolSet;
use crate::model::{ModelConfig, OpenAiModel};
use crate::subagent::{
    ChildOutcome, LaunchRequest, SubagentControl, SubagentLauncher, SubagentManager,
};

#[derive(Clone, Debug, Default)]
pub struct RunArgs {
    pub task: String,
    pub task_id: Option<String>,
    pub cwd: Option<PathBuf>,
    pub model: Option<String>,
    pub api_base: Option<String>,
    pub api_key_file: Option<PathBuf>,
    pub max_steps: Option<u32>,
    pub time_limit_secs: Option<u64>,
    pub cost_limit_usd: Option<f64>,
    pub output: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct RoleArgs {
    pub role: String,
    pub brief: String,
    pub cwd: Option<PathBuf>,
    pub out: Option<PathBuf>,
    pub task_id: Option<String>,
    pub model: Option<String>,
    pub api_base: Option<String>,
    pub api_key_file: Option<PathBuf>,
    pub max_turns: Option<u32>,
    pub time_limit_secs: Option<u64>,
    pub cost_limit_usd: Option<f64>,
    pub output: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoleReport {
    pub role: String,
    pub exit_status: String,
    pub submission: String,
    pub steps: u32,
    pub cost_usd: f64,
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub trajectory: Option<String>,
}

fn resolve_cwd(cwd: Option<PathBuf>) -> Result<PathBuf> {
    match cwd {
        Some(path) => Ok(path),
        None => std::env::current_dir()
            .map_err(|error| RigError::io("cannot determine current directory", error)),
    }
}

// Keeps a CLI-supplied task id or role slug from becoming path segments with separators.
fn slugify(raw: &str) -> String {
    let lowered = raw.trim().to_ascii_lowercase();
    let mut slug = String::new();
    let mut pending_dash = false;
    for ch in lowered.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            slug.push(ch);
            pending_dash = false;
        } else {
            pending_dash = true;
        }
    }
    if slug.is_empty() {
        "run".to_string()
    } else {
        slug
    }
}

fn create_run_dir(cwd: &Path, slug: &str, keep_runs: usize) -> Result<PathBuf> {
    let now = OffsetDateTime::now_utc();
    let timestamp = format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    );
    let run_dir = runs_dir(cwd).join(format!(
        "{timestamp}-{}-{}",
        slugify(slug),
        std::process::id()
    ));
    std::fs::create_dir_all(&run_dir).map_err(|error| {
        RigError::io(
            format!("cannot create run directory {}", run_dir.display()),
            error,
        )
    })?;
    TrajectoryWriter::prune_runs(cwd, keep_runs)?;
    Ok(run_dir)
}

fn build_agent(
    config: &Config,
    system_text: String,
    trajectory_path: PathBuf,
    model_name: &str,
    limits: &crate::config::Limits,
    allowed_tools: ToolSet,
) -> Result<Agent<OpenAiModel, LocalEnvironment>> {
    let model_config = ModelConfig {
        model: model_name.to_string(),
        api_base: config.api_base.clone(),
        api_key: config.api_key.clone(),
        limits: limits.clone(),
        session_id: crate::model::new_session_id(),
    };
    let mut env_config = EnvConfig::for_cwd(&config.cwd, limits);
    env_config.secret = Some(config.api_key.clone());
    let env = LocalEnvironment::new(env_config);
    let writer = TrajectoryWriter::new(trajectory_path);
    let agent_config = AgentConfig {
        system_text,
        instance_template: harness::task_template(&config.harness_home)?,
        limits: limits.clone(),
        max_consecutive_format_errors: MAX_CONSECUTIVE_FORMAT_ERRORS,
        trajectory: Some(writer),
    };
    let model = OpenAiModel::new(model_config)?.with_allowed_tools(allowed_tools);
    Ok(Agent::new(model, env, agent_config))
}

struct RoleLauncher {
    config: Config,
}

impl RoleLauncher {
    fn tool_set(&self, request: &LaunchRequest) -> ToolSet {
        let subagents = request.depth < self.config.limits.subagent_depth
            && request.role.allowed_subagents != AllowedSubagents::None;
        if subagents {
            ToolSet::all()
        } else {
            ToolSet::bash_only()
        }
    }
}

impl SubagentLauncher for RoleLauncher {
    fn launch(
        &self,
        request: LaunchRequest,
        control: Arc<SubagentControl>,
        manager: Arc<SubagentManager>,
    ) -> Result<ChildOutcome> {
        let contract = harness::contract(&request.harness_home)?;
        let system_text = format!("{contract}\n\n{}", request.role.body);
        let allowed_tools = self.tool_set(&request);
        let mut agent = build_agent(
            &self.config,
            system_text,
            request.trajectory_path.clone(),
            &request.model,
            &request.limits,
            allowed_tools,
        )?;
        agent.set_subagent_launcher(manager);
        agent.set_subagent_scope(request.depth, request.role.allowed_subagents.clone());
        agent.set_run_metadata(RunMetadata {
            model: request.model.clone(),
            task_id: request.task_id.clone(),
            cwd: request.cwd.clone(),
            harness_home: request.harness_home.clone(),
        });
        if let Some(snapshot) = request.resume_state.clone() {
            agent.restore_session(snapshot);
        } else if !request.parent_messages.is_empty() {
            agent.seed_inherited_context(request.parent_messages.clone());
        }
        let vars = run_vars(
            &request.prompt,
            &request.task_id,
            &request.cwd,
            &request.harness_home,
            &request.role.name,
        );
        let outcome = agent.run_with_control(&request.prompt, &vars, Some(control))?;
        Ok(ChildOutcome {
            exit_status: outcome.exit_status,
            submission: outcome.submission,
            steps: outcome.steps,
            cost_usd: outcome.cost_usd,
            trajectory: outcome.trajectory_path,
            session: agent.snapshot_session(),
        })
    }
}

fn attach_subagents(
    agent: &mut Agent<OpenAiModel, LocalEnvironment>,
    config: &Config,
    run_dir: &Path,
    depth: u32,
    allowed: AllowedSubagents,
    task_id: &str,
) {
    let api_key = config.api_key.clone();
    let manager = SubagentManager::new(
        run_dir.to_path_buf(),
        Arc::new(RoleLauncher { config: config.clone() }),
        config.limits.max_subagents,
        config.limits.subagent_depth,
        Arc::new(move |text: &str| crate::model::redact_secret(text, Some(&api_key))),
    );
    agent.set_subagent_launcher(manager);
    agent.set_subagent_scope(depth, allowed);
    agent.set_run_metadata(RunMetadata {
        model: config.model.clone(),
        task_id: task_id.to_string(),
        cwd: config.cwd.clone(),
        harness_home: config.harness_home.clone(),
    });
}

fn run_vars(
    task: &str,
    task_id: &str,
    cwd: &Path,
    rig_home: &Path,
    role: &str,
) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    vars.insert("task".to_string(), task.to_string());
    vars.insert("task_id".to_string(), task_id.to_string());
    vars.insert("cwd".to_string(), cwd.display().to_string());
    vars.insert("rig_home".to_string(), rig_home.display().to_string());
    vars.insert("role".to_string(), role.to_string());
    vars
}

fn open_agent(
    args: RunArgs,
    slug: &str,
    session_mode: bool,
) -> Result<(
    Agent<OpenAiModel, LocalEnvironment>,
    BTreeMap<String, String>,
    PathBuf,
)> {
    let cwd = resolve_cwd(args.cwd)?;
    let overrides = Overrides {
        model: args.model.clone(),
        api_base: args.api_base.clone(),
        api_key_file: args.api_key_file.clone(),
        max_steps: args.max_steps,
        time_limit_secs: args.time_limit_secs,
        command_timeout_secs: None,
        cost_limit_usd: args.cost_limit_usd,
    };
    let config = Config::load(&overrides, &cwd)?;
    let run_dir = create_run_dir(&cwd, slug, config.limits.keep_runs)?;
    let system_text = harness::contract(&config.harness_home)?;
    let trajectory_path = args
        .output
        .clone()
        .unwrap_or_else(|| run_dir.join("trajectory.json"));
    let mut agent = build_agent(
        &config,
        system_text,
        trajectory_path.clone(),
        &config.model,
        &config.limits,
        ToolSet::all(),
    )?;
    let task_id = args.task_id.clone().unwrap_or_else(|| "-".to_string());
    attach_subagents(&mut agent, &config, &run_dir, 0, AllowedSubagents::All, &task_id);
    if session_mode {
        agent.set_session_mode(true);
    }
    let task = if session_mode { "" } else { &args.task };
    let vars = run_vars(task, &task_id, &cwd, &config.harness_home, "main");
    Ok((agent, vars, trajectory_path))
}

pub struct Session {
    agent: Agent<OpenAiModel, LocalEnvironment>,
    vars: BTreeMap<String, String>,
    trajectory_path: PathBuf,
}

impl Session {
    pub fn open(args: RunArgs) -> Result<Session> {
        let (agent, vars, trajectory_path) = open_agent(args, "interactive", true)?;
        Ok(Session {
            agent,
            vars,
            trajectory_path,
        })
    }

    pub fn run_turn(&mut self, task: &str) -> Result<RunOutcome> {
        self.agent.run_turn(task, &self.vars)
    }

    pub fn reset(&mut self) {
        self.agent.reset_session();
    }

    pub fn trajectory_path(&self) -> &Path {
        &self.trajectory_path
    }

    pub fn close(&mut self) {
        self.agent.close_session();
    }
}

pub fn run_main(args: RunArgs) -> Result<RunOutcome> {
    let task = args.task.clone();
    let slug = args.task_id.clone().unwrap_or_else(|| "task".to_string());
    let (mut agent, vars, _) = open_agent(args, &slug, false)?;
    agent.run(&task, &vars)
}

fn read_brief(brief: &str) -> Result<String> {
    if brief == "-" {
        std::io::read_to_string(std::io::stdin())
            .map_err(|error| RigError::io("cannot read brief from stdin", error))
    } else {
        std::fs::read_to_string(brief)
            .map_err(|error| RigError::io(format!("cannot read brief {brief}"), error))
    }
}

fn write_json(path: &Path, bytes: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| {
                RigError::io(
                    format!("cannot create report directory {}", parent.display()),
                    error,
                )
            })?;
        }
    }
    std::fs::write(path, bytes)
        .map_err(|error| RigError::io(format!("cannot write report {}", path.display()), error))
}

pub fn run_role(args: RoleArgs) -> Result<RoleReport> {
    let cwd = resolve_cwd(args.cwd)?;
    let home = harness::resolve_home_from_env()?;
    let spec = harness::load_role(&home, &args.role)?;
    let brief = read_brief(&args.brief)?;

    let overrides = Overrides {
        model: args.model.clone().or_else(|| spec.model.clone()),
        api_base: args.api_base.clone(),
        api_key_file: args.api_key_file.clone(),
        max_steps: args.max_turns.or(Some(spec.max_turns)),
        time_limit_secs: args.time_limit_secs,
        command_timeout_secs: None,
        cost_limit_usd: args.cost_limit_usd,
    };
    let config = Config::load(&overrides, &cwd)?;
    let run_dir = create_run_dir(&cwd, &args.role, config.limits.keep_runs)?;
    let contract = harness::contract(&config.harness_home)?;
    let system_text = format!("{contract}\n\n{}", spec.body);
    let trajectory_path = args
        .output
        .clone()
        .unwrap_or_else(|| run_dir.join("trajectory.json"));
    let allowed_tools = if spec.allowed_subagents != AllowedSubagents::None {
        ToolSet::all()
    } else {
        ToolSet::bash_only()
    };
    let mut agent = build_agent(
        &config,
        system_text,
        trajectory_path,
        &config.model,
        &config.limits,
        allowed_tools,
    )?;
    let task_id = args.task_id.clone().unwrap_or_else(|| "-".to_string());
    attach_subagents(
        &mut agent,
        &config,
        &run_dir,
        0,
        spec.allowed_subagents.clone(),
        &task_id,
    );
    let vars = run_vars(
        &brief,
        &task_id,
        &cwd,
        &config.harness_home,
        &args.role,
    );
    let outcome = agent.run(&brief, &vars)?;

    let report = RoleReport {
        role: args.role,
        exit_status: outcome.exit_status,
        submission: outcome.submission,
        steps: outcome.steps,
        cost_usd: outcome.cost_usd,
        prompt_tokens: outcome.prompt_tokens,
        cached_tokens: outcome.cached_tokens,
        trajectory: outcome.trajectory_path,
    };
    let json = serde_json::to_string_pretty(&report)
        .map_err(|error| RigError::json("serialize role report", error))?;
    let bytes = format!("{json}\n");
    write_json(&run_dir.join("result.json"), &bytes)?;
    if let Some(out) = &args.out {
        write_json(out, &bytes)?;
    }
    Ok(report)
}
