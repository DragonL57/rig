#[path = "support/asset_checks.rs"]
mod asset_checks;

use std::path::PathBuf;

use rig::harness::default_home;

const OWNED: &[&str] = &["review.md", "parallel.md", "reviewing.md"];

fn playbook(name: &str) -> (PathBuf, String) {
    let path = default_home().join("playbooks").join(name);
    let text = asset_checks::assert_asset_markdown(&path, &["{{RIG_HOME}}"]);
    (path, text)
}

fn review() -> String {
    playbook("review.md").1
}

fn parallel() -> String {
    playbook("parallel.md").1
}

fn reviewing() -> String {
    playbook("reviewing.md").1
}

fn pos(text: &str, needle: &str, what: &str) -> usize {
    text.find(needle)
        .unwrap_or_else(|| panic!("missing {what}: expected to find {needle:?}"))
}

#[test]
fn review_splits_plan_and_diff_routes_and_assigns_s_rules() {
    let text = review();
    for needle in [
        "The orchestrator chooses the reviewers from the diff or plan",
        "A diff review above the single-file exemption always owes `spec-reviewer` and `taste-reviewer` in parallel",
        "A plan review always owes `spec-reviewer` and adds `taste-reviewer` only for an architecture sketch or user-visible code-shape choice",
        "the security bullet sends to `security-reviewer`",
        "`security-reviewer` on the security checklist",
        "`performance-reviewer` only when the plan routes `{{RIG_HOME}}/playbooks/performance.md`",
        "`spec-reviewer` owns S1-S6",
        "`security-reviewer` owns S7",
        "`performance-reviewer` owns S8",
    ] {
        assert!(
            text.contains(needle),
            "review.md routing must carry {needle:?}"
        );
    }
}

#[test]
fn brief_template_orders_readiness_card_and_check() {
    let text = review();
    let section = text
        .split("## Brief template")
        .nth(1)
        .unwrap_or_else(|| panic!("review.md must keep a Brief template section"));
    let template = section
        .split("```")
        .nth(1)
        .unwrap_or_else(|| panic!("review.md Brief template must keep its fenced block"));
    let task = pos(template, "Task and specification:", "the Task and specification line");
    let card = pos(template, "Plan-readiness card:", "the Plan-readiness card line");
    let check = pos(
        template,
        "Check: <command> -> exit <code>: <result line>",
        "the Check line",
    );
    let evidence = pos(template, "Existing evidence:", "the Existing evidence line");
    assert!(
        task < card && card < check && check < evidence,
        "template order must be Task and specification, Plan-readiness card, Check, Existing evidence"
    );
}

#[test]
fn reviewer_launch_gates_on_post_last_edit_exit_zero_evidence() {
    let text = review();
    for needle in [
        "captures the pre-launch baseline",
        "launch commit SHA",
        "per-file sha256 manifest",
        "git status --porcelain",
        "and in both cases the pre-launch `git status --porcelain` listing",
        "runs or independently verifies the post-last-edit check",
        "exit 0 after the last edit",
        "compares the implementer's certification block with the owned files and the recorded `Check:` line",
        "returns the change to build",
        "model-reported success alone is insufficient",
        "Reviewers launch only after that check passes",
    ] {
        assert!(
            text.contains(needle),
            "review.md reviewer gate must carry {needle:?}"
        );
    }
}

#[test]
fn review_budgets_keep_numbers_and_ceiling_semantics() {
    let text = review();
    for needle in [
        "12 turns for a plan review",
        "20 for ordinary reviews",
        "30 for interface review",
        "8 for a correction check",
        "Lower budgets freely",
        "an above-ceiling request is clamped to the ceiling",
        "an owner card-ceiling edit",
        "keeps its existing request/default raise path",
        "unclamped CLI override",
        "wins over the card value",
        "at or below an explicit ceiling",
        "does not clamp, reject, or enforce an increase",
        "the role card's `model:`, then the request's `model`, then the parent model",
        "`rig role --model` wins over the card model",
        "the orchestrator reports the requested and effective budgets in the run's report",
        "a real increase above that explicit ceiling needs an owner card-ceiling edit",
    ] {
        assert!(
            text.contains(needle),
            "review.md step 3 must carry {needle:?}"
        );
    }
    for banned in [
        "double the budget once",
        "second increase",
        "budget stop",
        "automatically reports the clamp",
        "no launch-call increase exists",
    ] {
        assert!(
            !text.contains(banned),
            "review.md step 3 must not carry the old overclaim {banned:?}"
        );
    }
}

