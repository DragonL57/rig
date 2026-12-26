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
        "rig-1.2",
        "subagents/<agent-id>/trajectory.json",
        "allowed_subagents",
        "shared checkout",
    ] {
        assert!(contract.contains(needle), "contract must carry {needle:?}");
    }
}

fn read_asset(home: &Path, relative: &str) -> String {
    let path = home.join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

// Role-file counts belong to unit A; this list pins only the inventory text in C-owned assets.
const TWELVE_ROLES: &[&str] = &[
    "implementer",
    "scout",
    "planner",
    "plan-critic",
    "review-coordinator",
    "spec-reviewer",
    "taste-reviewer",
    "test-reviewer",
    "docs-reviewer",
    "uiux-reviewer",
    "security-reviewer",
    "performance-reviewer",
];

#[test]
fn run_graph_documents_six_stages_two_skips_and_legacy_reads() {
    let home = rig::harness::default_home();
    let contract = read_asset(&home, "contract.md");
    let workflow = read_asset(&home, "playbooks/workflow.md");
    let harness_notes = read_asset(&home, "HARNESS.md");

    assert!(
        contract.contains("six nodes in fixed order: `plan` -> `plan-review` -> `build` -> `review` -> `verify` -> `commit`"),
        "contract.md must name the six-stage chain"
    );
    assert!(!contract.contains("nine nodes"), "contract.md must drop the nine-node chain");
    // Step titles mirror the runtime PHASE_TITLES in src/workflow.rs.
    for title in [
        "1. **Write the plan.**",
        "2. **Review the plan.**",
        "3. **Build units with tests first.**",
        "4. **Review.**",
        "5. **Verify and stop.**",
        "6. **Hand off and commit once.**",
    ] {
        assert!(workflow.contains(title), "workflow.md must carry the stage title {title:?}");
    }
    for retired in [
        "**Resolve blockers and proceed.**",
        "**Write the invariants as failing tests**",
        "**Hand off to the implementer**",
        "**Hand off the session state**",
        "**Learn and commit once.**",
    ] {
        assert!(!workflow.contains(retired), "workflow.md must drop the retired step title {retired:?}");
    }

    assert!(
        contract.contains("(`plan-review` to `plan`, `review` to `build`, `verify` to `plan` or `build`)"),
        "contract.md must name the fail returns"
    );
    assert!(
        workflow.contains("a must-fix verdict returns to step 3 and resumes the unit's implementer session"),
        "workflow.md must route a review must-fix back to build"
    );
    assert!(
        workflow.contains("returns to step 1 on a plan defect or step 3 on a build defect"),
        "workflow.md must name the verify branches"
    );

    assert!(
        contract.contains("`plan` -> `build` over `plan-review` and `build` -> `verify` over `review`"),
        "contract.md must name the two single skip moves"
    );
    assert!(
        workflow.contains("`plan` -> `build` with `--skip plan-review` and `build` -> `verify` with `--skip review`"),
        "workflow.md must name the two single skip moves"
    );
    for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow)] {
        assert!(
            text.contains("multi-phase skip lists are stored-legacy compatibility only"),
            "{label} must limit multi-phase skip lists to stored-legacy compatibility"
        );
    }
    assert!(
        workflow.contains("record `build` with `--skip plan-review`"),
        "workflow.md must record the exemption skip on the build mark"
    );
    assert!(
        workflow.contains("record `verify` with `--skip review`"),
        "workflow.md must record the exemption skip on the verify mark"
    );

    assert!(
        contract.contains("Stored legacy marks (`proceed`, `invariants`, `dispatch`, `handoff`) stay readable"),
        "contract.md must keep stored legacy marks readable"
    );
    assert!(
        contract.contains("resumes at `build` (`proceed`, `invariants`, `dispatch`) or `commit` (`handoff`), with no `--skip`"),
        "contract.md must name the legacy resume targets"
    );
    assert!(
        workflow.contains("`proceed`, `invariants`, or `dispatch` to `build`, and `handoff` to `commit`, with no `--skip`"),
        "workflow.md must name the legacy resume targets"
    );
    assert!(
        workflow.contains("rejects a legacy phase on a new mark"),
        "workflow.md must reject legacy phases on new marks"
    );

    for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow), ("HARNESS.md", &harness_notes)] {
        for retired in ["rig mark proceed", "rig mark invariants", "rig mark dispatch", "rig mark handoff"] {
            assert!(!text.contains(retired), "{label} must not carry the retired command line {retired:?}");
        }
    }
}

