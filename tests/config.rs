#[path = "support/fixture_harness.rs"]
mod fixture_harness;
#[path = "support/write_file.rs"]
mod write_file;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fixture_harness::fixture_harness;
use rig::config::{Config, Overrides};
use write_file::write_file;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-config-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn base_env(cwd: &Path) -> BTreeMap<String, String> {
    let home = fixture_harness(cwd);
    let mut env = BTreeMap::new();
    env.insert("RIG_MODEL".to_string(), "test-model".to_string());
    env.insert("RIG_API_BASE".to_string(), "https://api.example.test/v1".to_string());
    env.insert("RIG_API_KEY".to_string(), "sk-test-key".to_string());
    env.insert("RIG_HOME".to_string(), home.display().to_string());
    env
}

#[test]
fn missing_required_variables_name_the_variable() {
    let cwd = temp_dir("required");
    let mut env = base_env(&cwd);

    env.remove("RIG_MODEL");
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(err.to_string().contains("RIG_MODEL"), "error: {err}");

    env.insert("RIG_MODEL".to_string(), "test-model".to_string());
    env.remove("RIG_API_BASE");
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(err.to_string().contains("RIG_API_BASE"), "error: {err}");

    env.insert("RIG_API_BASE".to_string(), "https://api.example.test/v1".to_string());
    env.remove("RIG_API_KEY");
    env.remove("RIG_API_KEY_FILE");
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("RIG_API_KEY"), "error names RIG_API_KEY: {text}");
    assert!(text.contains("RIG_API_KEY_FILE"), "error names RIG_API_KEY_FILE: {text}");
}

