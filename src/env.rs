use std::collections::BTreeMap;
use std::io::{self, Read};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::config::Limits;
use crate::error::{RigError, Result};
use crate::message::{Action, ActionKind, EnvOutput, ObservationDetail};

pub const SUBMIT_MARKER: &str = "COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT";
pub const OUTPUT_CAP_BYTES: usize = 1_048_576;
pub const SCRUB_ENV_KEYS: [&str; 2] = ["RIG_API_KEY", "RIG_API_KEY_FILE"];

const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Clone, Debug)]
pub struct EnvConfig {
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    pub command_timeout_secs: u64,
    pub output_cap_bytes: usize,
    pub secret: Option<String>,
}

impl EnvConfig {
    pub fn for_cwd(cwd: &Path, limits: &Limits) -> Self {
        EnvConfig {
            cwd: cwd.to_path_buf(),
            env: BTreeMap::new(),
            command_timeout_secs: limits.command_timeout_secs,
            output_cap_bytes: OUTPUT_CAP_BYTES,
            secret: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExecOutcome {
    Completed(EnvOutput),
    Submitted { submission: String, output: EnvOutput },
}

pub trait Environment: Send + Sync {
    fn execute(&self, action: &Action, remaining: Option<Duration>) -> Result<ExecOutcome>;
    fn serialize_info(&self) -> Value;
}

/// Build the child process environment: inherited vars minus scrub keys (and
/// minus any value containing the secret), plus explicit overrides.
pub fn child_env(
    base: &BTreeMap<String, String>,
    overrides: &BTreeMap<String, String>,
    secret: Option<&str>,
) -> BTreeMap<String, String> {
    let secret = secret.filter(|value| !value.is_empty());
    let allowed = |key: &str, value: &str| -> bool {
        !SCRUB_ENV_KEYS.contains(&key) && !secret.is_some_and(|secret| value.contains(secret))
    };
    let mut env: BTreeMap<String, String> = base
        .iter()
        .filter(|(key, value)| allowed(key.as_str(), value.as_str()))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    for (key, value) in overrides {
        if allowed(key.as_str(), value.as_str()) {
            env.insert(key.clone(), value.clone());
        }
    }
    env
}

pub struct LocalEnvironment {
    config: EnvConfig,
}

impl LocalEnvironment {
    pub fn new(config: EnvConfig) -> Self {
        LocalEnvironment { config }
    }
}

impl Environment for LocalEnvironment {
    fn execute(&self, action: &Action, remaining: Option<Duration>) -> Result<ExecOutcome> {
        let ActionKind::Bash { command: script } = &action.kind else {
            return Err(RigError::Workflow(format!(
                "environment executes only bash actions, got {}",
                action.kind.tool_name()
            )));
        };
        let timeout_secs = effective_timeout_secs(self.config.command_timeout_secs, remaining);
        let output_cap = self.config.output_cap_bytes;
        let inherited: BTreeMap<String, String> = std::env::vars().collect();
        let child_environment = child_env(&inherited, &self.config.env, self.config.secret.as_deref());
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg(script)
            .current_dir(&self.config.cwd)
            .env_clear()
            .envs(&child_environment)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // SAFETY: pre_exec runs between fork and exec; setsid is async-signal-safe.
        // It puts the child in its own session and process group so a timeout can
        // kill every descendant by negative pid.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }

        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => return Ok(failed_outcome(format!("Failed to spawn command: {error}"))),
        };
        let pid = child.id();
        let (stdout, stderr) = match (child.stdout.take(), child.stderr.take()) {
            (Some(stdout), Some(stderr)) => (stdout, stderr),
            _ => {
                let cleanup = abort_child(&mut child, pid);
                let source = io::Error::new(io::ErrorKind::Other, "spawned child lacks stdout or stderr pipe");
                return Err(abort_error("command output pipes were not created", source, cleanup));
            }
        };

        let stdout_handle = match spawn_stream_reader("rig-env-stdout", stdout, output_cap) {
            Ok(handle) => handle,
            Err(error) => {
                let cleanup = abort_child(&mut child, pid);
                return Err(abort_error("cannot start stdout reader thread", error, cleanup));
            }
        };
        let stderr_handle = match spawn_stream_reader("rig-env-stderr", stderr, output_cap) {
            Ok(handle) => handle,
            Err(error) => {
                let cleanup = abort_child(&mut child, pid);
                let _ = stdout_handle.join();
                return Err(abort_error("cannot start stderr reader thread", error, cleanup));
            }
        };

        let timeout = Duration::from_secs(timeout_secs);
        let started = Instant::now();
        let mut status: Option<ExitStatus> = None;
        let mut timed_out = false;
        loop {
            if status.is_none() {
                status = match child.try_wait() {
                    Ok(value) => value,
                    Err(error) => {
                        let cleanup = abort_child(&mut child, pid);
                        let _ = stdout_handle.join();
                        let _ = stderr_handle.join();
                        return Err(abort_error("waiting for command process failed", error, cleanup));
                    }
                };
            }
            let readers_finished = stdout_handle.is_finished() && stderr_handle.is_finished();
            if status.is_some() && readers_finished {
                break;
            }
            let elapsed = started.elapsed();
            if elapsed >= timeout {
                timed_out = true;
                break;
            }
            thread::sleep(POLL_INTERVAL.min(timeout - elapsed));
        }

        if timed_out {
            if let Err(error) = kill_process_group(pid) {
                let cleanup = abort_child(&mut child, pid);
                let _ = stdout_handle.join();
                let _ = stderr_handle.join();
                return Err(abort_error(
                    &format!("failed to kill process group {pid} for timed-out command"),
                    error,
                    cleanup,
                ));
            }
            if status.is_none() {
                if let Err(error) = child.wait() {
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(RigError::io("waiting for timed-out command process failed", error));
                }
            }
        }
        let stdout_joined = stdout_handle.join();
        let stderr_joined = stderr_handle.join();

        let (stdout_bytes, stdout_capped) = match resolve_reader(stdout_joined, "stdout")? {
            Ok(captured) => captured,
            Err(error) => return Ok(failed_outcome(format!("Failed to read command stdout: {error}"))),
        };
        let (stderr_bytes, stderr_capped) = match resolve_reader(stderr_joined, "stderr")? {
            Ok(captured) => captured,
            Err(error) => return Ok(failed_outcome(format!("Failed to read command stderr: {error}"))),
        };
        let output = combine_output(&stdout_bytes, &stderr_bytes, stdout_capped, stderr_capped, output_cap);

        if timed_out {
            return Ok(ExecOutcome::Completed(EnvOutput {
                output,
                offload_path: None,
                detail: ObservationDetail::Bash {
                    returncode: -1,
                    exception_info: format!("Command timed out after {timeout_secs} seconds"),
                },
            }));
        }

        let status = match status {
            Some(status) => status,
            None => {
                return Err(RigError::io(
                    "command process exited without an exit status",
                    io::Error::new(io::ErrorKind::Other, "missing exit status"),
                ))
            }
        };
        let returncode = returncode_from_status(status);
        if returncode == 0 {
            let stdout_text = String::from_utf8_lossy(&stdout_bytes);
            if let Some(submission) = submission_from_stdout(&stdout_text) {
                return Ok(ExecOutcome::Submitted {
                    submission,
                    output: EnvOutput {
                        output,
                        offload_path: None,
                        detail: ObservationDetail::Bash { returncode, exception_info: String::new() },
                    },
                });
            }
        }
        Ok(ExecOutcome::Completed(EnvOutput {
            output,
            offload_path: None,
            detail: ObservationDetail::Bash { returncode, exception_info: String::new() },
        }))
    }

    fn serialize_info(&self) -> Value {
        serde_json::json!({
            "type": "local",
            "cwd": self.config.cwd.display().to_string(),
            "command_timeout_secs": self.config.command_timeout_secs,
            "output_cap_bytes": self.config.output_cap_bytes,
        })
    }
}

fn effective_timeout_secs(configured_secs: u64, remaining: Option<Duration>) -> u64 {
    let clamped_by_remaining = remaining.map(|left| left.as_secs().max(1)).unwrap_or(u64::MAX);
    configured_secs.min(clamped_by_remaining).max(1)
}

fn spawn_stream_reader<R>(
    name: &str,
    reader: R,
    cap: usize,
) -> io::Result<JoinHandle<io::Result<(Vec<u8>, bool)>>>
where
    R: Read + Send + 'static,
{
    thread::Builder::new().name(name.to_string()).spawn(move || read_stream(reader, cap))
}

fn read_stream<R: Read>(mut reader: R, cap: usize) -> io::Result<(Vec<u8>, bool)> {
    let mut kept = Vec::new();
    let mut buffer = [0u8; 8_192];
    let mut capped = false;
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let room = cap.saturating_sub(kept.len());
        if count <= room {
            kept.extend_from_slice(&buffer[..count]);
        } else {
            kept.extend_from_slice(&buffer[..room]);
            capped = true;
        }
    }
    Ok((kept, capped))
}

fn kill_process_group(pid: u32) -> io::Result<()> {
    let result = unsafe { libc::kill(-(pid as libc::pid_t), libc::SIGKILL) };
    if result == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        // The group vanished first (typically the process was already reaped).
        return Ok(());
    }
    Err(error)
}