#[test]
fn role_inventory_documents_twelve_roles_and_bounded_overrides() {
    let home = rig::harness::default_home();
    let contract = read_asset(&home, "contract.md");
    let workflow = read_asset(&home, "playbooks/workflow.md");
    let harness_notes = read_asset(&home, "HARNESS.md");

    for name in TWELVE_ROLES {
        let needle = format!("`{name}`");
        for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow), ("HARNESS.md", &harness_notes)] {
            assert!(text.contains(&needle), "{label} must name the role {needle}");
        }
    }
    let ownership = "`spec-reviewer` owns S1-S6, `security-reviewer` owns S7, and `performance-reviewer` owns S8";
    assert!(contract.contains(ownership), "contract.md must assign S1-S6, S7, and S8");
    assert!(workflow.contains(ownership), "workflow.md must assign S1-S6, S7, and S8");

    for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow), ("HARNESS.md", &harness_notes)] {
        assert!(!text.contains("fallback-runner"), "{label} must not name a fallback-runner role");
    }
    let fallback = "launch the same role again with an explicit different `model` override";
    assert!(contract.contains(fallback), "contract.md must name the same-role explicit-different-model fallback");
    assert!(workflow.contains(fallback), "workflow.md must name the same-role explicit-different-model fallback");
    const SAME_ROLE_FALLBACK: &str = "When a role cannot launch or complete, launch the same role again with an explicit different `model` override when the role is model-less; a native `Agent` call keeps role-pin precedence, so a pinned-model role uses a fresh `rig role --model <model>` whose CLI override wins over the card model; report the substitution as a defect in the run's report; no separate fallback role exists.";
    assert!(contract.contains(SAME_ROLE_FALLBACK), "contract.md must carry the qualified same-role fallback byte-identically");
    assert!(workflow.contains(SAME_ROLE_FALLBACK), "workflow.md must carry the qualified same-role fallback byte-identically");
    for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow)] {
        assert!(!text.contains("with an explicit `model` override when the role is model-less"), "{label} must not keep the fallback wording that lacks a different model");
    }

    assert!(
        contract.contains("role card's `model:`, then the request's `model`, then the parent model"),
        "contract.md must state the model resolution order"
    );
    assert!(
        contract.contains("lower-only clamp `request.unwrap_or(role_ceiling).min(role_ceiling)`"),
        "contract.md must state the native lower-only clamp"
    );
    assert!(
        contract.contains("without an explicit ceiling keeps its existing request/default raise path"),
        "contract.md must state the non-explicit raise path"
    );
    assert!(
        workflow.contains("then the request's `model`, then the parent model"),
        "workflow.md must state the request/parent model order"
    );
    assert!(
        workflow.contains("`rig role --model` wins over the card model"),
        "workflow.md must state the rig role CLI model precedence"
    );
    assert!(
        !workflow.contains("Each specialist runs the model in its agent definition's `model:` front matter"),
        "workflow.md must drop the stale model-default sentence"
    );
    for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow)] {
        assert!(text.contains("unclamped CLI override"), "{label} must state the unclamped rig role CLI override");
        assert!(text.contains("wins over the card value"), "{label} must state the CLI override wins over the card value");
        assert!(text.contains("owner card-ceiling edit"), "{label} must route an above-ceiling increase through an owner card-ceiling edit");
    }
    const CEILING_SENTENCE: &str = "A native `Agent` call clamps an above-ceiling `max_turns` request to an explicit role ceiling, and only an increase above an explicit ceiling requires an owner card-ceiling edit reported with the run's report; a role without an explicit ceiling keeps its existing request/default raise path.";
    assert!(contract.contains(CEILING_SENTENCE), "contract.md must carry the scoped ceiling sentence byte-identically");
    assert!(workflow.contains(CEILING_SENTENCE), "workflow.md must carry the scoped ceiling sentence byte-identically");
    for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow)] {
        assert!(!text.contains("a real increase requires an owner card-ceiling edit"), "{label} must drop the unscoped increase wording");
    }
    assert!(
        !contract.contains("overrides are bounded by the role card"),
        "contract.md must drop the blanket bounded-override wording"
    );
    assert!(
        !contract.contains("no launch-call increase remains"),
        "contract.md must drop the no-launch-call-increase wording"
    );
    assert!(
        !contract.contains("Raise a reviewer's turn budget"),
        "contract.md must drop the old raise-a-budget clause"
    );

    for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow)] {
        assert!(text.contains("only after its check passes"), "{label} must gate reviewers on a passing check");
        assert!(text.contains("coverage, and user decisions only"), "{label} must include user decisions in coordinator consolidation");
        assert!(text.contains("returns no verdict"), "{label} must give the review-coordinator no verdict");
        assert!(!text.contains("`spec-reviewer` on the security checklist"), "{label} must not route the security checklist to spec-reviewer");
    }
    assert_eq!(
        contract.matches("`security-reviewer` on the security checklist").count(),
        2,
        "contract.md must route both security-checklist mentions to security-reviewer"
    );
    assert_eq!(
        workflow.matches("`security-reviewer` on the security checklist").count(),
        1,
        "workflow.md must route its security-checklist mention to security-reviewer"
    );
    assert!(
        contract.contains("direct native `Agent` calls or background `rig role` shell jobs"),
        "contract.md must keep both fan-out paths"
    );
    assert!(
        !contract.contains("direct native `Agent` calls only"),
        "contract.md must drop the native-only fan-out wording"
    );
}

