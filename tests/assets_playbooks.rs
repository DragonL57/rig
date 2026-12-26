#[path = "support/asset_checks.rs"]
mod asset_checks;
#[path = "support/write_file.rs"]
mod write_file;

use std::collections::{BTreeMap, BTreeSet};
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;

use rig::harness::default_home;

const EXPECTED: &[&str] = &[
    "architecture.md",
    "debugging.md",
    "design.md",
    "docs.md",
    "loop.md",
    "observations.md",
    "parallel.md",
    "performance.md",
    "product.md",
    "prune.md",
    "review.md",
    "reviewing.md",
    "security.md",
    "testing.md",
    "ui.md",
    "workflow.md",
    "workspaces.md",
    "writing.md",
];

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-assets-playbooks-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn playbooks_dir() -> PathBuf {
    default_home().join("playbooks")
}

#[test]
fn playbooks_directory_holds_exactly_the_expected_eighteen_files() {
    let dir = playbooks_dir();
    assert!(dir.is_dir(), "missing playbooks directory {}", dir.display());
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("read {}: {error}", dir.display()))
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    let expected: Vec<String> = EXPECTED.iter().map(|name| (*name).to_string()).collect();
    assert_eq!(
        names, expected,
        "playbooks directory must hold exactly the expected 18 files, with no missing or extra entry"
    );
}

#[test]
fn every_playbook_passes_asset_check_and_has_a_unique_non_empty_body() {
    let dir = playbooks_dir();
    let mut texts = BTreeMap::new();
    let mut bodies = BTreeSet::new();
    for name in EXPECTED {
        let path = dir.join(name);
        let text = asset_checks::assert_asset_markdown(&path, &["{{RIG_HOME}}"]);
        let (fields, body) = rig::harness::parse_front_matter(&text)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_eq!(
            fields.get("version").map(String::as_str),
            Some("1"),
            "{}: parsed front matter must carry version 1",
            path.display()
        );
        assert!(
            !body.trim().is_empty(),
            "{}: body beyond the front matter must not be empty",
            path.display()
        );
        assert!(
            bodies.insert(body),
            "{}: body duplicates another playbook",
            path.display()
        );
        texts.insert(*name, text);
    }
    assert_eq!(bodies.len(), EXPECTED.len(), "each of the 18 playbooks needs unique body content");

    let workflow = texts.get("workflow.md").expect("workflow.md checked");
    assert!(workflow.contains("rig mark"), "workflow.md must use the native rig mark command");
    assert!(workflow.contains("rig role"), "workflow.md must use the native rig role command");

    let observations = texts.get("observations.md").expect("observations.md checked");
    assert!(observations.contains("rig observe"), "observations.md must use the native rig observe command");
    assert!(observations.contains("version = 1"), "observations.md must state the observation header version");
    assert!(observations.contains("observations/local"), "observations.md must name the local store");
    assert!(observations.contains("observations/archive/"), "observations.md must name the tracked archive");
    assert!(
        observations.contains("observations/local/archive/"),
        "observations.md must name the local archive"
    );

    let review = texts.get("review.md").expect("review.md checked");
    assert!(review.contains("rig role"), "review.md must launch reviewers with rig role");

    let workspaces = texts.get("workspaces.md").expect("workspaces.md checked");
    assert!(workspaces.contains("git worktree"), "workspaces.md must describe plain git worktrees");

    let prune = texts.get("prune.md").expect("prune.md checked");
    assert!(!prune.contains("state.py"), "prune.md must not reference the pi-only state tool");

    let parallel = texts.get("parallel.md").expect("parallel.md checked");
    assert!(parallel.contains("Agent"), "parallel.md must name the native Agent tool");
    assert!(parallel.contains("RIG_MAX_SUBAGENTS"), "parallel.md must name the subagent cap");
    assert!(!parallel.contains("one bash tool"), "parallel.md must not claim one bash tool");
    assert!(!parallel.contains("no queued launcher"), "parallel.md must not claim there is no queue");
    for (name, text) in &texts {
        assert!(
            !text.contains("one bash tool"),
            "{name}: must not claim the agent has one bash tool"
        );
        assert!(
            !text.contains("Parallel recon roles are out of scope"),
            "{name}: must not claim parallel recon roles are out of scope"
        );
    }
}

#[test]
fn asset_markdown_check_catches_missing_version_and_forbidden_tokens() {
    let dir = temp_dir("failures");
    let missing_version = dir.join("missing-version.md");
    write_file::write_file(&missing_version, "---\ntitle: no version\n---\n\n# Heading\n\nBody.\n");
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        asset_checks::assert_asset_markdown(&missing_version, &["{{RIG_HOME}}"])
    }));
    assert!(result.is_err(), "a playbook missing version: 1 must panic the shared check");

    let forbidden = dir.join("forbidden-token.md");
    write_file::write_file(
        &forbidden,
        "---\nversion: 1\n---\n\n# Heading\n\nUses {{AGENT_STATE}}/pi/AGENTS.md.\n",
    );
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        asset_checks::assert_asset_markdown(&forbidden, &["{{RIG_HOME}}"])
    }));
    assert!(result.is_err(), "a playbook containing a pi-only token must panic the shared check");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn adapted_playbooks_carry_native_command_shapes() {
    let dir = playbooks_dir();
    for (name, needle) in [
        ("parallel.md", "rig role"),
        ("debugging.md", "rig role"),
        ("loop.md", ".rig/loops/"),
        ("observations.md", "rig observe"),
        ("workflow.md", "rig mark"),
        ("workflow.md", "rig check-plan"),
    ] {
        let path = dir.join(name);
        let text = asset_checks::assert_asset_markdown(&path, &["{{RIG_HOME}}"]);
        assert!(
            text.contains(needle),
            "{}: must name the native command shape {needle:?}",
            path.display()
        );
    }
}

