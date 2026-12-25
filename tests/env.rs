#[path = "support/write_file.rs"]
mod write_file;

use write_file::write_file;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rig::config::Limits;
use rig::env::{child_env, EnvConfig, Environment, ExecOutcome, LocalEnvironment, OUTPUT_CAP_BYTES, SUBMIT_MARKER};
use rig::message::{Action, ActionKind, ObservationDetail};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-env-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn action(command: &str) -> Action {
    Action { tool_call_id: None, kind: ActionKind::Bash { command: command.to_string() } }
}

fn env_with(cwd: &std::path::Path, timeout_secs: u64) -> LocalEnvironment {
    let mut config = EnvConfig::for_cwd(cwd, &Limits::default());
    config.command_timeout_secs = timeout_secs;
    LocalEnvironment::new(config)
}

#[test]
fn runs_command_in_cwd_and_captures_output() {
    let dir = temp_dir("capture");
    let outcome = env_with(&dir, 30).execute(&action("pwd; echo out; echo err >&2; exit 3"), None).expect("execute");
    let ExecOutcome::Completed(output) = outcome else { panic!("expected completed outcome") };
    let ObservationDetail::Bash { returncode, exception_info } = &output.detail else { panic!("bash detail") };
    assert_eq!(*returncode, 3);
    assert!(output.output.contains(&dir.display().to_string()), "output: {}", output.output);
    assert!(output.output.contains("out"));
    assert!(output.output.contains("err"));
    assert!(exception_info.is_empty());
}

#[test]
fn submit_marker_with_zero_exit_submits() {
    let dir = temp_dir("submit");
    let command = format!("printf '{SUBMIT_MARKER}\\nfinal answer\\n'; exit 0");
    let outcome = env_with(&dir, 30).execute(&action(&command), None).expect("execute");
    match outcome {
        ExecOutcome::Submitted { submission, .. } => assert!(submission.contains("final answer")),
        other => panic!("expected submitted outcome, got {other:?}"),
    }
}

#[test]
fn submit_marker_with_nonzero_exit_is_not_submitted() {
    let dir = temp_dir("submit-fail");
    let command = format!("printf '{SUBMIT_MARKER}\\nanswer\\n'; exit 2");
    let outcome = env_with(&dir, 30).execute(&action(&command), None).expect("execute");
    match outcome {
        ExecOutcome::Completed(output) => match &output.detail { ObservationDetail::Bash { returncode, .. } => assert_eq!(*returncode, 2), _ => panic!("bash detail") },
        other => panic!("rc 2 must not submit, got {other:?}"),
    }
}

#[test]
fn timeout_kills_process_group_and_is_reported() {
    let dir = temp_dir("timeout");
    let started = Instant::now();
    let outcome = env_with(&dir, 1)
        .execute(&action("sleep 30 & echo $! > child.pid; wait"), None)
        .expect("execute");
    assert!(started.elapsed() < Duration::from_secs(5), "timeout returns promptly");
    let ExecOutcome::Completed(output) = outcome else { panic!("timeout must not submit") };
    let ObservationDetail::Bash { returncode, exception_info } = &output.detail else { panic!("bash detail") };
    assert_ne!(*returncode, 0);
    assert!(exception_info.to_lowercase().contains("timed out") || exception_info.to_lowercase().contains("timeout"), "exception_info: {exception_info}");
    if let Ok(pid) = std::fs::read_to_string(dir.join("child.pid")) {
        let pid = pid.trim().to_string();
        if !pid.is_empty() {
            std::thread::sleep(Duration::from_millis(100));
            assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists(), "sleep child {pid} in the process group was killed");
        }
    }
}