#[test]
fn workflow_documents_readiness_card_check_brief_and_native_waves() {
    let home = rig::harness::default_home();
    let workflow_path = home.join("playbooks").join("workflow.md");
    assert_asset_markdown(&workflow_path, CONTRACT_TOKENS);
    let workflow = read_asset(&home, "playbooks/workflow.md");

    assert!(
        workflow.contains("plan-readiness card of at most 12 lines"),
        "workflow.md must cap the plan-readiness card at 12 lines"
    );
    let anchor = workflow.find("plan-readiness card").expect("readiness card spec");
    let block_start = workflow[anchor..]
        .find("```text")
        .map(|offset| anchor + offset)
        .expect("fenced readiness card block");
    let after_open = block_start + "```text".len();
    let block_end = workflow[after_open..]
        .find("```")
        .map(|offset| after_open + offset)
        .expect("readiness card block close");
    let block = &workflow[block_start..block_end];
    let field_lines = block
        .lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            !trimmed.is_empty() && !trimmed.starts_with("```")
        })
        .count();
    assert_eq!(
        field_lines, 12,
        "readiness card template must have exactly 12 field lines, found {field_lines}"
    );
    let mut cursor = 0;
    for field in [
        "Goal: <one sentence>",
        "Scope: <what the change does>",
        "Requirements: <acceptance criterion id and requirement>",
        "Files: <each owned path: the change>",
        "Units and waits: <unit IDs, waits, and the Fan-out line>",
        "Routed playbooks: <playbook paths and skills>",
        "Defaults: <open decision and chosen default>",
        "Out of scope: <non-goals>",
        "Risks: <unverified assumptions and known limits>",
        "Checks: <done-when and routed check commands>",
        "Host: rig",
        "Budget: mode=<standard|focused>, children=<positive integer>, reviews=<positive integer>, corrections=<positive integer>, turns=<positive integer>, minutes=<positive integer>",
    ] {
        let found = block[cursor..]
            .find(field)
            .unwrap_or_else(|| panic!("readiness card missing field {field:?} in order"));
        cursor += found + field.len();
    }

    assert!(
        workflow.contains("plan-readiness card and a `Check:` line naming the `rig check-plan` gate result"),
        "workflow.md must carry the Check brief text"
    );
    assert!(
        workflow.contains("gate skipped: no backlog/"),
        "workflow.md must name the skipped-gate Check value"
    );
    assert!(
        workflow.contains("`max_turns` on the native `Agent` call or `--max-turns <n>` on `rig role`"),
        "workflow.md step 2 must name both path-specific budget flags"
    );
    assert!(
        workflow.contains("path-specific ceiling rule"),
        "workflow.md step 2 must reference the path-specific ceiling rule"
    );

    assert!(
        workflow.contains("direct native `Agent` calls in one response"),
        "workflow.md must fan out with direct native Agent calls"
    );
    assert_eq!(
        workflow.matches("or background `rig role` shell jobs").count(),
        2,
        "workflow.md must keep both fan-out paths in the sweep and build waves"
    );
    assert!(
        !workflow.contains("Run the waves as direct native calls:"),
        "workflow.md must drop the native-only build-wave wording"
    );
    assert!(workflow.contains("name 2 to 4 areas"), "workflow.md must use the name verb for areas");
    assert!(!workflow.contains("compute 2 to 4 areas"), "workflow.md must drop the compute placeholder verb");
    assert!(workflow.contains("one read-only `scout` per area"), "workflow.md must name the scout wave");
    assert!(workflow.contains("one `plan-critic` per lens"), "workflow.md must name the plan-critic wave");
    assert!(
        workflow.contains("No saved workflow or script orchestrates"),
        "workflow.md must exclude saved-workflow orchestration"
    );
    assert!(
        workflow.contains("spawn every ready unit's `implementer` in one message"),
        "workflow.md must name the implementer wave"
    );

    assert!(
        workflow.contains("resume the unit's implementer session with the accepted finding"),
        "workflow.md must resume the implementer session for a must-fix"
    );
    assert!(
        workflow.contains("resume the raising reviewer's session for the correction check with only the delta"),
        "workflow.md must resume the raising reviewer for the correction check"
    );
    assert!(
        workflow.contains("re-brief a fresh agent only when resume cannot run"),
        "workflow.md must make resume the first correction path"
    );

    for mark in [
        "`rig mark plan --task <TASK-id>`",
        "`rig mark plan-review --task <TASK-id>`",
        "`rig mark build --task <TASK-id>`",
        "`rig mark review --task <TASK-id>`",
        "`rig mark verify --task <TASK-id>`",
        "`rig mark commit --task <TASK-id>`",
    ] {
        assert!(workflow.contains(mark), "workflow.md must carry the stage mark command {mark}");
    }

    assert!(
        workflow.contains("read in place from `{{RIG_HOME}}`"),
        "workflow.md must keep the read-in-place rule"
    );
    assert!(workflow.contains("no remote sync"), "workflow.md must keep the no-sync rule");
}