#[test]
fn reviewer_fallback_relaunches_same_role_with_explicit_model() {
    let text = review();
    assert!(
        text.contains("## When a reviewer cannot run"),
        "review.md must keep the fallback section"
    );
    for banned in [
        "fallback-runner",
        "max_turns: 60",
        "agent definition verbatim",
        "within the step 3 ceiling",
    ] {
        assert!(
            !text.contains(banned),
            "review.md must not carry the old fallback paragraph token {banned:?}"
        );
    }
    for needle in [
        "relaunch the same failed role with the same brief and card",
        "under the step 3 rule for that path",
        "so pass the CLI value at or below that ceiling",
        "an explicit different model when the role's card names no `model:`",
        "keeps role-pin precedence",
        "a fresh `rig role --model <model>`",
        "whose CLI override wins over the card model in `src/roles.rs::run_role`",
        "Report every substitution as a defect",
    ] {
        assert!(
            text.contains(needle),
            "review.md fallback must carry {needle:?}"
        );
    }
}

#[test]
fn parallel_fans_out_native_scout_planner_implementer_reviewer_waves() {
    let text = parallel();
    for needle in [
        "`scout`",
        "rig role scout --brief <file> --out <file.json>",
        "`planner`",
        "`plan-critic`",
        "synthesizes the merged plan",
        "wait-ordered waves",
        "test-first `implementer`",
        "after a unit's check passes",
        "workflow steps 3, 4, and 5 for build, review, and global verification",
        "step 3's brief covers the rest",
        "background `Agent` calls",
        "rig role",
        "RIG_MAX_SUBAGENTS",
        "disjoint files",
        "Verify the fan-out globally",
        "400-line cap",
    ] {
        assert!(
            text.contains(needle),
            "parallel.md fan-out must carry {needle:?}"
        );
    }
    for banned in [
        "SubagentWorkflow",
        "plan-swarm",
        "build-review",
        "saved workflow",
        "saved scheduler",
    ] {
        assert!(
            !text.contains(banned),
            "parallel.md must name no saved-scheduler token {banned:?}"
        );
    }
}

#[test]
fn review_coordinator_consolidates_without_verdict() {
    let text = parallel();
    for needle in [
        "one `review-coordinator` consolidates duplicates, conflicts, findings, coverage, and user decisions",
        "it returns no verdict and accepts no finding",
        "the orchestrator computes the verdict and states the decision",
    ] {
        assert!(
            text.contains(needle),
            "parallel.md coordination must carry {needle:?}"
        );
    }
}

#[test]
fn reviewing_routes_and_corrections_resume_first() {
    let text = reviewing();
    for needle in [
        "A diff review above the single-file exemption always owes `spec-reviewer` and `taste-reviewer` in parallel",
        "A plan review always owes `spec-reviewer` and adds `taste-reviewer` only for an architecture sketch or user-visible code-shape choice",
        "adds `security-reviewer`",
        "or when tests or test infrastructure changed",
        "`performance-reviewer` is owed when the plan routes `{{RIG_HOME}}/playbooks/performance.md`",
        "A correction check resumes the raising reviewer first",
        "Native resume is limited to a finished child in the same manager and role",
        "a `rig role` subprocess or a lost record gets a fresh full brief instead, reported as a fallback",
        "relaunches the same failed role with the same brief, card, and budget",
        "an explicit different model when the role is model-less",
        "keeps role-pin precedence",
        "a fresh `rig role --model <model>`",
        "whose CLI override wins over the card model in `src/roles.rs::run_role`",
        "Report every substitution as a defect",
    ] {
        assert!(text.contains(needle), "reviewing.md must carry {needle:?}");
    }
}

