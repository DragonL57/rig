use std::path::{Path, PathBuf};

pub fn fixture_harness(root: &Path) -> PathBuf {
    let home = root.join("harness");
    write_fixture_file(
        &home.join("contract.md"),
        "---\nversion: 1\n---\n# Rig contract\n\nWork in {{RIG_HOME}}.\n\n## Git hygiene\n\nKeep changes local.\n",
    );
    write_fixture_file(
        &home.join("templates").join("task.md"),
        "---\nversion: 1\n---\n# Task {{task_id}}\n\nTask: {{task}}\nCwd: {{cwd}}\nHarness: {{rig_home}}\nRole: {{role}}\n",
    );
    write_fixture_file(
        &home.join("agents").join("implementer.md"),
        "---\nversion: 1\ndescription: Test implementer role\nmax_turns: 7\n---\nYou are the implementer. Playbooks live in {{RIG_HOME}}.\n",
    );
    write_fixture_file(
        &home.join("agents").join("plain.md"),
        "---\nversion: 1\ndescription: Plain role\n---\nYou are plain.\n",
    );
    write_fixture_file(
        &home.join("agents").join("model-pinned.md"),
        "---\nversion: 1\ndescription: Pinned role\nmodel: pinned-model\n---\nYou are pinned.\n",
    );
    write_fixture_file(
        &home.join("agents").join("delegator.md"),
        "---\nversion: 1\ndescription: Delegator role\nallowed_subagents: all\nmax_turns: 5\n---\nYou are the delegator.\n",
    );
    write_fixture_file(
        &home.join("skills").join("foo").join("SKILL.md"),
        "---\nversion: 1\n---\n# Foo skill\n",
    );
    write_fixture_file(
        &home.join("playbooks").join("workflow.md"),
        "---\nversion: 1\n---\n# Workflow\n",
    );
    write_fixture_file(
        &home.join("HARNESS.md"),
        "---\nversion: 1\n---\n# Harness work\n\n## Sensitive paths\n\n- `src/cli.rs`\n- `harness/agents/`\n\n## Settled\n",
    );
    home
}

fn write_fixture_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent dir");
    }
    std::fs::write(path, content).expect("write file");
}
