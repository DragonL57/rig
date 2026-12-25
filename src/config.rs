use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::error::{RigError, Result};
use crate::harness;

pub const DEFAULT_MAX_STEPS: u32 = 100;
pub const DEFAULT_TIME_LIMIT_SECS: u64 = 3600;
pub const DEFAULT_COMMAND_TIMEOUT_SECS: u64 = 120;
pub const DEFAULT_REQUEST_TIMEOUT_SECS: u64 = 120;
pub const DEFAULT_MAX_OUTPUT_TOKENS: u32 = 4096;
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = 4_194_304;
pub const DEFAULT_RETRIES: u32 = 3;
pub const DEFAULT_RETRY_BASE_MS: u64 = 1000;
pub const DEFAULT_KEEP_RUNS: usize = 20;
pub const DEFAULT_CONTEXT_WINDOW_TOKENS: u64 = 200_000;
pub const DEFAULT_COMPACT_RESERVE_TOKENS: u64 = 16_384;
pub const DEFAULT_COMPACT_KEEP_TOKENS: u64 = 20_000;
pub const DEFAULT_MAX_SUBAGENTS: usize = 8;
pub const DEFAULT_SUBAGENT_DEPTH: u32 = 2;
pub const REASONING_EFFORTS: &[&str] = &["off", "low", "medium", "high", "xhigh", "max"];

/// Every limit the run obeys. Config::load is its single owner.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub max_steps: u32,
    pub time_limit_secs: u64,
    pub command_timeout_secs: u64,
    pub request_timeout_secs: u64,
    pub max_output_tokens: u32,
    pub max_response_bytes: usize,
    pub retries: u32,
    pub retry_base_ms: u64,
    pub cost_limit_usd: Option<f64>,
    pub input_cost_per_mtok: Option<f64>,
    pub output_cost_per_mtok: Option<f64>,
    pub cache_read_cost_per_mtok: Option<f64>,
    pub keep_runs: usize,
    pub context_window_tokens: u64,
    pub compact_reserve_tokens: u64,
    pub compact_keep_tokens: u64,
    pub compact_model: Option<String>,
    pub max_subagents: usize,
    pub subagent_depth: u32,
    pub reasoning_effort: Option<String>,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_steps: DEFAULT_MAX_STEPS,
            time_limit_secs: DEFAULT_TIME_LIMIT_SECS,
            command_timeout_secs: DEFAULT_COMMAND_TIMEOUT_SECS,
            request_timeout_secs: DEFAULT_REQUEST_TIMEOUT_SECS,
            max_output_tokens: DEFAULT_MAX_OUTPUT_TOKENS,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
            retries: DEFAULT_RETRIES,
            retry_base_ms: DEFAULT_RETRY_BASE_MS,
            cost_limit_usd: None,
            input_cost_per_mtok: None,
            output_cost_per_mtok: None,
            cache_read_cost_per_mtok: None,
            keep_runs: DEFAULT_KEEP_RUNS,
            context_window_tokens: DEFAULT_CONTEXT_WINDOW_TOKENS,
            compact_reserve_tokens: DEFAULT_COMPACT_RESERVE_TOKENS,
            compact_keep_tokens: DEFAULT_COMPACT_KEEP_TOKENS,
            compact_model: None,
            max_subagents: DEFAULT_MAX_SUBAGENTS,
            subagent_depth: DEFAULT_SUBAGENT_DEPTH,
            reasoning_effort: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Overrides {
    pub model: Option<String>,
    pub api_base: Option<String>,
    pub api_key_file: Option<PathBuf>,
    pub max_steps: Option<u32>,
    pub time_limit_secs: Option<u64>,
    pub command_timeout_secs: Option<u64>,
    pub cost_limit_usd: Option<f64>,
}

#[derive(Clone)]
pub struct Config {
    pub limits: Limits,
    pub model: String,
    pub api_base: String,
    pub api_key: String,
    pub harness_home: PathBuf,
    pub cwd: PathBuf,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("limits", &self.limits)
            .field("model", &self.model)
            .field("api_base", &self.api_base)
            .field("api_key", &"<redacted>")
            .field("harness_home", &self.harness_home)
            .field("cwd", &self.cwd)
            .finish()
    }
}

