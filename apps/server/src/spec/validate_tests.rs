//! Tests for checking a project's spec against the fixed template shapes (C5).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Problem, validate};

static NEXT: AtomicU64 = AtomicU64::new(1);

struct Temp {
    dir: PathBuf,
}

impl Temp {
    fn new() -> Self {
        Self::named("rig")
    }

    fn named(project: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let outer =
            std::env::temp_dir().join(format!("rig-spec-validate-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&outer);
        let dir = outer.join(project);
        fs::create_dir_all(&dir).unwrap_or_default();
        Self { dir }
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap_or_default();
        }
        let _ = fs::write(path, text);
    }

    fn link(&self, rel: &str, target: &Path) {
        let path = self.dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap_or_default();
        }
        #[cfg(unix)]
        let _ = std::os::unix::fs::symlink(target, path);
        #[cfg(windows)]
        let _ = std::os::windows::fs::symlink_file(target, path);
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.dir.parent().unwrap_or(&self.dir));
    }
}

const INDEX: &str = "## Goal\nBuild a queue.\n\n## Architecture\nSee below.\n\n\
    ## Tasks\n- RIG-1 | Build a queue | In Progress\n\n## Decisions\n- DECISION-1 | One writer\n\n\
    ## Current task\nRIG-1\n\n## Next check\n`cargo test`\n\n## Stop conditions\nAsk the owner.\n";
const ARCHITECTURE: &str = "## Layers\n- app | owns the loop | contracts\n\n\
    ## File map\n- src/app.rs | A-1\n\n## Rules\n- A-1: no cycles. Checked by: cargo test. \
    Scope: app modules. Provenance: RIG-1. Owner: repo owner\n\n\
    ## Check command\n`cargo test`\n\n## Contracts\nNo public contract yet.\n\n## Non-goals\nNo network.\n";
const TASK: &str = "---\nid: RIG-1\ntitle: Build a queue\nstatus: In Progress\n---\n\n\
    ## Description\nMake a queue.\n\n## Acceptance Criteria\n- [ ] #1 `cargo test` passes.\n\
    - [ ] #2 `scripts/check` is clean.\n\n## Decisions\n- Order: decided | user\n\n\
    ## Touched rules\nA-1\n\n\
    ## Evidence\n- #1 `cargo test`: 12 passed.\n- #2 `scripts/check`: clean.\n\n\
    ## Final Summary\nQueue built.\n";
const DECISION: &str = "---\nid: DECISION-1\ntitle: One writer\n---\n\n\
    ## Context\nTwo writers race.\n\n## Decision\nOne writer.\n\n\
    ## Alternatives\nLocks.\n\n## Consequences\nSimple.\n\n## Touched rules\nA-1\n";
const RESEARCH: &str = "---\nid: RESEARCH-1\ntitle: Sandbox options\n---\n\n\
    ## Question\nWhich sandbox?\n\n## Sources\n- `apps/server/src/gate.rs`\n\n\
    ## Findings\nLandlock works here.\n\n## Open questions\nNone.\n";

fn fixture() -> Temp {
    let tmp = Temp::new();
    tmp.write("spec/INDEX.md", INDEX);
    tmp.write("spec/ARCHITECTURE.md", ARCHITECTURE);
    tmp.write("spec/tasks/RIG-1 - Build-a-queue.md", TASK);
    tmp.write("spec/decisions/1 - One-writer.md", DECISION);
    tmp.write("spec/research/1 - Sandbox-options.md", RESEARCH);
    tmp
}

fn fixture_named(project: &str) -> Temp {
    let tmp = Temp::named(project);
    tmp.write("spec/INDEX.md", INDEX);
    tmp.write("spec/ARCHITECTURE.md", ARCHITECTURE);
    tmp
}

fn has(problems: &[Problem], path: &str, why: &str) -> bool {
    problems
        .iter()
        .any(|problem| problem.path == path && problem.why.contains(why))
}

