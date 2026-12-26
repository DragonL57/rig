#[path = "support/asset_checks.rs"]
mod asset_checks;
#[path = "support/asset_text_clean.rs"]
mod asset_text_clean;
#[path = "support/asset_walk.rs"]
mod asset_walk;
#[path = "support/write_file.rs"]
mod write_file;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rig::harness;
use asset_walk::collect_files_recursive;
use write_file::write_file;

const ROLES: &[(&str, u32)] = &[
    ("docs-reviewer", 30),
    ("implementer", 60),
    ("performance-reviewer", 40),
    ("plan-critic", 40),
    ("planner", 40),
    ("review-coordinator", 40),
    ("scout", 40),
    ("security-reviewer", 40),
    ("spec-reviewer", 30),
    ("taste-reviewer", 30),
    ("test-reviewer", 30),
    ("uiux-reviewer", 40),
];

const SKILLS: &[(&str, &[&str])] = &[
    (
        "agentic-system-design",
        &["SKILL.md", "references/patterns.md", "references/sources.md"],
    ),
    ("instruction-craft", &["SKILL.md", "references/skills.md"]),
    ("project-knowledge", &["SKILL.md"]),
    ("grilling", &["SKILL.md"]),
    ("verify-app", &["SKILL.md", "assets/drive.py"]),
];

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("read dir {}: {error}", dir.display()))
        .map(|entry| entry.expect("dir entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn files_under(dir: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    collect_files_recursive(dir, &mut paths);
    let mut relative: Vec<String> = paths
        .into_iter()
        .map(|path| {
            path.strip_prefix(dir)
                .expect("file under skill dir")
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    relative.sort();
    relative
}

struct TempHarness {
    root: PathBuf,
}

impl TempHarness {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "rig-assets-roles-{tag}-{}-{nanos}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create temp harness");
        TempHarness { root }
    }
}

impl Drop for TempHarness {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else {
        String::new()
    }
}

fn role_text(home: &Path, name: &str) -> String {
    let path = home.join("agents").join(format!("{name}.md"));
    assert!(path.is_file(), "missing role card: {}", path.display());
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read role {}: {error}", path.display()))
}

fn front_matter_header(text: &str) -> &str {
    let rest = text
        .strip_prefix("---\n")
        .unwrap_or_else(|| panic!("missing front matter"));
    let end = rest
        .find("\n---")
        .unwrap_or_else(|| panic!("unterminated front matter"));
    &rest[..end]
}

fn assert_single_line_description(name: &str, text: &str) {
    let header = front_matter_header(text);
    let mut descriptions = header
        .lines()
        .filter(|line| line.starts_with("description:"));
    let description = descriptions
        .next()
        .unwrap_or_else(|| panic!("{name}: missing single-line description"));
    assert!(
        descriptions.next().is_none(),
        "{name}: description must appear once"
    );
    assert!(
        !description.trim_end().ends_with(": >-")
            && !description.trim_end().ends_with(": >")
            && !description.trim_end().ends_with(": |")
            && !description.trim_end().ends_with(": |-"),
        "{name}: description must not use a folded or literal block"
    );
    assert!(
        header
            .lines()
            .all(|line| !line.starts_with(' ') && !line.starts_with('\t')),
        "{name}: description must be single-line, without continuation lines"
    );
}

fn assert_contains(text: &str, needle: &str, context: &str) {
    assert!(text.contains(needle), "{context}: missing {needle:?}");
}

#[test]
fn roles_are_present_versioned_and_load() {
    let home = harness::default_home();
    let agents_dir = home.join("agents");

    let mut expected: Vec<String> = ROLES
        .iter()
        .map(|(name, _)| format!("{name}.md"))
        .collect();
    expected.sort();
    assert_eq!(
        entries(&agents_dir),
        expected,
        "agents/ must hold exactly the twelve roles"
    );

    for &(name, expected_turns) in ROLES {
        let path = agents_dir.join(format!("{name}.md"));
        let text = asset_checks::assert_asset_markdown(&path, &["{{RIG_HOME}}"]);
        assert_single_line_description(name, &text);
        let (fields, _) = harness::parse_front_matter(&text)
            .unwrap_or_else(|error| panic!("{}: front matter: {error}", path.display()));
        assert_eq!(
            fields.get("version").map(String::as_str),
            Some("1"),
            "{name}: front matter version"
        );
        assert_eq!(
            fields.len(),
            3,
            "{name}: only version, description, and max_turns are allowed"
        );
        for key in ["version", "description", "max_turns"] {
            assert!(fields.contains_key(key), "{name}: missing front matter key {key:?}");
        }
        for key in [
            "tools",
            "exclude_extensions",
            "thinking",
            "model",
            "allowed_subagents",
        ] {
            assert!(
                !fields.contains_key(key),
                "{name}: forbidden front matter key {key:?} must be omitted"
            );
        }
        for token in [
            "{{include:",
            "{{AGENT_STATE}}",
            ".rig/playbooks",
            "pi/agents/",
            "pi/skills/",
        ] {
            assert!(
                !text.contains(token),
                "{name}: pi or compiled-include token {token:?} must be absent"
            );
        }
        assert_contains(&text, "{{RIG_HOME}}/contract.md", name);
        assert_contains(&text, "{{RIG_HOME}}/playbooks/", name);

        let spec = harness::load_role(&home, name)
            .unwrap_or_else(|error| panic!("load role {name}: {error}"));
        assert_eq!(spec.name, name.to_string());
        assert!(
            !spec.description.trim().is_empty(),
            "{name}: description must be non-empty"
        );
        assert!(
            spec.max_turns_explicit,
            "{name}: max_turns must be explicit"
        );
        assert!(spec.max_turns > 0, "{name}: max_turns must be positive");
        assert_eq!(
            spec.max_turns, expected_turns,
            "{name}: max_turns budget changed"
        );
        assert!(spec.model.is_none(), "{name}: model must be omitted");
        assert_eq!(
            spec.allowed_subagents,
            harness::AllowedSubagents::None,
            "{name}: allowed_subagents must be omitted (none)"
        );
        assert!(
            !spec.body.contains("{{RIG_HOME}}"),
            "{name}: rendered body still contains the RIG_HOME token"
        );
        assert!(
            !spec.body.contains("{{"),
            "{name}: rendered body still contains a template token"
        );
        assert!(
            !spec.body.contains("one bash tool"),
            "{name}: body must not claim one bash tool"
        );
    }

    let implementer = harness::load_role(&home, "implementer").expect("load implementer");
    let contract_path = home.join("contract.md").display().to_string();
    let playbooks_path = home.join("playbooks").display().to_string();
    assert!(
        implementer.body.contains(&contract_path),
        "implementer body must name the contract path {contract_path}"
    );
    assert!(
        implementer.body.contains(&playbooks_path),
        "implementer body must name the playbooks path {playbooks_path}"
    );
}

#[test]
fn spec_owns_s1_through_s6_and_specialists_own_s7_and_s8() {
    let home = harness::default_home();
    let spec = role_text(&home, "spec-reviewer");
    for check in ["S1", "S2", "S3", "S4", "S5", "S6"] {
        assert_contains(&spec, &format!("**{check}**"), "spec-reviewer");
    }
    for check in ["S7", "S8"] {
        assert!(
            !spec.contains(check),
            "spec-reviewer must not own or retain {check}"
        );
    }

    let security = role_text(&home, "security-reviewer");
    assert_contains(&security, "**S7**", "security-reviewer");
    assert!(!security.contains("**S8**"), "security-reviewer must not own S8");
    let performance = role_text(&home, "performance-reviewer");
    assert_contains(&performance, "**S8**", "performance-reviewer");
    assert_contains(&performance, "unmeasured claims", "performance-reviewer");
    assert_contains(&performance, "Reject unmeasured claims", "performance-reviewer");
    assert!(
        !performance.contains("**S7**"),
        "performance-reviewer must not own S7"
    );
}

#[test]
fn implementer_card_requires_build_handoff_test_first_and_resume() {
    let home = harness::default_home();
    let implementer = role_text(&home, "implementer");
    for needle in [
        "Work from the build handoff in the brief and the reviewed plan.",
        "When the orchestrator resumes your session for a must-fix",
        "Work test-first: write the failing test for the behavior before the implementation",
    ] {
        assert_contains(&implementer, needle, "implementer");
    }
}

#[test]
fn taste_card_attributes_rules_to_contract_not_agents() {
    let home = harness::default_home();
    let taste = role_text(&home, "taste-reviewer");
    for needle in [
        "`contract.md` comment rule",
        "`contract.md` rules no tool enforces",
        "the `contract.md` rule",
    ] {
        assert_contains(&taste, needle, "taste-reviewer contract.md attribution");
    }
    for needle in [
        "`AGENTS.md` comment rule",
        "`AGENTS.md` rules no tool enforces",
        "the `AGENTS.md` rule",
    ] {
        assert!(
            !taste.contains(needle),
            "taste-reviewer retains former AGENTS.md rule-home needle {needle:?}"
        );
    }
    assert_contains(
        &taste,
        "read any `AGENTS.md` in the repository root",
        "taste-reviewer legitimate repository-root read",
    );
}

#[test]
fn planning_cards_return_the_required_schemas() {
    let home = harness::default_home();
    let scout = role_text(&home, "scout");
    for needle in ["`area`", "`facts`", "`risks`", "`open`", "`ref`", "`fact`", "Stay read-only"] {
        assert_contains(&scout, needle, "scout schema");
    }

    let planner = role_text(&home, "planner");
    for needle in [
        "`unit`",
        "`steps`",
        "`files`",
        "`checks`",
        "`risks`",
        "`decisions`",
        "`plan_markdown`",
        "`card`",
        "`open_decisions`",
        "You do not edit files, approve a plan",
    ] {
        assert_contains(&planner, needle, "planner schema");
    }

    let critic = role_text(&home, "plan-critic");
    for needle in [
        "`lens`",
        "`must_fix`",
        "`minor`",
        "`claim`",
        "`evidence`",
        "`fix`",
        "at most five",
        "one lens",
    ] {
        assert_contains(&critic, needle, "plan-critic schema");
    }
}

#[test]
fn coordinator_consolidates_without_a_verdict() {
    let home = harness::default_home();
    let coordinator = role_text(&home, "review-coordinator");
    for needle in [
        "consolidate",
        "Remove duplicates",
        "conflict",
        "coverage",
        "Do not return a verdict",
        "orchestrator computes the verdict",
        "both reports' positions quoted",
        "the orchestrator resolves it",
    ] {
        assert_contains(&coordinator, needle, "review-coordinator");
    }
}

#[test]
fn grilling_routes_fact_finding_to_a_read_only_scout() {
    let home = harness::default_home();
    let path = home.join("skills").join("grilling").join("SKILL.md");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    for needle in [
        "read-only `scout`",
        "native `Agent`",
        "`subagent_type: scout`",
        "fresh full-brief `rig role scout",
    ] {
        assert_contains(&text, needle, "grilling scout routing");
    }
}

#[test]
fn role_and_skill_assets_exclude_fallback_runner() {
    let home = harness::default_home();
    for dir in [home.join("agents"), home.join("skills")] {
        let mut paths = Vec::new();
        collect_files_recursive(&dir, &mut paths);
        assert!(!paths.is_empty(), "asset directory {} must not be empty", dir.display());
        for path in paths {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
            assert!(
                !text.contains("fallback-runner"),
                "{}: fallback-runner token must be absent",
                path.display()
            );
        }
    }
    assert!(
        !home.join("agents").join("fallback-runner.md").exists(),
        "fallback-runner.md must be deleted"
    );
}

#[test]
fn role_loader_rejects_bad_files_naming_the_path() {
    let temp = TempHarness::new("bad-roles");
    let home = temp.root.as_path();
    let agents = home.join("agents");

    let nover = agents.join("nover.md");
    write_file(
        &nover,
        "---\ndescription: Missing version role\n---\nYou are nover.\n",
    );
    let error = harness::load_role(home, "nover").expect_err("missing version must fail");
    let message = error.to_string();
    assert!(message.contains("nover.md"), "error names file: {message}");
    assert!(message.contains("version"), "error names version: {message}");

    let future = agents.join("future.md");
    write_file(
        &future,
        "---\nversion: 2\ndescription: Future role\n---\nYou are future.\n",
    );
    let error = harness::load_role(home, "future").expect_err("version 2 must fail");
    let message = error.to_string();
    assert!(message.contains("future.md"), "error names file: {message}");
    assert!(message.contains("version"), "error names version: {message}");
    assert!(message.contains('2'), "error names the rejected version: {message}");

    let nodesc = agents.join("nodesc.md");
    write_file(&nodesc, "---\nversion: 1\n---\nNo description here.\n");
    let error = harness::load_role(home, "nodesc").expect_err("missing description must fail");
    let message = error.to_string();
    assert!(
        message.contains(&nodesc.display().to_string()),
        "error names the role path: {message}"
    );
    assert!(message.contains("description"), "error names description: {message}");

    let absent = harness::load_role(home, "absent").expect_err("missing role must fail");
    assert!(
        absent.to_string().contains("absent.md"),
        "missing role error names the path: {absent}"
    );
}

#[test]
fn role_name_validation_rejects_traversal_and_bad_names() {
    let temp = TempHarness::new("names");
    let too_long = "a".repeat(65);
    for bad in [
        "",
        "../escape",
        "docs/reviewer",
        "Upper",
        "a_b",
        "-lead",
        too_long.as_str(),
    ] {
        assert!(
            harness::validate_role_name(bad).is_err(),
            "role name {bad:?} must be rejected"
        );
    }
    let max_length = "a".repeat(64);
    for good in ["a", "docs-reviewer", "role-2", max_length.as_str()] {
        harness::validate_role_name(good)
            .unwrap_or_else(|error| panic!("role name {good:?} should be valid: {error}"));
    }
    let error = harness::load_role(&temp.root, "../escape").expect_err("traversal must fail");
    assert!(
        error.to_string().contains("../escape"),
        "traversal error names the input: {error}"
    );
    assert!(
        !temp.root.join("escape.md").exists(),
        "traversal name must not resolve to a file"
    );
}

#[test]
fn skills_are_present_versioned_and_clean() {
    let home = harness::default_home();
    let skills_dir = home.join("skills");

    let mut expected_names: Vec<String> = SKILLS.iter().map(|(name, _)| (*name).to_string()).collect();
    expected_names.sort();
    assert_eq!(entries(&skills_dir), expected_names, "skills/ must hold exactly five skills");
    for (name, _) in SKILLS {
        assert!(skills_dir.join(name).is_dir(), "{name} must be a directory");
    }

    for (name, expected_files) in SKILLS {
        let dir = skills_dir.join(name);
        let mut expected: Vec<String> = expected_files.iter().map(|file| (*file).to_string()).collect();
        expected.sort();
        assert_eq!(
            files_under(&dir),
            expected,
            "{name} must hold exactly its expected files"
        );
    }

    let mut markdown_files = Vec::new();
    let mut other_files = Vec::new();
    for (name, _) in SKILLS {
        let dir = skills_dir.join(name);
        let mut paths = Vec::new();
        collect_files_recursive(&dir, &mut paths);
        for path in paths {
            if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
                markdown_files.push(path);
            } else {
                other_files.push(path);
            }
        }
    }

    let mut skill_markdown = 0;
    for path in &markdown_files {
        let text = asset_checks::assert_asset_markdown(path, &["{{RIG_HOME}}"]);
        if path.file_name().and_then(|name| name.to_str()) == Some("SKILL.md") {
            skill_markdown += 1;
            let dir_name = path
                .parent()
                .and_then(|parent| parent.file_name())
                .and_then(|name| name.to_str())
                .expect("SKILL.md sits inside a named skill dir");
            let (fields, _) = harness::parse_front_matter(&text)
                .unwrap_or_else(|error| panic!("{}: front matter: {error}", path.display()));
            assert_eq!(
                fields.get("version").map(String::as_str),
                Some("1"),
                "{dir_name}: front matter version"
            );
            assert_eq!(
                fields.get("name").map(String::as_str),
                Some(dir_name),
                "{dir_name}: SKILL.md name must match its directory"
            );
            let description = fields.get("description").map(|value| value.trim()).unwrap_or("");
            assert!(
                !description.is_empty(),
                "{dir_name}: SKILL.md description must be non-empty"
            );
        }
    }
    assert_eq!(skill_markdown, SKILLS.len(), "every skill must have a SKILL.md");

    let drive = skills_dir.join("verify-app").join("assets").join("drive.py");
    assert!(drive.is_file(), "verify-app driver must exist at {}", drive.display());
    asset_text_clean::assert_asset_text_clean(&drive, &[]);
    for path in &other_files {
        asset_text_clean::assert_asset_text_clean(path, &[]);
    }
}