#[test]
fn api_base_rejects_other_schemes_and_strips_trailing_slash() {
    let cwd = temp_dir("api-base");
    let mut env = base_env(&cwd);
    env.insert("RIG_API_BASE".to_string(), "ftp://api.example.test/v1".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(err.to_string().contains("RIG_API_BASE"), "error: {err}");

    env.insert("RIG_API_BASE".to_string(), "https://api.example.test/v1/".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("http base accepted");
    assert_eq!(config.api_base, "https://api.example.test/v1");
}

#[test]
fn api_key_file_loads_trims_and_errors_name_the_path() {
    let cwd = temp_dir("key-file");
    let mut env = base_env(&cwd);
    env.remove("RIG_API_KEY");

    let key_path = cwd.join("key.txt");
    write_file(&key_path, "  sk-from-file \n");
    env.insert("RIG_API_KEY_FILE".to_string(), key_path.display().to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("key file loads");
    assert_eq!(config.api_key, "sk-from-file");

    let empty_path = cwd.join("empty-key.txt");
    write_file(&empty_path, " \n");
    env.insert("RIG_API_KEY_FILE".to_string(), empty_path.display().to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(
        err.to_string().contains(&empty_path.display().to_string()),
        "empty file error names the file: {err}"
    );

    let missing_path = cwd.join("missing-key.txt");
    env.insert("RIG_API_KEY_FILE".to_string(), missing_path.display().to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(
        err.to_string().contains(&missing_path.display().to_string()),
        "missing file error names the path: {err}"
    );
}

#[test]
fn api_key_file_override_wins_over_env_key_and_file() {
    let cwd = temp_dir("key-override");
    let env_key_file = cwd.join("env-key.txt");
    write_file(&env_key_file, "sk-from-env-file");
    let override_key_file = cwd.join("override-key.txt");
    write_file(&override_key_file, "sk-from-override");

    let mut env = base_env(&cwd);
    env.insert("RIG_API_KEY_FILE".to_string(), env_key_file.display().to_string());

    let overrides = Overrides {
        api_key_file: Some(override_key_file),
        ..Overrides::default()
    };
    let config = Config::from_map(&env, &overrides, &cwd).expect("override key file wins");
    assert_eq!(config.api_key, "sk-from-override");

    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("env precedence");
    assert_eq!(config.api_key, "sk-test-key", "RIG_API_KEY wins over RIG_API_KEY_FILE");
}

#[test]
fn defaults_and_override_precedence() {
    let cwd = temp_dir("defaults");
    let env = base_env(&cwd);
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("default config");
    let limits = &config.limits;
    assert_eq!(limits.max_steps, 100);
    assert_eq!(limits.time_limit_secs, 3600);
    assert_eq!(limits.command_timeout_secs, 120);
    assert_eq!(limits.request_timeout_secs, 120);
    assert_eq!(limits.max_output_tokens, 4096);
    assert_eq!(limits.max_response_bytes, 4_194_304);
    assert_eq!(limits.retries, 3);
    assert_eq!(limits.retry_base_ms, 1000);
    assert_eq!(limits.keep_runs, 20);
    assert_eq!(limits.cost_limit_usd, None);

    let mut env = base_env(&cwd);
    env.insert("RIG_MAX_STEPS".to_string(), "7".to_string());
    env.insert("RIG_TIME_LIMIT_SECS".to_string(), "99".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("env limits");
    assert_eq!(config.limits.max_steps, 7);
    assert_eq!(config.limits.time_limit_secs, 99);

    let overrides = Overrides {
        max_steps: Some(5),
        time_limit_secs: Some(42),
        ..Overrides::default()
    };
    let config = Config::from_map(&env, &overrides, &cwd).expect("override limits");
    assert_eq!(config.limits.max_steps, 5);
    assert_eq!(config.limits.time_limit_secs, 42);

    env.insert("RIG_TIME_LIMIT_SECS".to_string(), "0".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("zero wall limit disables the check");
    assert_eq!(config.limits.time_limit_secs, 0);
}

#[test]
fn non_numeric_env_values_name_the_variable() {
    let cases = [
        ("RIG_MAX_STEPS", "many"),
        ("RIG_TIME_LIMIT_SECS", "often"),
        ("RIG_COMMAND_TIMEOUT_SECS", "long"),
        ("RIG_REQUEST_TIMEOUT_SECS", "long"),
        ("RIG_MAX_OUTPUT_TOKENS", "many"),
        ("RIG_MAX_RESPONSE_BYTES", "huge"),
        ("RIG_RETRIES", "few"),
        ("RIG_RETRY_BASE_MS", "fast"),
        ("RIG_KEEP_RUNS", "many"),
        ("RIG_INPUT_COST_PER_MTOK", "cheap"),
        ("RIG_OUTPUT_COST_PER_MTOK", "cheap"),
        ("RIG_COST_LIMIT", "none"),
    ];
    for (name, value) in cases {
        let cwd = temp_dir(&format!("nonnumeric-{name}"));
        let mut env = base_env(&cwd);
        env.insert(name.to_string(), value.to_string());
        let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
        assert!(
            err.to_string().contains(name),
            "{name} error must name the variable: {err}"
        );
    }
}

#[test]
fn cost_limit_requires_prices_and_parses_with_prices() {
    let cwd = temp_dir("cost");
    let mut env = base_env(&cwd);
    env.insert("RIG_COST_LIMIT".to_string(), "2.5".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(
        err.to_string().contains("RIG_INPUT_COST_PER_MTOK"),
        "names the missing input price: {err}"
    );

    env.insert("RIG_INPUT_COST_PER_MTOK".to_string(), "1.25".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(
        err.to_string().contains("RIG_OUTPUT_COST_PER_MTOK"),
        "names the missing output price: {err}"
    );

    env.insert("RIG_OUTPUT_COST_PER_MTOK".to_string(), "3.5".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("cost config loads");
    assert_eq!(config.limits.cost_limit_usd, Some(2.5));
    assert_eq!(config.limits.input_cost_per_mtok, Some(1.25));
    assert_eq!(config.limits.output_cost_per_mtok, Some(3.5));

    env.insert("RIG_COST_LIMIT".to_string(), "0".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(err.to_string().contains("RIG_COST_LIMIT"), "zero limit rejected: {err}");
}

#[test]
fn harness_home_must_be_a_directory_and_debug_redacts_key() {
    let cwd = temp_dir("harness-home");
    let home = fixture_harness(&cwd);
    let mut env = base_env(&cwd);

    let missing = cwd.join("missing-harness");
    env.insert("RIG_HOME".to_string(), missing.display().to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("RIG_HOME"), "error names RIG_HOME: {text}");
    assert!(text.contains(&missing.display().to_string()), "error names the path: {text}");

    let not_a_dir = cwd.join("harness-file");
    write_file(&not_a_dir, "not a directory");
    env.insert("RIG_HOME".to_string(), not_a_dir.display().to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("RIG_HOME"), "error names RIG_HOME: {text}");
    assert!(text.contains(&not_a_dir.display().to_string()), "error names the path: {text}");

    env.insert("RIG_HOME".to_string(), home.display().to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("fixture harness home resolves");
    assert_eq!(config.harness_home, home);

    let debug = format!("{config:?}");
    assert!(debug.contains("<redacted>"), "Debug marks the key as redacted: {debug}");
    assert!(!debug.contains("sk-test-key"), "Debug must not print the key: {debug}");
}