fn env_string(env: &BTreeMap<String, String>, name: &str) -> Option<String> {
    env.get(name).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn env_u64(env: &BTreeMap<String, String>, name: &str) -> Result<Option<u64>> {
    match env_string(env, name) {
        None => Ok(None),
        Some(raw) => raw
            .parse::<u64>()
            .map(Some)
            .map_err(|_| RigError::Config(format!("{name} must be a non-negative integer, got {raw:?}"))),
    }
}

fn env_f64(env: &BTreeMap<String, String>, name: &str) -> Result<Option<f64>> {
    match env_string(env, name) {
        None => Ok(None),
        Some(raw) => match raw.parse::<f64>() {
            Ok(value) if value.is_finite() && value >= 0.0 => Ok(Some(value)),
            _ => Err(RigError::Config(format!("{name} must be a non-negative number, got {raw:?}"))),
        },
    }
}

impl Config {
    pub fn load(overrides: &Overrides, cwd: &Path) -> Result<Config> {
        let env: BTreeMap<String, String> = std::env::vars().collect();
        Config::from_map(&env, overrides, cwd)
    }

    /// Resolve configuration from a variable map and overrides; queries the current executable
    /// directory for harness-home resolution without mutating process env.
    pub fn from_map(env: &BTreeMap<String, String>, overrides: &Overrides, cwd: &Path) -> Result<Config> {
        let model = overrides
            .model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .or_else(|| env_string(env, "RIG_MODEL"))
            .ok_or_else(|| RigError::Config("RIG_MODEL is not set; pass --model or set RIG_MODEL".into()))?;
        let raw_base = overrides
            .api_base
            .clone()
            .or_else(|| env_string(env, "RIG_API_BASE"))
            .ok_or_else(|| RigError::Config("RIG_API_BASE is not set; pass --api-base or set RIG_API_BASE".into()))?;
        let api_base = raw_base.trim_end_matches('/').to_string();
        if !(api_base.starts_with("https://") || api_base.starts_with("http://")) {
            return Err(RigError::Config(format!("RIG_API_BASE must start with https:// or http://, got {api_base:?}")));
        }
        let api_key = match &overrides.api_key_file {
            Some(file) => read_api_key_file(file)?,
            None => match env_string(env, "RIG_API_KEY") {
                Some(key) => key,
                None => match env_string(env, "RIG_API_KEY_FILE") {
                    Some(raw) => read_api_key_file(Path::new(&raw))?,
                    None => {
                        return Err(RigError::Config(
                            "RIG_API_KEY is not set; export RIG_API_KEY or set RIG_API_KEY_FILE to a file holding the key"
                                .into(),
                        ))
                    }
                },
            },
        };

        let mut limits = Limits::default();
        if let Some(v) = overrides.max_steps {
            limits.max_steps = v;
        } else if let Some(v) = env_u64(env, "RIG_MAX_STEPS")? {
            limits.max_steps = u32::try_from(v).map_err(|_| RigError::Config("RIG_MAX_STEPS is too large".into()))?;
        }
        if let Some(v) = overrides.time_limit_secs {
            limits.time_limit_secs = v;
        } else if let Some(v) = env_u64(env, "RIG_TIME_LIMIT_SECS")? {
            limits.time_limit_secs = v;
        }
        if let Some(v) = overrides.command_timeout_secs.or(env_u64(env, "RIG_COMMAND_TIMEOUT_SECS")?) {
            if v == 0 {
                return Err(RigError::Config("RIG_COMMAND_TIMEOUT_SECS must be above 0".into()));
            }
            limits.command_timeout_secs = v;
        }
        if let Some(v) = env_u64(env, "RIG_REQUEST_TIMEOUT_SECS")? {
            if v == 0 {
                return Err(RigError::Config("RIG_REQUEST_TIMEOUT_SECS must be above 0".into()));
            }
            limits.request_timeout_secs = v;
        }
        if let Some(v) = env_u64(env, "RIG_MAX_OUTPUT_TOKENS")? {
            limits.max_output_tokens = u32::try_from(v).map_err(|_| RigError::Config("RIG_MAX_OUTPUT_TOKENS is too large".into()))?;
        }
        if let Some(v) = env_u64(env, "RIG_MAX_RESPONSE_BYTES")? {
            limits.max_response_bytes = usize::try_from(v).map_err(|_| RigError::Config("RIG_MAX_RESPONSE_BYTES is too large".into()))?;
        }
        if let Some(v) = env_u64(env, "RIG_RETRIES")? {
            limits.retries = u32::try_from(v).map_err(|_| RigError::Config("RIG_RETRIES is too large".into()))?;
        }
        if let Some(v) = env_u64(env, "RIG_RETRY_BASE_MS")? {
            limits.retry_base_ms = v;
        }
        if let Some(v) = env_u64(env, "RIG_KEEP_RUNS")? {
            limits.keep_runs = usize::try_from(v).map_err(|_| RigError::Config("RIG_KEEP_RUNS is too large".into()))?;
        }
        if let Some(v) = env_u64(env, "RIG_CONTEXT_WINDOW_TOKENS")? {
            limits.context_window_tokens = v;
        }
        if let Some(v) = env_u64(env, "RIG_COMPACT_RESERVE_TOKENS")? {
            limits.compact_reserve_tokens = v;
        }
        if let Some(v) = env_u64(env, "RIG_COMPACT_KEEP_TOKENS")? {
            limits.compact_keep_tokens = v;
        }
        limits.compact_model = env_string(env, "RIG_COMPACT_MODEL");
        if let Some(raw) = env_string(env, "RIG_REASONING_EFFORT") {
            let value = raw.to_ascii_lowercase();
            if !REASONING_EFFORTS.contains(&value.as_str()) {
                return Err(RigError::Config(format!(
                    "RIG_REASONING_EFFORT must be one of {}, got {raw:?}",
                    REASONING_EFFORTS.join(", ")
                )));
            }
            limits.reasoning_effort = Some(value);
        }
        if let Some(v) = env_u64(env, "RIG_MAX_SUBAGENTS")? {
            if !(1..=32).contains(&v) {
                return Err(RigError::Config(format!("RIG_MAX_SUBAGENTS must be between 1 and 32, got {v}")));
            }
            limits.max_subagents = usize::try_from(v).map_err(|_| RigError::Config("RIG_MAX_SUBAGENTS is too large".into()))?;
        }
        if let Some(v) = env_u64(env, "RIG_SUBAGENT_DEPTH")? {
            if !(1..=32).contains(&v) {
                return Err(RigError::Config(format!("RIG_SUBAGENT_DEPTH must be between 1 and 32, got {v}")));
            }
            limits.subagent_depth = u32::try_from(v).map_err(|_| RigError::Config("RIG_SUBAGENT_DEPTH is too large".into()))?;
        }
        if limits.context_window_tokens > 0 {
            if limits.compact_keep_tokens == 0 {
                return Err(RigError::Config(
                    "RIG_COMPACT_KEEP_TOKENS must be above 0 when RIG_CONTEXT_WINDOW_TOKENS is enabled".into(),
                ));
            }
            if limits.context_window_tokens <= limits.compact_reserve_tokens.saturating_add(limits.compact_keep_tokens) {
                return Err(RigError::Config(format!(
                    "RIG_CONTEXT_WINDOW_TOKENS must be greater than RIG_COMPACT_RESERVE_TOKENS + RIG_COMPACT_KEEP_TOKENS, got window {} reserve {} keep {}; set RIG_CONTEXT_WINDOW_TOKENS=0 to disable compaction",
                    limits.context_window_tokens, limits.compact_reserve_tokens, limits.compact_keep_tokens
                )));
            }
        }
        limits.input_cost_per_mtok = env_f64(env, "RIG_INPUT_COST_PER_MTOK")?;
        limits.output_cost_per_mtok = env_f64(env, "RIG_OUTPUT_COST_PER_MTOK")?;
        limits.cache_read_cost_per_mtok = env_f64(env, "RIG_CACHE_READ_COST_PER_MTOK")?;
        limits.cost_limit_usd = overrides.cost_limit_usd.or(env_f64(env, "RIG_COST_LIMIT")?);
        if let Some(limit) = limits.cost_limit_usd {
            if limit <= 0.0 {
                return Err(RigError::Config("RIG_COST_LIMIT must be above 0".into()));
            }
            if limits.input_cost_per_mtok.is_none() {
                return Err(RigError::Config("RIG_COST_LIMIT is set but RIG_INPUT_COST_PER_MTOK is missing; set both per-MTok prices".into()));
            }
            if limits.output_cost_per_mtok.is_none() {
                return Err(RigError::Config("RIG_COST_LIMIT is set but RIG_OUTPUT_COST_PER_MTOK is missing; set both per-MTok prices".into()));
            }
        }

        let harness_home = harness::resolve_home_with(
            env_string(env, "RIG_HOME").as_deref(),
            env_string(env, "XDG_DATA_HOME").as_deref(),
            env_string(env, "HOME").as_deref(),
            &harness::executable_dir()?,
        )?;
        Ok(Config {
            limits,
            model,
            api_base,
            api_key,
            harness_home,
            cwd: cwd.to_path_buf(),
        })
    }
}

fn read_api_key_file(file: &Path) -> Result<String> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| RigError::io(format!("cannot read API key file {}", file.display()), e))?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(RigError::Config(format!("API key file {} is empty", file.display())));
    }
    Ok(trimmed.to_string())
}