#[test]
fn routed_playbooks_keep_native_six_stage_links() {
    let dir = playbooks_dir();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("read {}: {error}", dir.display()))
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    let expected: Vec<String> = EXPECTED.iter().map(|name| (*name).to_string()).collect();
    assert_eq!(
        names, expected,
        "playbooks directory must hold exactly the expected 18 files, with no missing or extra entry"
    );
    assert!(
        !dir.join("core-rules.md").exists(),
        "playbooks directory must not gain core-rules.md"
    );

    const P_OWNED: &[&str] = &[
        "debugging.md",
        "design.md",
        "docs.md",
        "observations.md",
        "performance.md",
        "security.md",
        "workspaces.md",
    ];
    let mut texts = BTreeMap::new();
    for name in P_OWNED {
        let path = dir.join(name);
        let text = asset_checks::assert_asset_markdown(&path, &["{{RIG_HOME}}"]);
        texts.insert(*name, text);
    }

    let observations = texts.get("observations.md").expect("observations.md checked");
    assert!(
        observations.contains("Run the observation loop at workflow step 6"),
        "observations.md must run the observation loop at workflow step 6"
    );
    assert!(
        observations.contains("At workflow step 6 after the main task commit"),
        "observations.md must run the automatic upgrade at workflow step 6"
    );

    let workspaces = texts.get("workspaces.md").expect("workspaces.md checked");
    assert!(
        workspaces.contains("routes this playbook at plan step 1, build step 3, and commit step 6"),
        "workspaces.md must route this playbook at plan step 1, build step 3, and commit step 6"
    );
    assert!(
        workspaces.contains("commit workflow step 3's failing tests"),
        "workspaces.md must commit the failing tests from build step 3"
    );

    for (name, text) in &texts {
        assert!(
            !text.contains("workflow step 9"),
            "{name}: must not reference the retired workflow step 9"
        );
        assert!(
            !text.contains("step 4's failing tests"),
            "{name}: must not reference the old step-4 failing tests"
        );
        assert!(
            text.contains("{{RIG_HOME}}"),
            "{name}: must keep native RIG_HOME links"
        );
        for token in ["{{include:", "SubagentWorkflow", "plan-swarm", "build-review", "fusion_"] {
            assert!(
                !text.contains(token),
                "{name}: must not carry compiled-include or saved-workflow token {token:?}"
            );
        }
    }
}

fn asset_text(relative: &str) -> String {
    let path = default_home().join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[test]
fn focused_dispatch_is_automatic_and_fan_out_is_earned() {
    let contract = asset_text("contract.md");
    let workflow = asset_text("playbooks/workflow.md");
    let parallel = asset_text("playbooks/parallel.md");

    for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow)] {
        for needle in [
            "Focused path is automatic only for one non-sensitive behavior up to 400 changed lines with `Host: rig` and `Budget: mode=focused, children=4, reviews=2, corrections=1, turns=40, minutes=30`, after `rig check-plan` passes",
            "The single-file exemption omits `Host`/`Budget` and keeps its zero-review path",
        ] {
            assert!(text.contains(needle), "{label} focused dispatch must carry {needle:?}");
        }
    }

    for (label, text) in [
        ("contract.md", &contract),
        ("workflow.md", &workflow),
        ("parallel.md", &parallel),
    ] {
        for needle in [
            "Focused work stays in the main session by default and uses at most one implementer",
            "It has no scout/planner/critic swarm",
            "Fan-out is earned: 1-4 children only for independent deliverables with disjoint files and independent checks where parallel work shortens the critical path; more needs explicit owner approval",
            "A specialist trigger moves work to standard mode",
            "The orchestrator owns one-behavior classification and actual assignment count and stops at the cap",
            "Current spawn has no host turn/count enforcement; actual host budget enforcement and live speedup are UNVERIFIED",
        ] {
            assert!(text.contains(needle), "{label} focused dispatch must carry {needle:?}");
        }
    }
}

#[test]
fn focused_closeout_has_no_side_quests_and_reruns_only_affected_checks() {
    let contract = asset_text("contract.md");
    let workflow = asset_text("playbooks/workflow.md");
    let observations = asset_text("playbooks/observations.md");

    for (label, text) in [
        ("contract.md", &contract),
        ("workflow.md", &workflow),
        ("observations.md", &observations),
    ] {
        for needle in [
            "Focused work creates no automatic Backlog tasks or observation upgrades",
            "Capture observations without running upgrades",
            "Notes-only closeout does not rerun unchanged code checks; code or instruction edits rerun affected checks",
        ] {
            assert!(text.contains(needle), "{label} focused closeout must carry {needle:?}");
        }
    }
    assert!(
        observations.contains("At workflow step 6 after the main task commit"),
        "observations.md must preserve the standard automatic-upgrade procedure"
    );
}

#[test]
fn harness_notes_record_focused_enforcement_boundaries() {
    let text = asset_text("HARNESS.md");
    let roles = text
        .split("## Roles and orchestration")
        .nth(1)
        .and_then(|rest| rest.split("## Sensitive paths").next())
        .expect("HARNESS.md Roles and orchestration section");
    for needle in [
        "Focused mode follows `harness/contract.md` (`Focused mode`)",
        "current spawn has no host turn/count enforcement",
        "actual host budget enforcement and live speedup are UNVERIFIED",
        "Symlink and case-insensitive filesystem aliases remain UNVERIFIED",
    ] {
        assert!(roles.contains(needle), "HARNESS.md focused boundary must carry {needle:?}");
    }
}