#[test]
fn harness_notes_document_the_live_asset_owner_read_window() {
    let home = rig::harness::default_home();
    let contract = read_asset(&home, "contract.md");
    let harness_notes = read_asset(&home, "HARNESS.md");

    assert!(
        harness_notes.contains("waits for the owner's own read of the exact diff"),
        "HARNESS.md must require the owner read of the exact diff"
    );
    assert!(
        harness_notes.contains("before any product session relies on the edited asset"),
        "HARNESS.md must gate live-asset reliance on the owner read"
    );
    assert!(
        contract.contains("waits for the owner's own read of the exact diff"),
        "contract.md must require the owner read of the exact diff"
    );
    assert!(
        contract.contains("relies on the edited asset until that read"),
        "contract.md must gate live-asset reliance on the owner read"
    );

    assert!(
        harness_notes.contains("direct native `Agent` fan-out"),
        "HARNESS.md must name the native orchestration"
    );
    assert!(
        harness_notes.contains("direct native `Agent` fan-out in one message or background `rig role` shell jobs"),
        "HARNESS.md must keep both fan-out paths"
    );
    assert!(
        harness_notes.contains("Harness-home assets are read in place when a product session uses them"),
        "HARNESS.md must scope liveness to harness-home assets"
    );
    assert!(
        !harness_notes.contains("These assets are live: every `rig run`"),
        "HARNESS.md must drop the blanket liveness claim"
    );
    assert!(
        contract.contains("no product session (including interactive rig) relies on the edited asset until that read"),
        "contract.md must gate every product session on the owner read"
    );
    assert!(
        !contract.contains("no `rig run` or `rig role` session relies on the edited asset"),
        "contract.md must drop the rig-run/rig-role-only reliance scope"
    );
    assert!(
        harness_notes.contains("no separate fallback role"),
        "HARNESS.md must exclude a separate fallback role"
    );
    assert!(
        harness_notes.contains("tool-layer enforcement of read-only reviewer roles"),
        "HARNESS.md must keep disclaiming tool-layer read-only enforcement"
    );
    for path in [
        "harness/contract.md",
        "harness/HARNESS.md",
        "harness/agents/",
        "harness/playbooks/",
        "harness/skills/",
        "harness/templates/task.md",
        "src/cli.rs",
        "src/roles.rs",
        "docs/design.md",
        "docs/harness-engineering.md",
    ] {
        assert!(
            harness_notes.contains(&format!("`{path}`")),
            "HARNESS.md sensitive-path list must keep {path}"
        );
    }
}