#[test]
fn remaining_wall_time_clamps_command_timeout() {
    let dir = temp_dir("clamp");
    let started = Instant::now();
    let outcome = env_with(&dir, 120)
        .execute(&action("sleep 5"), Some(Duration::from_millis(600)))
        .expect("execute");
    assert!(started.elapsed() < Duration::from_secs(3), "remaining wall time clamps the command timeout");
    let ExecOutcome::Completed(output) = outcome else { panic!("timeout must not submit") };
    let ObservationDetail::Bash { returncode, .. } = &output.detail else { panic!("bash detail") };
    assert_ne!(*returncode, 0);
}

#[test]
fn output_cap_truncates_and_marks() {
    let dir = temp_dir("cap");
    let outcome = env_with(&dir, 60)
        .execute(&action("head -c 2000000 /dev/zero | tr '\\0' 'a'"), None)
        .expect("execute");
    let ExecOutcome::Completed(output) = outcome else { panic!("expected completed") };
    assert!(output.output.len() <= OUTPUT_CAP_BYTES + 256, "output length {} exceeds cap {}", output.output.len(), OUTPUT_CAP_BYTES);
    assert!(output.output.to_lowercase().contains("truncated"), "output marks truncation");
}

#[test]
fn child_env_scrubs_key_variables_and_secret_values() {
    let mut base = BTreeMap::new();
    base.insert("PATH".to_string(), "/usr/bin".to_string());
    base.insert("HOME".to_string(), "/home/tester".to_string());
    base.insert("RIG_API_KEY".to_string(), "sk-secret".to_string());
    base.insert("RIG_API_KEY_FILE".to_string(), "/tmp/key".to_string());
    base.insert("OTHER".to_string(), "value with sk-secret inside".to_string());
    let mut overrides = BTreeMap::new();
    overrides.insert("RIG_CHILD_MARK".to_string(), "1".to_string());
    overrides.insert("RIG_API_KEY".to_string(), "sk-secret".to_string());
    let env = child_env(&base, &overrides, Some("sk-secret"));
    assert_eq!(env.get("PATH").map(String::as_str), Some("/usr/bin"));
    assert_eq!(env.get("HOME").map(String::as_str), Some("/home/tester"));
    assert_eq!(env.get("RIG_CHILD_MARK").map(String::as_str), Some("1"));
    assert!(!env.contains_key("RIG_API_KEY"), "overrides cannot reintroduce the key variable");
    assert!(!env.contains_key("RIG_API_KEY_FILE"));
    assert!(!env.contains_key("OTHER"), "values holding the secret are dropped");
}

#[test]
fn child_env_ignores_empty_secret_and_scrubs_key_names_from_overrides() {
    let mut base = BTreeMap::new();
    base.insert("PATH".to_string(), "/usr/bin".to_string());
    base.insert("RIG_API_KEY".to_string(), "inherited-secret".to_string());
    base.insert("RIG_API_KEY_FILE".to_string(), "/tmp/key".to_string());
    base.insert("OTHER".to_string(), "plain value".to_string());
    let mut overrides = BTreeMap::new();
    overrides.insert("PATH".to_string(), "/custom/bin".to_string());
    overrides.insert("RIG_API_KEY_FILE".to_string(), "/clean/path".to_string());
    overrides.insert("RIG_EXTRA".to_string(), "extra".to_string());
    let env = child_env(&base, &overrides, Some(""));
    assert_eq!(env.get("PATH").map(String::as_str), Some("/custom/bin"));
    assert_eq!(env.get("OTHER").map(String::as_str), Some("plain value"));
    assert_eq!(env.get("RIG_EXTRA").map(String::as_str), Some("extra"));
    assert!(!env.contains_key("RIG_API_KEY"), "scrubbed key stays dropped with no secret constraint");
    assert!(!env.contains_key("RIG_API_KEY_FILE"), "clean override cannot reintroduce a scrubbed key");
    assert_eq!(child_env(&base, &overrides, None), env, "an empty secret is no secret");
}

