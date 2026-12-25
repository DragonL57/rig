#[path = "support/asset_checks.rs"]
mod asset_checks;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use asset_checks::assert_asset_markdown;

const CONTRACT_TOKENS: &[&str] = &["{{RIG_HOME}}"];
const TEMPLATE_TOKENS: &[&str] = &["{{task}}", "{{task_id}}", "{{cwd}}", "{{rig_home}}", "{{role}}"];

fn temp_harness(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-assets-contract-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("templates")).expect("create temp harness dir");
    dir
}

fn write_without_version(path: &Path, source: &Path) {
    let text = std::fs::read_to_string(source).expect("read source asset");
    let stripped: Vec<&str> = text
        .lines()
        .map(|line| if line.trim() == "version: 1" { "" } else { line })
        .collect();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent dir");
    }
    std::fs::write(path, format!("{}\n", stripped.join("\n"))).expect("write stripped asset");
}

fn write_version_two(path: &Path) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent dir");
    }
    std::fs::write(path, "---\nversion: 2\n---\n# Future asset\n").expect("write version 2 asset");
}

#[test]
fn harness_assets_carry_version_and_only_their_tokens() {
    let home = rig::harness::default_home();
    let contract_path = home.join("contract.md");
    let harness_path = home.join("HARNESS.md");
    let task_path = home.join("templates").join("task.md");

    assert!(contract_path.is_file(), "missing contract at {}", contract_path.display());
    assert!(harness_path.is_file(), "missing harness notes at {}", harness_path.display());
    assert!(task_path.is_file(), "missing task template at {}", task_path.display());

    assert_asset_markdown(&contract_path, CONTRACT_TOKENS);
    assert_asset_markdown(&harness_path, &[]);
    assert_asset_markdown(&task_path, TEMPLATE_TOKENS);

    let resolved = rig::harness::contract(&home).expect("contract renders");
    let home_text = home.display().to_string();
    assert!(resolved.contains(&home_text), "resolved contract names the harness home: {home_text}");
    assert!(!resolved.contains("{{RIG_HOME}}"), "resolved contract leaves no template token");
    assert!(!resolved.contains("{{"), "resolved contract leaves no template braces");

    let template = assert_asset_markdown(&task_path, TEMPLATE_TOKENS);
    let mut vars = BTreeMap::new();
    vars.insert("task".to_string(), "Do the sample task.".to_string());
    vars.insert("task_id".to_string(), "TASK-42".to_string());
    vars.insert("cwd".to_string(), "/tmp/sample-project".to_string());
    vars.insert("rig_home".to_string(), home_text.clone());
    vars.insert("role".to_string(), "spec-reviewer".to_string());
    let rendered = rig::render::render(&template, &vars).expect("task template renders");
    assert!(!rendered.contains("{{"), "rendered task prompt leaves no template token");
    assert!(rendered.contains("TASK-42"));
    assert!(rendered.contains("Do the sample task."));
    assert!(rendered.contains("/tmp/sample-project"));
    assert!(rendered.contains(&home_text));
    assert!(rendered.contains("spec-reviewer"));

    let body = rig::harness::task_template(&home).expect("task template body");
    assert!(!body.starts_with("---"), "front matter is stripped");
    assert!(!body.contains("version: 1"), "front matter is stripped");
    assert!(body.starts_with("# Task {{task_id}}"), "body starts with template content: {body:?}");
}

#[test]
fn contract_and_template_reject_missing_version_and_name_the_path() {
    let home = rig::harness::default_home();
    let temp = temp_harness("missing-version");
    write_without_version(&temp.join("contract.md"), &home.join("contract.md"));
    write_without_version(&temp.join("templates").join("task.md"), &home.join("templates").join("task.md"));
    let temp_text = temp.display().to_string();

    let contract_err = rig::harness::contract(&temp).expect_err("contract without version must fail");
    let contract_message = contract_err.to_string();
    assert!(contract_message.contains(&temp_text), "contract error names temp path: {contract_message}");
    assert!(contract_message.contains("missing version"), "contract error names missing version: {contract_message}");

    let template_err = rig::harness::task_template(&temp).expect_err("template without version must fail");
    let template_message = template_err.to_string();
    assert!(template_message.contains(&temp_text), "template error names temp path: {template_message}");
    assert!(template_message.contains("missing version"), "template error names missing version: {template_message}");

    let _ = std::fs::remove_dir_all(&temp);
}

#[test]
fn contract_and_template_reject_version_two() {
    let temp = temp_harness("version-two");
    write_version_two(&temp.join("contract.md"));
    write_version_two(&temp.join("templates").join("task.md"));
    let temp_text = temp.display().to_string();

    let contract_err = rig::harness::contract(&temp).expect_err("version 2 contract must fail");
    let contract_message = contract_err.to_string();
    assert!(contract_message.contains(&temp_text), "contract error names temp path: {contract_message}");
    assert!(contract_message.contains("unsupported version 2"), "contract error names the version: {contract_message}");

    let template_err = rig::harness::task_template(&temp).expect_err("version 2 template must fail");
    let template_message = template_err.to_string();
    assert!(template_message.contains(&temp_text), "template error names temp path: {template_message}");
    assert!(template_message.contains("unsupported version 2"), "template error names the version: {template_message}");

    let _ = std::fs::remove_dir_all(&temp);
}

#[test]
fn contract_carries_load_bearing_mechanics() {
    let home = rig::harness::default_home();
    let contract = std::fs::read_to_string(home.join("contract.md")).expect("read contract");
    for needle in [
        "COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT",
        "/bin/sh -c",
        "project working directory",
        "three consecutive format errors",
        "RepeatedFormatError",
        "`rig mark <phase> --task TASK-N [--status ok|fail] [--note \"...\"] [--skip a,b]`",
        "`rig next --task TASK-N [--json]`",
        "`rig graph --task TASK-N [--json]`",
        "`rig check-plan TASK-N`",
        "`rig ledger check`",
        "a `Fan-out:` line in the task file",
        "The API key is redacted in observations, offloaded output, trajectory content, stored errors, and the model config block",
        "Change only what the task requires",
        "Do not leave dead code",
        "Do not swallow errors",
        "Do not collapse \"cannot determine\"",
        "Use the existing dependency or the standard library first",
        "Do not rebuild what the framework provides",
        "`Agent`, `get_subagent_result`, and `steer_subagent`",
        "`RIG_CONTEXT_WINDOW_TOKENS`",
        "`RIG_COMPACT_MODEL`",
        "`RIG_MAX_SUBAGENTS`",
        "`RIG_SUBAGENT_DEPTH`",
        "Background subagent results:",
        "compaction failed:",
        "rig-1.1",
        "subagents/<agent-id>/trajectory.json",
        "allowed_subagents",
        "shared checkout",
    ] {
        assert!(contract.contains(needle), "contract must carry {needle:?}");
    }
}