#[test]
fn schema_two_scope_lock_preserves_legacy_and_pins_global_corrections() {
    let home = rig::harness::default_home();
    let contract = read_asset(&home, "contract.md");
    let workflow = read_asset(&home, "playbooks/workflow.md");

    for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow)] {
        for needle in [
            "`rig mark plan-review --task TASK-N --status ok --lock-scope`",
            "ring 0.17.14 SHA-256 over canonical Implementation Plan plus AC numbers/text",
            "Checkbox state, frontmatter, notes, and final summary are excluded",
            "Later marks and `next` reject drift without append, except `rig mark stop --task TASK-N --terminal`",
            "Schema 2 requires `scope` as exactly 64 lowercase hex characters; `resume` and `terminal` appear only as `true`",
            "Schema 1 rejects those keys and keeps its existing JSON bytes and transitions",
            "One global correction budget of two fail marks spans `plan-review`, `build`, `review`, and `verify`, including pre-lock history",
            "The second fail is recorded and stops `next`; later non-stop marks are rejected",
            "Locked status is accepted on those four phases",
            "Locked `build`/`review`/`verify` fails return only to `build`",
            "Post-lock `plan-review` fail is rejected",
            "Every locked skip is disabled and `commit` is terminal",
            "A plain locked `stop` takes neither `--skip` nor `--resume`",
            "A generic locked stop resumes only with a new mark of the pending phase, `--resume`, and an `Owner resume: <reason>` note",
            "Terminal, cap, and commit states cannot resume",
            "Schema-1-only tasks retain per-phase caps, verify branches, skips, and automatic stop read-through",
            "NextPayload adds skip-serialized `scoped`, `corrections`, `resume`, and `terminal` fields; legacy JSON keeps them absent",
        ] {
            assert!(text.contains(needle), "{label} schema-2 graph must carry {needle:?}");
        }
    }

    let lock_creation = "A schema-1 history creates the lock with `rig mark plan-review --task TASK-N --status ok --lock-scope`; only `--resume` and `--terminal` require an existing lock. Schema 1 records separately reject the `scope`, `resume`, and `terminal` keys.";
    assert!(contract.contains(lock_creation), "contract.md must distinguish schema-1 lock creation from schema-1 record-field rejection");
    assert!(!contract.contains("schema-1-only tasks reject those flags"), "contract.md must not say schema-1 history rejects --lock-scope");
}

#[test]
fn plan_gate_documents_host_budget_and_focused_sensitive_matching() {
    let home = rig::harness::default_home();
    let contract = read_asset(&home, "contract.md");
    let workflow = read_asset(&home, "playbooks/workflow.md");

    for (label, text) in [("contract.md", &contract), ("workflow.md", &workflow)] {
        for needle in [
            "When present, Host and Budget appear once each and together in the opening readiness card",
            "check-plan accepts exactly `Host: rig` and `Budget` keys in fixed order `mode,children,reviews,corrections,turns,minutes`",
            "The five numeric values are positive integers",
            "the graph turn sum must fit `Budget` turns",
            "`children >= reviews + corrections`",
            "Focused mode requires one graph unit, `children<=4`, `reviews=2`, `corrections<=1`, `turns<=40`, `minutes<=30`, and no sensitive graph file",
            "Standard mode and plans without `Host`/`Budget` keep legacy validation and do not load the sensitive list",
            "Focused sensitive loading uses the existing harness resolver and the exact `## Sensitive paths` section in `HARNESS.md`",
            "Matching is lexical: empty segments and `.` disappear, interior `..` is resolved",
            "absolute, empty, and parent-escape paths are refused only in focused matching",
            "directory entries match the directory and descendants",
            "Symlink and case-insensitive filesystem aliases remain UNVERIFIED limits",
        ] {
            assert!(text.contains(needle), "{label} plan gate must carry {needle:?}");
        }
    }
}