#[test]
fn a_project_with_no_spec_has_no_problems() {
    let tmp = Temp::new();
    assert!(validate(&tmp.dir).is_empty());
}

#[test]
fn a_valid_minimal_spec_has_no_problems() {
    let tmp = fixture();
    assert_eq!(validate(&tmp.dir), vec![]);
}

#[test]
fn legacy_task_files_are_validated() {
    let tmp = fixture_named("flowdown");
    tmp.write(
        "spec/tasks/TASK-7 - Old.md",
        &TASK.replace("RIG-1", "TASK-7"),
    );
    tmp.write(
        "spec/tasks/task-8 - Older.md",
        &TASK.replace("RIG-1", "TASK-8"),
    );
    tmp.write(
        "spec/tasks/FLOW-9 - New.md",
        &TASK.replace("RIG-1", "FLOW-9"),
    );
    assert_eq!(validate(&tmp.dir), vec![]);
}

#[test]
fn legacy_task_files_report_their_own_problems() {
    let tmp = fixture_named("flowdown");
    tmp.write(
        "spec/tasks/TASK-7 - Old.md",
        &TASK
            .replace("RIG-1", "TASK-9")
            .replace("## Touched rules\nA-1", "## Touched rules\nB-9")
            .replace(
                "## Description\nMake a queue.",
                "## Description\n<describe>",
            ),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/tasks/TASK-7 - Old.md", "id"));
    assert!(has(&problems, "spec/tasks/TASK-7 - Old.md", "B-9"));
    assert!(has(&problems, "spec/tasks/TASK-7 - Old.md", "placeholder"));
}

#[test]
fn derived_and_legacy_ids_cannot_cross_match() {
    let tmp = fixture_named("flowdown");
    tmp.write(
        "spec/tasks/TASK-7 - Old.md",
        &TASK.replace("RIG-1", "FLOW-7"),
    );
    tmp.write(
        "spec/tasks/FLOW-8 - New.md",
        &TASK.replace("RIG-1", "TASK-8"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/tasks/TASK-7 - Old.md", "id"));
    assert!(has(&problems, "spec/tasks/FLOW-8 - New.md", "id"));
}

#[test]
fn missing_index_and_architecture_are_reported() {
    let tmp = Temp::new();
    fs::create_dir_all(tmp.dir.join("spec")).unwrap_or_default();
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/INDEX.md", "missing"));
    assert!(has(&problems, "spec/ARCHITECTURE.md", "missing"));
}

#[test]
fn a_missing_or_extra_heading_is_reported() {
    let tmp = fixture();
    tmp.write("spec/INDEX.md", "## Goal\nA.\n\n## Architecture\nB.\n");
    tmp.write(
        "spec/ARCHITECTURE.md",
        &format!("{ARCHITECTURE}\n## Extra\nAn extra section.\n"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/INDEX.md", "headings"));
    assert!(has(&problems, "spec/ARCHITECTURE.md", "headings"));
}

#[test]
fn a_mismatched_frontmatter_id_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/tasks/RIG-1 - Build-a-queue.md",
        &TASK.replace("RIG-1", "RIG-9"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/tasks/RIG-1 - Build-a-queue.md", "id"));
}

#[test]
fn an_unknown_rule_id_in_a_task_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/tasks/RIG-1 - Build-a-queue.md",
        &TASK.replace("## Touched rules\nA-1", "## Touched rules\nB-9"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(
        &problems,
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "unknown rule"
    ));
}

#[test]
fn a_missing_check_command_in_architecture_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/ARCHITECTURE.md",
        &ARCHITECTURE.replace(
            "- A-1: no cycles. Checked by: cargo test. Scope: app modules. Provenance: RIG-1. Owner: repo owner",
            "- A-1: no cycles. Checked by: <check-command>",
        ),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/ARCHITECTURE.md", "check command"));
}

#[test]
fn a_research_file_without_a_source_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/research/1 - Sandbox-options.md",
        &RESEARCH.replace("- `apps/server/src/gate.rs`", "A guess."),
    );
    let problems = validate(&tmp.dir);
    assert!(has(
        &problems,
        "spec/research/1 - Sandbox-options.md",
        "source"
    ));
}

#[test]
fn an_unresolved_placeholder_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/ARCHITECTURE.md",
        &ARCHITECTURE.replace("no cycles", "no <cycles>"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/ARCHITECTURE.md", "placeholder"));
}

#[test]
fn a_bare_tbd_is_reported_but_code_spans_are_allowed() {
    let tmp = fixture();
    tmp.write("spec/INDEX.md", &INDEX.replace("Ask the owner.", "TBD"));
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/INDEX.md", "TBD"));
    tmp.write(
        "spec/INDEX.md",
        &INDEX.replace("Ask the owner.", "Use `TBD` and `TODO` as markers."),
    );
    assert_eq!(validate(&tmp.dir), vec![]);
    tmp.write(
        "spec/INDEX.md",
        &INDEX.replace("Ask the owner.", "```text\nTBD TODO FIXME ???\n```"),
    );
    let problems = validate(&tmp.dir);
    assert!(!has(&problems, "spec/INDEX.md", "TBD"));
    assert!(!has(&problems, "spec/INDEX.md", "FIXME"));
}

#[test]
fn a_symlinked_file_is_refused() {
    let tmp = fixture();
    let outside = Temp::new();
    outside.write("index.md", INDEX);
    let _ = fs::remove_file(tmp.dir.join("spec/INDEX.md"));
    tmp.link("spec/INDEX.md", &outside.dir.join("index.md"));
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/INDEX.md", "read"));
    assert_eq!(
        problems
            .iter()
            .filter(|p| p.path == "spec/INDEX.md")
            .count(),
        1
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_spec_directory_is_refused() {
    use std::os::unix::fs::symlink;

    let tmp = Temp::new();
    let outside = Temp::new();
    outside.write("ARCHITECTURE.md", ARCHITECTURE);
    outside.write("INDEX.md", INDEX);
    symlink(&outside.dir, tmp.dir.join("spec")).unwrap();
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec", "link"), "{problems:?}");
}

#[cfg(unix)]
#[test]
fn a_symlinked_kind_directory_is_refused() {
    use std::os::unix::fs::symlink;

    let tmp = fixture();
    let outside = Temp::new();
    outside.write("RIG-9 - Outside.md", TASK);
    fs::remove_dir_all(tmp.dir.join("spec/tasks")).unwrap();
    symlink(&outside.dir, tmp.dir.join("spec/tasks")).unwrap();
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/tasks", "link"), "{problems:?}");
}

#[test]
fn placeholders_in_code_spans_are_allowed() {
    let tmp = fixture();
    tmp.write(
        "spec/ARCHITECTURE.md",
        &ARCHITECTURE.replace(
            "## Check command\ncargo test\n",
            "## Check command\n`--spec <auto|on|off>`\ncargo test\n",
        ),
    );
    assert_eq!(validate(&tmp.dir), vec![]);
}

#[test]
fn crlf_files_are_checked() {
    let tmp = Temp::new();
    for (path, text) in [
        ("spec/INDEX.md", INDEX),
        ("spec/ARCHITECTURE.md", ARCHITECTURE),
        ("spec/tasks/RIG-1 - Build-a-queue.md", TASK),
        ("spec/decisions/1 - One-writer.md", DECISION),
        ("spec/research/1 - Sandbox-options.md", RESEARCH),
    ] {
        tmp.write(path, &text.replace('\n', "\r\n"));
    }
    assert_eq!(validate(&tmp.dir), vec![]);
    tmp.write(
        "spec/ARCHITECTURE.md",
        &ARCHITECTURE
            .replace("no cycles", "no rules yet")
            .replace("Checked by: cargo test.", "Checked by: <check-command>.")
            .replace('\n', "\r\n"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/ARCHITECTURE.md", "check command"));
}

#[test]
fn malformed_frontmatter_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/tasks/RIG-1 - Build-a-queue.md",
        &TASK.replace(
            "---\nid: RIG-1\ntitle: Build a queue\nstatus: In Progress\n---\n",
            "",
        ),
    );
    assert!(has(
        &validate(&tmp.dir),
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "frontmatter"
    ));
}

#[test]
fn a_hollow_architecture_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/ARCHITECTURE.md",
        &ARCHITECTURE
            .replace("- app | owns the loop | contracts", "none")
            .replace("- src/app.rs | A-1", "none")
            .replace(
                "## Check command\n`cargo test`\n",
                "## Check command\nnone\n",
            ),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/ARCHITECTURE.md", "## Layers"));
    assert!(has(&problems, "spec/ARCHITECTURE.md", "## File map"));
    assert!(has(&problems, "spec/ARCHITECTURE.md", "## Check command"));
}

#[test]
fn a_hollow_task_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/tasks/RIG-1 - Build-a-queue.md",
        &TASK
            .replace("- [ ] #1 `cargo test` passes.", "stuff")
            .replace("- [ ] #2 `scripts/check` is clean.", "more stuff")
            .replace("- #1 `cargo test`: 12 passed.", "none"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(
        &problems,
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "Acceptance Criteria"
    ));
    assert!(has(
        &problems,
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "## Evidence"
    ));
}

#[test]
fn a_hollow_index_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/INDEX.md",
        &INDEX
            .replace("cargo test", "none")
            .replace("Ask the owner.", "none"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/INDEX.md", "## Next check"));
    assert!(has(&problems, "spec/INDEX.md", "## Stop conditions"));
}

#[test]
fn a_hollow_decision_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/decisions/1 - One-writer.md",
        &DECISION
            .replace("Locks.", "none")
            .replace("Simple.", "none"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(
        &problems,
        "spec/decisions/1 - One-writer.md",
        "Alternatives"
    ));
    assert!(has(
        &problems,
        "spec/decisions/1 - One-writer.md",
        "Consequences"
    ));
}