#[test]
fn shared_asset_checker_panics_on_missing_version_and_forbidden_token() {
    let temp = TempHarness::new("helper");

    let no_version = temp.root.join("no-version.md");
    write_file(&no_version, "---\ndescription: Missing version\n---\nBody.\n");
    let payload = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        asset_checks::assert_asset_markdown(&no_version, &["{{RIG_HOME}}"]);
    }))
    .expect_err("missing version: 1 must fail the asset check");
    let message = panic_message(payload);
    assert!(
        message.contains("version: 1"),
        "panic names the missing version rule: {message}"
    );

    let forbidden = temp.root.join("forbidden.md");
    write_file(
        &forbidden,
        "---\nversion: 1\n---\nSee `{{AGENT_STATE}}/pi/AGENTS.md`.\n",
    );
    let payload = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        asset_checks::assert_asset_markdown(&forbidden, &["{{RIG_HOME}}"]);
    }))
    .expect_err("forbidden token must fail the asset check");
    let message = panic_message(payload);
    assert!(
        message.contains("{{AGENT_STATE}}"),
        "panic names the forbidden token: {message}"
    );
}

#[test]
fn skill_markdown_check_rejects_missing_version_and_forbidden_token() {
    let temp = TempHarness::new("skill-markdown");
    let skill = temp.root.join("skills").join("sample").join("SKILL.md");

    write_file(
        &skill,
        "---\nname: sample\ndescription: Missing version skill\n---\nBody.\n",
    );
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        asset_checks::assert_asset_markdown(&skill, &["{{RIG_HOME}}"]);
    }));
    assert!(
        result.is_err(),
        "a skill SKILL.md missing version: 1 must panic the shared check"
    );

    write_file(
        &skill,
        "---\nversion: 1\nname: sample\ndescription: Forbidden token skill\n---\nUse `/compact` here.\n",
    );
    let payload = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        asset_checks::assert_asset_markdown(&skill, &["{{RIG_HOME}}"]);
    }))
    .expect_err("a skill SKILL.md with a forbidden token must panic the shared check");
    let message = panic_message(payload);
    assert!(
        message.contains("/compact"),
        "panic names the forbidden token: {message}"
    );
}