#[test]
fn owned_playbooks_carry_no_legacy_tokens() {
    for name in OWNED {
        let (path, text) = playbook(name);
        for banned in [
            "fallback-runner",
            "Resolve blockers and proceed",
            "Write the invariants as failing tests",
            "Hand off to the implementer",
            "Hand off the session state",
            "Learn and commit once",
            "rig mark proceed",
            "rig mark invariants",
            "rig mark dispatch",
            "rig mark handoff",
            "workflow step 9",
        ] {
            assert!(
                !text.contains(banned),
                "{}: must not carry legacy token {banned:?}",
                path.display()
            );
        }
    }
}

#[test]
fn regression_pins_cover_resume_routing_and_moment_count() {
    let review_text = review();
    for needle in [
        "resume the reviewers that raised it with only that delta when native resume exists",
        "a `rig role` subprocess or a lost record gets a fresh full brief instead, reported as a fallback",
        "`Check:` with the actual `rig check-plan <TASK-id>` gate result",
        "a diff review carries the implementer's recorded `Check:` line from its certification block",
    ] {
        assert!(
            review_text.contains(needle),
            "review.md must keep the regression pin {needle:?}"
        );
    }
    assert!(
        parallel().contains("Four moments carry the work"),
        "parallel.md must keep the Four moments count"
    );
}

#[test]
fn owned_playbooks_keep_the_400_line_cap() {
    assert!(
        review().contains("400-line cap"),
        "review.md must keep the 400-line cap"
    );
    assert!(
        parallel().contains("400-line cap"),
        "parallel.md must keep the 400-line cap"
    );
    assert!(
        reviewing().contains("E1 Read at most 400 changed lines"),
        "reviewing.md must keep E1's 400-line cap"
    );
}

fn asset_text(relative: &str) -> String {
    let path = default_home().join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[test]
fn focused_review_pairs_plan_and_whole_diff_spec_with_one_delta_correction() {
    let texts = [
        ("contract.md", asset_text("contract.md")),
        ("workflow.md", asset_text("playbooks/workflow.md")),
        ("review.md", review()),
        ("reviewing.md", reviewing()),
    ];

    for (label, text) in &texts {
        for needle in [
            "Focused review requires one plan spec-reviewer and one whole-diff spec-reviewer",
            "Add `test-reviewer`, `docs-reviewer`, `security-reviewer`, `performance-reviewer`, `taste-reviewer`, and `uiux-reviewer` only for a concrete role trigger",
            "Allow at most one correction re-review of only the changed delta and affected evidence",
            "Unchanged packets and approvals remain valid while their hashes are unchanged",
            "This is separate from the schema-2 global two-fail budget; the focused `corrections<=1` allowance is one delta re-review, not two fails",
        ] {
            assert!(text.contains(needle), "{label} focused review must carry {needle:?}");
        }
    }
}

#[test]
fn focused_overflow_uses_standard_gates_without_role_multiplication() {
    let texts = [
        ("contract.md", asset_text("contract.md")),
        ("workflow.md", asset_text("playbooks/workflow.md")),
        ("review.md", review()),
        ("reviewing.md", reviewing()),
    ];

    for (label, text) in &texts {
        for needle in [
            "Sensitive paths, multiple behaviors, diffs over 400 lines, or budget excess use standard gates unless the owner approves another path in the current turn",
            "Above 400 lines, reduce or split by behavior; never multiply roles to cover overflow and never create follow-up tasks automatically",
            "Stop for an owner scope decision when it cannot fit",
        ] {
            assert!(text.contains(needle), "{label} focused overflow must carry {needle:?}");
        }
    }
}