#[test]
fn an_acronym_in_touched_rules_is_not_an_unknown_rule() {
    let tmp = fixture();
    tmp.write(
        "spec/tasks/RIG-1 - Build-a-queue.md",
        &TASK.replace("## Touched rules\nA-1", "## Touched rules\nAPI"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(
        &problems,
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "needs at least one rule id"
    ));
    assert!(!has(
        &problems,
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "unknown rule"
    ));
}

#[test]
fn non_markdown_files_under_spec_are_ignored() {
    let tmp = fixture();
    tmp.write("spec/diagram.bin", "TBD <placeholder>");
    assert_eq!(validate(&tmp.dir), vec![]);
}

#[test]
fn kind_prefixed_decision_and_research_files_are_validated() {
    let tmp = Temp::new();
    tmp.write("spec/INDEX.md", INDEX);
    tmp.write("spec/ARCHITECTURE.md", ARCHITECTURE);
    tmp.write(
        "spec/decisions/decision-1 - One-writer.md",
        &DECISION.replace("DECISION-1", "DECISION-9"),
    );
    tmp.write(
        "spec/research/research-1 - Sandbox.md",
        &RESEARCH.replace("- `apps/server/src/gate.rs`", "A guess."),
    );
    let problems = validate(&tmp.dir);
    assert!(has(
        &problems,
        "spec/decisions/decision-1 - One-writer.md",
        "id"
    ));
    assert!(has(
        &problems,
        "spec/research/research-1 - Sandbox.md",
        "source"
    ));
}

#[test]
fn the_problem_list_is_capped() {
    let tmp = Temp::new();
    for n in 1..=30 {
        tmp.write(
            &format!("spec/tasks/RIG-{n} - Task.md"),
            &TASK
                .replace("id: RIG-1", &format!("id: RIG-{n}"))
                .replace("Make a queue.", "<describe>"),
        );
    }
    let problems = validate(&tmp.dir);
    assert!(problems.len() <= 21, "{} problems", problems.len());
    assert!(
        problems
            .iter()
            .any(|p| p.why.contains("more spec problems"))
    );
}

#[test]
fn an_empty_spec_subdirectory_is_valid() {
    let tmp = Temp::new();
    fs::create_dir_all(tmp.dir.join("spec/tasks")).unwrap_or_default();
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/INDEX.md", "missing"));
    assert!(has(&problems, "spec/ARCHITECTURE.md", "missing"));
    assert_eq!(problems.len(), 2);
}

#[test]
fn placeholder_sections_do_not_get_a_second_substance_problem() {
    let tmp = fixture();
    let path = "spec/tasks/RIG-1 - Build-a-queue.md";
    tmp.write(path, &TASK.replace("Make a queue.", "<describe>"));
    let problems = validate(&tmp.dir);
    assert!(has(&problems, path, "unresolved `<...>` placeholder"));
    assert!(!has(&problems, path, "needs real content"));
}

#[test]
fn arrows_and_autolinks_are_not_placeholders() {
    let tmp = fixture();
    tmp.write(
        "spec/tasks/RIG-1 - Build-a-queue.md",
        &TASK.replace("Make a queue.", "Use A -> B to translate."),
    );
    tmp.write(
        "spec/INDEX.md",
        &INDEX.replace(
            "## Next check\ncargo test",
            "## Next check\nUse A -> B to translate.",
        ),
    );
    tmp.write(
        "spec/research/1 - Sandbox-options.md",
        &RESEARCH.replace(
            "- `apps/server/src/gate.rs`",
            "- <https://example.com/docs>",
        ),
    );
    assert_eq!(validate(&tmp.dir), vec![]);
}

#[test]
fn duplicate_headings_are_reported() {
    let tmp = Temp::new();
    tmp.write("spec/INDEX.md", INDEX);
    tmp.write(
        "spec/ARCHITECTURE.md",
        &format!("{ARCHITECTURE}\n## Rules\n- BOGUS-1: bad. Checked by: cargo test. Scope: app modules. Provenance: RIG-1. Owner: repo owner\n"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, "spec/ARCHITECTURE.md", "duplicate Rules"));
}

#[test]
fn vague_criteria_and_evidence_are_reported() {
    let tmp = fixture();
    let path = "spec/tasks/RIG-1 - Build-a-queue.md";
    tmp.write(
        path,
        &TASK
            .replace(
                "- [ ] #1 `cargo test` passes.\n- [ ] #2 `scripts/check` is clean.",
                "- [ ] #1 Make it good enough.\n- [ ] #2 Make it robust.",
            )
            .replace(
                "- #1 `cargo test`: 12 passed.\n- #2 `scripts/check`: clean.",
                "- a: b",
            ),
    );
    let problems = validate(&tmp.dir);
    assert!(has(&problems, path, "named check"));
    assert!(has(&problems, path, "command: result"));
}

#[test]
fn mixed_fence_delimiters_do_not_hide_placeholders() {
    let tmp = fixture();
    tmp.write(
        "spec/INDEX.md",
        &INDEX.replace("Ask the owner.", "```\n~~~\n```\n<flagged>"),
    );
    assert!(has(
        &validate(&tmp.dir),
        "spec/INDEX.md",
        "unresolved `<...>` placeholder"
    ));
}

#[test]
fn walk_stops_at_the_problem_limit() {
    let tmp = Temp::new();
    for n in 1..=30 {
        tmp.write(
            &format!("spec/tasks/RIG-{n} - Task.md"),
            &TASK
                .replace("id: RIG-1", &format!("id: RIG-{n}"))
                .replace("Make a queue.", "<describe>"),
        );
    }
    tmp.link("spec/linked.md", &tmp.dir.join("spec/INDEX.md"));
    let problems = validate(&tmp.dir);
    assert!(problems.len() <= 21, "{} problems", problems.len());
    assert!(!has(&problems, "spec/linked.md", "is a link"));
}

#[test]
fn degenerate_filled_sections_are_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/tasks/RIG-1 - Build-a-queue.md",
        &TASK
            .replace("- [ ] #1 `cargo test` passes.", "- [ ] #1 /")
            .replace("- [ ] #2 `scripts/check` is clean.", "- [ ] #2 /")
            .replace(
                "- #1 `cargo test`: 12 passed.\n- #2 `scripts/check`: clean.",
                "- /: x",
            ),
    );
    tmp.write("spec/INDEX.md", &INDEX.replace("`cargo test`", "run tests"));
    tmp.write(
        "spec/ARCHITECTURE.md",
        &ARCHITECTURE.replace("- app | owns the loop | contracts", "- a | b | c"),
    );
    let problems = validate(&tmp.dir);
    assert!(has(
        &problems,
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "criteria"
    ));
    assert!(has(
        &problems,
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "Evidence"
    ));
    assert!(has(&problems, "spec/INDEX.md", "Next check"));
    assert!(has(&problems, "spec/ARCHITECTURE.md", "## Layers"));
}

