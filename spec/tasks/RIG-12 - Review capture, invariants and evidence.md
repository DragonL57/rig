---
id: RIG-12
title: Review capture, invariants and evidence
status: Done
created_date: 2027-01-02
updated_date: 2027-01-02
---

## Description
Revise rig's workflow and rules so a reviewer can answer why a change exists, how it should
behave, which standing invariants apply, what tradeoffs the author and agents made and what
evidence shows the result works. Follow `DECISION-8` without adding a tool, mode, approval
prompt, exit code or `--json` event.

## Acceptance Criteria
- [x] #1 `rig spec validate` requires Scope, Provenance and Owner beside Checked by on every rule and rejects rules out of id order within a prefix group; check: `cargo test -p server --lib spec::validate::tests` and `cargo run --quiet --locked --offline --bin rig -- spec validate`
- [x] #2 Each task records decisions with outcomes and sources and pairs acceptance criteria with evidence; `rig spec validate` rejects a task missing `## Decisions`; check: `cargo test -p server --lib spec::validate::tests` and `cargo run --quiet --locked --offline --bin rig -- spec validate`
- [x] #3 `apps/server/src/context/workflow.md` tells the model to capture corrections and decisions during the run, makes stage 5 adversarial with recorded disagreements, and keeps human skim/settle/reopen, with no hard gate; check: `cargo test -p server --lib context::tests`
- [x] #4 The `<spec_data>` pointer carries the whole `## Rules` section without truncation; check: `cargo test -p server --lib context::spec::tests`
- [x] #5 `scripts/check` has a `spec` check running `rig spec validate`, emitted for `--all`, `--only spec` and changed `spec/` paths outside `--fast`; check: `sh scripts/checks/check_test.sh`
- [x] #6 CI runs `scripts/check --only spec` and `AGENTS.md` documents the `spec` check; check: `rg -n 'scripts/check --only spec' .github/workflows/ci.yml && rg -n 'spec.*spec validate' AGENTS.md`
- [x] #7 Spec drift is fixed: `spec/ARCHITECTURE.md` drops `status: draft`, H7-MAP is ordered with the other rules, and H5-VERIFY, H7-MAP and H9-GUARD name the checks that run; check: `cargo run --quiet --locked --offline --bin rig -- spec validate`
- [x] #8 `README.md`, `CHANGELOG.md`, `docs/usage.md` and `docs/agents.md` describe the revised workflow, invariants and `spec` check; check: `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all`

## Decisions
- Keep the strict loop as guidance with no hard gate, tool or approval prompt: decided | agent argument
- Shadow-mode comparison before promoting new deterministic invariants: follow-up | agent argument
- Raise the spec pointer caps so the enlarged rules section is not truncated: decided | failed check

## Touched rules
- H2-CONTEXT
- H4-PHASES
- H5-VERIFY
- H6-STAGES
- H7-MAP
- H8-CTX
- H9-GUARD
- L5-TEST
- M1-SINGLE

Changing a rule's meaning, adding a layer or breaking a contract requires a decision file under
`spec/decisions/` and an edit to `spec/ARCHITECTURE.md` before the code changes.

## Evidence
- #1 `cargo test -p server --lib spec::validate::tests`: 40 passed, including `a_rule_without_an_owner_is_reported` and `out_of_order_rules_in_a_group_are_reported`.
- #1 `cargo run --quiet --locked --offline --bin rig -- spec validate`: `spec ok` with all 17 rules carrying Scope, Provenance and Owner.
- #2 `cargo test -p server --lib spec::validate::tests`: 40 passed, including `a_task_without_decisions_is_reported`, `a_weak_decisions_line_is_reported` and `evidence_for_every_numbered_criterion_is_required`.
- #3 `cargo test -p server --lib context::tests`: 22 passed, including `the_workflow_captures_corrections_and_records_adversarial_disagreements`.
- #4 `cargo test -p server --lib context::spec::tests`: passed, including `a_full_rules_section_with_seventeen_long_rules_is_not_truncated`.
- #5 `sh scripts/checks/check_test.sh`: `check-test: all passed`, including `a spec file`, `a spec file gone`, `a spec file, fast`, `only the spec check` and `check --list names the spec check`.
- #6 `rg -n 'scripts/check --only spec' .github/workflows/ci.yml && rg -n 'spec.*spec validate' AGENTS.md`: CI line 61 and `AGENTS.md:132`.
- #7 `cargo run --quiet --locked --offline --bin rig -- spec validate`: `spec ok` with `status: draft` gone, H7-MAP in order, and drift-free commands.
- #8 `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all`: 16 passed in 259s, including `spec`, `test`, `size` (7,545,744 B release rig, under the 10 MiB cap), `check-test`, `skill` and `mdlinks`.

## Final Summary
Followed `DECISION-8`: task records now carry decisions and criterion-paired evidence, every rule in `spec/ARCHITECTURE.md` carries Scope, Provenance and Owner, the standing workflow captures mid-run corrections and adversarial disagreements, the `spec_data` pointer carries the whole rules section, and `scripts/check --only spec` validates `spec/` in CI. No tool, mode, approval prompt, exit code or `--json` event was added, and `SCHEMA` stays 9.
