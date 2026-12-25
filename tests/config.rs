#[path = "support/fixture_harness.rs"]
mod fixture_harness;
#[path = "support/write_file.rs"]
mod write_file;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::collections::BTreeSet;

use fixture_harness::fixture_harness;
use rig::config::{Config, Overrides};
use write_file::write_file;
use rig::error::RigError;
use rig::harness::{self, AllowedSubagents};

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
        ("RIG_CONTEXT_WINDOW_TOKENS", "many"),
        ("RIG_COMPACT_RESERVE_TOKENS", "many"),
        ("RIG_COMPACT_KEEP_TOKENS", "many"),
        ("RIG_MAX_SUBAGENTS", "many"),
        ("RIG_SUBAGENT_DEPTH", "deep"),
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

#[test]
fn compaction_and_subagent_limits_default_and_override() {
    let cwd = temp_dir("limits-new");
    let env = base_env(&cwd);
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("default limits");
    assert_eq!(config.limits.context_window_tokens, 200_000);
    assert_eq!(config.limits.compact_reserve_tokens, 16_384);
    assert_eq!(config.limits.compact_keep_tokens, 20_000);
    assert_eq!(config.limits.compact_model, None);
    assert_eq!(config.limits.max_subagents, 8);
    assert_eq!(config.limits.subagent_depth, 2);

    let mut env = base_env(&cwd);
    env.insert("RIG_CONTEXT_WINDOW_TOKENS".to_string(), "120000".to_string());
    env.insert("RIG_COMPACT_RESERVE_TOKENS".to_string(), "8000".to_string());
    env.insert("RIG_COMPACT_KEEP_TOKENS".to_string(), "12000".to_string());
    env.insert("RIG_COMPACT_MODEL".to_string(), "  fast-model  ".to_string());
    env.insert("RIG_MAX_SUBAGENTS".to_string(), "32".to_string());
    env.insert("RIG_SUBAGENT_DEPTH".to_string(), "1".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("override limits");
    assert_eq!(config.limits.context_window_tokens, 120_000);
    assert_eq!(config.limits.compact_reserve_tokens, 8_000);
    assert_eq!(config.limits.compact_keep_tokens, 12_000);
    assert_eq!(config.limits.compact_model.as_deref(), Some("fast-model"));
    assert_eq!(config.limits.max_subagents, 32);
    assert_eq!(config.limits.subagent_depth, 1);

    env.insert("RIG_MAX_SUBAGENTS".to_string(), "1".to_string());
    env.insert("RIG_SUBAGENT_DEPTH".to_string(), "32".to_string());
    env.insert("RIG_COMPACT_MODEL".to_string(), "   ".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("boundary limits");
    assert_eq!(config.limits.max_subagents, 1);
    assert_eq!(config.limits.subagent_depth, 32);
    assert_eq!(config.limits.compact_model, None, "blank compact model is unset");
}

#[test]
fn zero_context_window_disables_compaction_and_skips_window_checks() {
    let cwd = temp_dir("window-zero");
    let mut env = base_env(&cwd);
    env.insert("RIG_CONTEXT_WINDOW_TOKENS".to_string(), "0".to_string());
    env.insert("RIG_COMPACT_RESERVE_TOKENS".to_string(), "500000".to_string());
    env.insert("RIG_COMPACT_KEEP_TOKENS".to_string(), "0".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("window 0 disables compaction");
    assert_eq!(config.limits.context_window_tokens, 0);
    assert_eq!(config.limits.compact_reserve_tokens, 500_000);
    assert_eq!(config.limits.compact_keep_tokens, 0);

    env.insert("RIG_MAX_SUBAGENTS".to_string(), "0".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(matches!(err, RigError::Config(_)), "config error: {err}");
    assert!(err.to_string().contains("RIG_MAX_SUBAGENTS"), "error names variable: {err}");

    env.insert("RIG_MAX_SUBAGENTS".to_string(), "8".to_string());
    env.insert("RIG_SUBAGENT_DEPTH".to_string(), "33".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(matches!(err, RigError::Config(_)), "config error: {err}");
    assert!(err.to_string().contains("RIG_SUBAGENT_DEPTH"), "error names variable: {err}");
}

#[test]
fn invalid_compaction_and_subagent_limits_name_the_variables() {
    let cwd = temp_dir("limits-invalid");

    let mut env = base_env(&cwd);
    env.insert("RIG_CONTEXT_WINDOW_TOKENS".to_string(), "30000".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(matches!(err, RigError::Config(_)), "config error: {err}");
    let text = err.to_string();
    assert!(text.contains("RIG_CONTEXT_WINDOW_TOKENS"), "error names window: {text}");
    assert!(text.contains("RIG_COMPACT_RESERVE_TOKENS"), "error names reserve: {text}");
    assert!(text.contains("RIG_COMPACT_KEEP_TOKENS"), "error names keep: {text}");

    env.insert("RIG_CONTEXT_WINDOW_TOKENS".to_string(), "36384".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(err.to_string().contains("RIG_CONTEXT_WINDOW_TOKENS"), "equal boundary rejected: {err}");

    env.insert("RIG_CONTEXT_WINDOW_TOKENS".to_string(), "100000".to_string());
    env.insert("RIG_COMPACT_RESERVE_TOKENS".to_string(), "1000".to_string());
    env.insert("RIG_COMPACT_KEEP_TOKENS".to_string(), "0".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
    assert!(matches!(err, RigError::Config(_)), "config error: {err}");
    let text = err.to_string();
    assert!(text.contains("RIG_COMPACT_KEEP_TOKENS"), "error names keep: {text}");

    let cases = [
        ("RIG_MAX_SUBAGENTS", "0"),
        ("RIG_MAX_SUBAGENTS", "33"),
        ("RIG_SUBAGENT_DEPTH", "0"),
        ("RIG_SUBAGENT_DEPTH", "33"),
    ];
    for (name, value) in cases {
        let mut env = base_env(&cwd);
        env.insert(name.to_string(), value.to_string());
        let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err();
        assert!(matches!(err, RigError::Config(_)), "config error for {name}={value}: {err}");
        assert!(
            err.to_string().contains(name),
            "{name}={value} error must name the variable: {err}"
        );
    }
}

fn write_role(home: &Path, name: &str, content: &str) -> PathBuf {
    let path = home.join("agents").join(format!("{name}.md"));
    write_file(&path, content);
    path
}

#[test]
fn fixture_roles_track_max_turns_explicit_and_allowed_subagents() {
    let cwd = temp_dir("roles-fixture");
    let home = fixture_harness(&cwd);

    let implementer = harness::load_role(&home, "implementer").expect("load implementer");
    assert_eq!(implementer.max_turns, 7);
    assert!(implementer.max_turns_explicit);
    assert_eq!(implementer.allowed_subagents, AllowedSubagents::None);

    let plain = harness::load_role(&home, "plain").expect("load plain");
    assert_eq!(plain.max_turns, 20, "omitted max_turns defaults to 20");
    assert!(!plain.max_turns_explicit);
    assert_eq!(plain.allowed_subagents, AllowedSubagents::None);

    let pinned = harness::load_role(&home, "model-pinned").expect("load model-pinned");
    assert_eq!(pinned.model.as_deref(), Some("pinned-model"));
    assert_eq!(pinned.max_turns, 20);
    assert!(!pinned.max_turns_explicit);
    assert_eq!(pinned.allowed_subagents, AllowedSubagents::None);

    let delegator = harness::load_role(&home, "delegator").expect("load delegator");
    assert_eq!(delegator.max_turns, 5);
    assert!(delegator.max_turns_explicit);
    assert_eq!(delegator.allowed_subagents, AllowedSubagents::All);
}

#[test]
fn role_allowed_subagents_parses_variants_and_rejects_bad_values_naming_path() {
    let cwd = temp_dir("roles-allowed");
    let home = fixture_harness(&cwd);

    let variants: Vec<(&str, &str, AllowedSubagents)> = vec![
        ("explicit-none", "allowed_subagents: none", AllowedSubagents::None),
        ("all-role", "allowed_subagents: all", AllowedSubagents::All),
        ("star-role", "allowed_subagents: *", AllowedSubagents::All),
        (
            "list-role",
            "allowed_subagents: implementer, plain, implementer",
            AllowedSubagents::List(BTreeSet::from(["implementer".to_string(), "plain".to_string()])),
        ),
    ];
    for (name, line, expected) in variants {
        write_role(
            &home,
            name,
            &format!("---\nversion: 1\ndescription: Allowed role\n{line}\n---\nBody.\n"),
        );
        let spec = harness::load_role(&home, name).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(spec.allowed_subagents, expected, "{name} allowed_subagents");
        assert!(!spec.max_turns_explicit, "{name} omits max_turns");
        assert_eq!(spec.max_turns, 20);
    }

    let cases = [
        ("mixed-all", "allowed_subagents: all,implementer"),
        ("mixed-none", "allowed_subagents: none,plain"),
        ("empty-quoted", "allowed_subagents: \"\""),
        ("bad-name", "allowed_subagents: Bad"),
        ("trailing-comma", "allowed_subagents: plain,"),
        ("empty-token", "allowed_subagents: plain,,implementer"),
        ("escape", "allowed_subagents: ../escape"),
    ];
    for (name, line) in cases {
        let path = write_role(
            &home,
            name,
            &format!("---\nversion: 1\ndescription: Bad allowed role\n{line}\n---\nBody.\n"),
        );
        let err = harness::load_role(&home, name).expect_err("invalid allowed_subagents must fail");
        assert!(matches!(err, RigError::Role(_)), "{name}: role error, got {err:?}");
        let text = err.to_string();
        assert!(
            text.contains(&path.display().to_string()),
            "{name}: error names the role path: {text}"
        );
        assert!(
            text.contains("allowed_subagents"),
            "{name}: error names allowed_subagents: {text}"
        );
    }
}


#[test]
fn reasoning_effort_and_cache_price_env_rules() {
    let cwd = temp_dir("reasoning-cache");
    let mut env = base_env(&cwd);
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("defaults");
    assert_eq!(config.limits.reasoning_effort, None);
    assert_eq!(config.limits.cache_read_cost_per_mtok, None);

    env.insert("RIG_REASONING_EFFORT".to_string(), " MAX ".to_string());
    env.insert("RIG_CACHE_READ_COST_PER_MTOK".to_string(), "0.003".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("valid values");
    assert_eq!(config.limits.reasoning_effort.as_deref(), Some("max"));
    assert_eq!(config.limits.cache_read_cost_per_mtok, Some(0.003));

    env.insert("RIG_REASONING_EFFORT".to_string(), "   ".to_string());
    env.remove("RIG_CACHE_READ_COST_PER_MTOK");
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("blank is unset");
    assert_eq!(config.limits.reasoning_effort, None);

    for valid in ["off", "low", "medium", "high", "xhigh", "max", " MAX "] {
        env.insert("RIG_REASONING_EFFORT".to_string(), valid.to_string());
        let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("valid effort");
        let expected = valid.trim().to_ascii_lowercase();
        assert_eq!(config.limits.reasoning_effort.as_deref(), Some(expected.as_str()));
    }

    env.insert("RIG_REASONING_EFFORT".to_string(), "turbo".to_string());
    let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err().to_string();
    assert!(err.contains("RIG_REASONING_EFFORT"), "error: {err}");
    assert!(
        err.contains("must be one of off, low, medium, high, xhigh, max"),
        "error lists allowed values: {err}"
    );

    env.insert("RIG_REASONING_EFFORT".to_string(), "off".to_string());
    for blank in ["", "   "] {
        env.insert("RIG_CACHE_READ_COST_PER_MTOK".to_string(), blank.to_string());
        let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("blank cache price is unset");
        assert_eq!(config.limits.cache_read_cost_per_mtok, None);
    }
    env.insert("RIG_CACHE_READ_COST_PER_MTOK".to_string(), " 0.003 ".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("trimmed cache price");
        assert_eq!(config.limits.cache_read_cost_per_mtok, Some(0.003));
    for bad in ["-1", "nope", "NaN", "inf", "-inf"] {
        env.insert("RIG_CACHE_READ_COST_PER_MTOK".to_string(), bad.to_string());
        let err = Config::from_map(&env, &Overrides::default(), &cwd).unwrap_err().to_string();
        assert!(err.contains("RIG_CACHE_READ_COST_PER_MTOK"), "error: {err}");
    }
}

#[test]
fn cost_limit_does_not_require_cache_read_price() {
    let cwd = temp_dir("cost-limit-no-cache-price");
    let mut env = base_env(&cwd);
    env.insert("RIG_INPUT_COST_PER_MTOK".to_string(), "1".to_string());
    env.insert("RIG_OUTPUT_COST_PER_MTOK".to_string(), "2".to_string());
    env.insert("RIG_COST_LIMIT".to_string(), "5".to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("cost limit config loads");
    assert_eq!(config.limits.cost_limit_usd, Some(5.0));
    assert_eq!(config.limits.cache_read_cost_per_mtok, None);
}