#[test]
fn a_rule_without_an_owner_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/ARCHITECTURE.md",
        &ARCHITECTURE.replace(
            "- A-1: no cycles. Checked by: cargo test. Scope: app modules. Provenance: RIG-1. Owner: repo owner",
            "- A-1: no cycles. Checked by: cargo test. Scope: app modules. Provenance: RIG-1",
        ),
    );
    assert!(has(
        &validate(&tmp.dir),
        "spec/ARCHITECTURE.md",
        "needs Checked by, Scope, Provenance and Owner"
    ));
}

#[test]
fn out_of_order_rules_in_a_group_are_reported() {
    let tmp = fixture();
    let rules = "- A-2: no leaks. Checked by: cargo test. Scope: app modules. Provenance: RIG-1. Owner: repo owner\n\
        - A-1: no cycles. Checked by: cargo test. Scope: app modules. Provenance: RIG-1. Owner: repo owner";
    tmp.write(
        "spec/ARCHITECTURE.md",
        &ARCHITECTURE
            .replace("- A-1: no cycles. Checked by: cargo test. Scope: app modules. Provenance: RIG-1. Owner: repo owner", rules)
            .replace("- src/app.rs | A-1", "- src/app.rs | A-1\n- src/leak.rs | A-2"),
    );
    assert!(has(
        &validate(&tmp.dir),
        "spec/ARCHITECTURE.md",
        "is out of order within its prefix group"
    ));
}

