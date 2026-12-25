use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rig::config::{Config, Overrides};
use rig::harness;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-harness-home-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn make_dir(path: &Path) {
    std::fs::create_dir_all(path).expect("create dir");
}

#[test]
fn explicit_rig_home_wins_over_every_candidate() {
    let root = temp_dir("explicit");
    let explicit = root.join("explicit-harness");
    let installed = root.join("prefix").join("share").join("rig").join("harness");
    let exe_dir = root.join("prefix").join("bin");
    make_dir(&explicit);
    make_dir(&installed);
    make_dir(&exe_dir);
    let resolved = harness::resolve_home_with(
        Some(explicit.to_str().unwrap()),
        Some(root.join("xdg").to_str().unwrap()),
        Some(root.to_str().unwrap()),
        &exe_dir,
    )
    .expect("explicit home resolves");
    assert_eq!(resolved, explicit);
}

#[test]
fn installed_layout_resolves_share_rig_harness_next_to_the_binary() {
    let root = temp_dir("installed");
    let prefix = root.join("prefix");
    let exe_dir = prefix.join("bin");
    let installed = prefix.join("share").join("rig").join("harness");
    make_dir(&exe_dir);
    make_dir(&installed);
    let resolved = harness::resolve_home_with(
        None,
        Some(root.join("xdg").to_str().unwrap()),
        Some(root.to_str().unwrap()),
        &exe_dir,
    )
    .expect("installed home resolves");
    assert_eq!(resolved, installed);
}

#[test]
fn repo_layout_resolves_harness_above_target_profile() {
    let root = temp_dir("repo");
    let exe_dir = root.join("target").join("debug");
    let repo_harness = root.join("harness");
    make_dir(&exe_dir);
    make_dir(&repo_harness);
    let resolved = harness::resolve_home_with(
        None,
        Some(root.join("xdg").to_str().unwrap()),
        Some(root.to_str().unwrap()),
        &exe_dir,
    )
    .expect("repo home resolves");
    assert_eq!(resolved, repo_harness);
}

#[test]
fn xdg_data_home_resolves_when_no_binary_relative_home_exists() {
    let root = temp_dir("xdg");
    let exe_dir = root.join("bin");
    let xdg = root.join("xdg-data");
    let xdg_home = xdg.join("rig").join("harness");
    make_dir(&exe_dir);
    make_dir(&xdg_home);
    let resolved = harness::resolve_home_with(
        None,
        Some(xdg.to_str().unwrap()),
        Some(root.to_str().unwrap()),
        &exe_dir,
    )
    .expect("xdg home resolves");
    assert_eq!(resolved, xdg_home);
}

#[test]
fn home_local_share_resolves_when_xdg_data_home_is_unset() {
    let root = temp_dir("home-share");
    let exe_dir = root.join("bin");
    let home = root.join("home");
    let home_share = home.join(".local").join("share").join("rig").join("harness");
    make_dir(&exe_dir);
    make_dir(&home_share);
    let resolved = harness::resolve_home_with(None, None, Some(home.to_str().unwrap()), &exe_dir)
        .expect("home share resolves");
    assert_eq!(resolved, home_share);
}

#[test]
fn fallback_is_the_compile_time_repo_harness() {
    let root = temp_dir("fallback");
    let exe_dir = root.join("bin");
    make_dir(&exe_dir);
    let resolved = harness::resolve_home_with(
        None,
        Some(root.join("xdg").to_str().unwrap()),
        Some(root.to_str().unwrap()),
        &exe_dir,
    )
    .expect("fallback resolves");
    assert_eq!(resolved, harness::default_home());
}

#[test]
fn missing_explicit_rig_home_errors_naming_variable_and_path() {
    let root = temp_dir("missing-explicit");
    let missing = root.join("missing-harness");
    let exe_dir = root.join("bin");
    make_dir(&exe_dir);
    let err = harness::resolve_home_with(
        Some(missing.to_str().unwrap()),
        Some(root.join("xdg").to_str().unwrap()),
        Some(root.to_str().unwrap()),
        &exe_dir,
    )
    .expect_err("missing explicit home fails");
    let text = err.to_string();
    assert!(text.contains("RIG_HOME"), "error names RIG_HOME: {text}");
    assert!(text.contains(&missing.display().to_string()), "error names the path: {text}");
}

#[test]
fn installed_layout_wins_over_repo_layout() {
    let root = temp_dir("installed-precedence");
    let exe_dir = root.join("prefix").join("bin");
    let installed = root.join("prefix").join("share").join("rig").join("harness");
    let repo_harness = root.join("harness");
    make_dir(&exe_dir);
    make_dir(&installed);
    make_dir(&repo_harness);
    let resolved = harness::resolve_home_with(
        None,
        Some(root.join("xdg").to_str().unwrap()),
        Some(root.join("home").to_str().unwrap()),
        &exe_dir,
    )
    .expect("installed home resolves");
    assert_eq!(resolved, installed);
}

#[test]
fn xdg_data_home_wins_over_home_share() {
    let root = temp_dir("xdg-precedence");
    let exe_dir = root.join("bin");
    let xdg = root.join("xdg-data");
    let xdg_home = xdg.join("rig").join("harness");
    let home = root.join("home");
    let home_share = home.join(".local").join("share").join("rig").join("harness");
    make_dir(&exe_dir);
    make_dir(&xdg_home);
    make_dir(&home_share);
    let resolved = harness::resolve_home_with(
        None,
        Some(xdg.to_str().unwrap()),
        Some(home.to_str().unwrap()),
        &exe_dir,
    )
    .expect("xdg home resolves");
    assert_eq!(resolved, xdg_home);
}

#[test]
fn config_from_map_uses_map_xdg_and_home_values() {
    let root = temp_dir("config-map");
    let xdg = root.join("xdg");
    let xdg_home = xdg.join("rig").join("harness");
    make_dir(&xdg_home);
    let cwd = root.join("cwd");
    make_dir(&cwd);

    let mut env = BTreeMap::new();
    env.insert("RIG_MODEL".to_string(), "test-model".to_string());
    env.insert("RIG_API_BASE".to_string(), "https://example.test/v1".to_string());
    env.insert("RIG_API_KEY".to_string(), "test-api-key".to_string());
    env.insert("XDG_DATA_HOME".to_string(), xdg.display().to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("config from map");
    assert_eq!(config.harness_home, xdg_home);

    let home = root.join("home");
    let home_share = home.join(".local").join("share").join("rig").join("harness");
    make_dir(&home_share);
    let mut env = BTreeMap::new();
    env.insert("RIG_MODEL".to_string(), "test-model".to_string());
    env.insert("RIG_API_BASE".to_string(), "https://example.test/v1".to_string());
    env.insert("RIG_API_KEY".to_string(), "test-api-key".to_string());
    env.insert("HOME".to_string(), home.display().to_string());
    let config = Config::from_map(&env, &Overrides::default(), &cwd).expect("config from map");
    assert_eq!(config.harness_home, home_share);
}