#[test]
fn runs_command_with_configured_environment_and_scrubs_key_names() {
    let dir = temp_dir("config-env");
    let mut config = EnvConfig::for_cwd(&dir, &Limits::default());
    config.command_timeout_secs = 30;
    config.env.insert("RIG_TEST_VALUE".to_string(), "configured".to_string());
    config.env.insert("RIG_API_KEY".to_string(), "sk-should-not-pass".to_string());
    let outcome = LocalEnvironment::new(config)
        .execute(&action("printf '%s|%s' \"$RIG_TEST_VALUE\" \"${RIG_API_KEY:-missing}\""), None)
        .expect("execute");
    let ExecOutcome::Completed(output) = outcome else { panic!("expected completed") };
    let ObservationDetail::Bash { returncode, .. } = &output.detail else { panic!("bash detail") };
    assert_eq!(*returncode, 0);
    assert_eq!(output.output, "configured|missing");
    assert!(!output.output.contains("sk-should-not-pass"));
}

#[test]
fn output_cap_truncates_on_utf8_character_boundary() {
    let dir = temp_dir("utf8-cap");
    write_file(&dir.join("chars.txt"), &"é".repeat(20));
    let mut config = EnvConfig::for_cwd(&dir, &Limits::default());
    config.command_timeout_secs = 30;
    config.output_cap_bytes = 15;
    let outcome = LocalEnvironment::new(config).execute(&action("cat chars.txt"), None).expect("execute");
    let ExecOutcome::Completed(output) = outcome else { panic!("expected completed") };
    let ObservationDetail::Bash { returncode, .. } = &output.detail else { panic!("bash detail") };
    assert_eq!(*returncode, 0);
    assert!(output.output.starts_with(&"é".repeat(7)), "multibyte text is kept up to a boundary: {:?}", output.output);
    assert!(!output.output.starts_with(&"é".repeat(8)), "output fits within the 15-byte cap");
    assert!(!output.output.contains('\u{FFFD}'), "truncation does not corrupt a character");
    assert!(output.output.to_lowercase().contains("truncated"), "output marks truncation");
    assert!(output.output.len() <= 15 + 256, "output length {} exceeds cap", output.output.len());
}

#[test]
fn timeout_stays_armed_while_background_child_holds_pipes() {
    let dir = temp_dir("timeout-bg");
    let started = Instant::now();
    let outcome = env_with(&dir, 1)
        .execute(&action("sleep 30 & echo hi"), None)
        .expect("execute");
    assert!(started.elapsed() < Duration::from_secs(5), "timeout returns promptly even when a background child holds stdout/stderr open");
    let ExecOutcome::Completed(output) = outcome else { panic!("timeout must not submit") };
    let ObservationDetail::Bash { returncode, exception_info } = &output.detail else { panic!("bash detail") };
    assert_eq!(*returncode, -1);
    assert!(
        exception_info.to_lowercase().contains("timed out"),
        "exception_info: {exception_info}"
    );
}

#[test]
fn configured_secret_scrubs_overrides_containing_it() {
    let dir = temp_dir("configured-secret");
    let mut config = EnvConfig::for_cwd(&dir, &Limits::default());
    config.command_timeout_secs = 30;
    config.secret = Some("sk-configured-secret".to_string());
    config.env.insert("RIG_TEST_VALUE".to_string(), "configured".to_string());
    config.env.insert("RIG_LEAK".to_string(), "prefix sk-configured-secret suffix".to_string());
    config.env.insert("RIG_API_KEY".to_string(), "sk-configured-secret".to_string());
    let outcome = LocalEnvironment::new(config)
        .execute(
            &action("printf '%s|%s|%s' \"$RIG_TEST_VALUE\" \"${RIG_LEAK:-missing}\" \"${RIG_API_KEY:-missing}\""),
            None,
        )
        .expect("execute");
    let ExecOutcome::Completed(output) = outcome else { panic!("expected completed") };
    let ObservationDetail::Bash { returncode, .. } = &output.detail else { panic!("bash detail") };
    assert_eq!(*returncode, 0);
    assert_eq!(output.output, "configured|missing|missing");
}