#[test]
fn a_task_without_decisions_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/tasks/RIG-1 - Build-a-queue.md",
        &TASK
            .replace("## Decisions\n- Order: decided | user\n\n", "")
            .replace(
                "## Touched rules",
                "## Decisions\nNo decisions yet.\n\n## Touched rules",
            ),
    );
    assert!(has(
        &validate(&tmp.dir),
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "## Decisions needs a `- topic: outcome | source` line"
    ));
}

#[test]
fn a_weak_decisions_line_is_reported() {
    let tmp = fixture();
    tmp.write(
        "spec/tasks/RIG-1 - Build-a-queue.md",
        &TASK.replace("- Order: decided | user", "- Order: decided | guess"),
    );
    assert!(has(
        &validate(&tmp.dir),
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "## Decisions needs a `- topic: outcome | source` line"
    ));
}

#[test]
fn evidence_for_every_numbered_criterion_is_required() {
    let tmp = fixture();
    tmp.write(
        "spec/tasks/RIG-1 - Build-a-queue.md",
        &TASK.replace("- #2 `scripts/check`: clean.", ""),
    );
    assert!(has(
        &validate(&tmp.dir),
        "spec/tasks/RIG-1 - Build-a-queue.md",
        "## Evidence needs a `- #N command: result` line for each criterion"
    ));
}