fn abort_child(child: &mut Child, pid: u32) -> io::Result<()> {
    let kill_result = kill_process_group(pid);
    let wait_result = child.wait().map(|_| ());
    kill_result.and(wait_result)
}

fn abort_error(context: &str, source: io::Error, cleanup: io::Result<()>) -> RigError {
    match cleanup {
        Ok(()) => RigError::io(context, source),
        Err(cleanup_error) => RigError::io(format!("{context} ({source}); cleanup failed"), cleanup_error),
    }
}

fn resolve_reader(
    joined: thread::Result<io::Result<(Vec<u8>, bool)>>,
    stream: &str,
) -> Result<io::Result<(Vec<u8>, bool)>> {
    joined.map_err(|_| {
        RigError::io(
            format!("command {stream} reader thread panicked"),
            io::Error::new(io::ErrorKind::Other, format!("{stream} reader thread panicked")),
        )
    })
}

fn failed_outcome(exception_info: String) -> ExecOutcome {
    ExecOutcome::Completed(EnvOutput {
        output: String::new(),
        offload_path: None,
        detail: ObservationDetail::Bash { returncode: -1, exception_info },
    })
}

fn returncode_from_status(status: ExitStatus) -> i32 {
    match status.code() {
        Some(code) => code,
        None => -status.signal().unwrap_or(1),
    }
}

fn submission_from_stdout(stdout: &str) -> Option<String> {
    let (first_line, rest) = match stdout.split_once('\n') {
        Some((first_line, rest)) => (first_line, rest),
        None => (stdout, ""),
    };
    if first_line.trim_end_matches('\r') == SUBMIT_MARKER {
        Some(rest.trim().to_string())
    } else {
        None
    }
}

fn combine_output(
    stdout: &[u8],
    stderr: &[u8],
    stdout_capped: bool,
    stderr_capped: bool,
    cap: usize,
) -> String {
    let mut combined = Vec::with_capacity(stdout.len() + stderr.len());
    combined.extend_from_slice(stdout);
    combined.extend_from_slice(stderr);
    let overflow = stdout_capped || stderr_capped || combined.len() > cap;
    let text = String::from_utf8_lossy(&combined);
    let kept = truncate_utf8(&text, cap);
    if overflow {
        format!("{kept}\n[output truncated at {cap} bytes]")
    } else {
        kept.to_string()
    }
}

fn truncate_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
