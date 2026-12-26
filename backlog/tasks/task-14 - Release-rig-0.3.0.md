---
id: TASK-14
title: Release rig 0.3.0
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-26T15:34:11Z'
updated_date: '2026-12-26T15:44:19Z'
labels: []
dependencies: []
priority: high
type: chore
ordinal: 12000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Bump the rig package from 0.2.0 to 0.3.0 for the TASK-13 feature release, verify the metadata and binary, and land one local release commit. After the task handoff is complete, the owner has authorized pushing main to origin, including the four local commits already ahead. No tag, package, reinstall, fetch, pull, rebase, or force-push is included; a non-fast-forward rejection stops for new integration approval.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Cargo.toml, the rig package in Cargo.lock, and CHANGELOG.md identify version 0.3.0 with this task code; dependencies, Rust source, tests, and intentional older-version fixtures remain unchanged.
- [x] #2 cargo test --locked and cargo build --release --locked pass, target/release/rig --version prints rig 0.3.0, and the plan, diff, ledger, observation, Backlog, and sensitive-path checks pass.
- [x] #3 The complete release diff has a clean spec review, and the exact four owned files pass the staged-set assertion for one local release commit with this task id and an evidence-backed task record.
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Goal: Release rig 0.3.0 metadata for the TASK-13 feature, then push the current main under the owner's explicit current-turn authorization.
Scope: Cargo.toml, the rig package in Cargo.lock, CHANGELOG.md, and the CLI-managed TASK-14 record. After handoff, git push origin main includes 7bb7066, ab37177, 5e3504e, 0a0e972, and the new release commit.
Requirements: TASK-14 acceptance criteria 1-3. Use a minor bump because the release contains the TASK-13 feature; preserve dependencies, Rust source, tests, and intentional older-version fixtures.
Files: Cargo.toml package version; Cargo.lock rig package version; CHANGELOG.md TASK-14 entry under [Unreleased]; backlog/tasks/task-14 - Release-rig-0.3.0.md plan, evidence, and status.
Units and waits: R runs alone in the main session: metadata -> focused build check -> whole-diff spec review -> full verification -> handoff and one local commit -> owner-authorized push.
Routed playbooks: workflow.md, review.md, testing.md, docs.md, writing.md, observations.md. Vibe focused-work dispatch assigns one spec-reviewer; no other reviewer trigger applies to this metadata-only release.
Defaults: version 0.3.0. The initial patch interpretation was corrected after TASK-11 showed feature releases use minor versions. Push only after TASK-14 is Done and the release commit exists. No fetch is authorized, so remote state is UNVERIFIED; a non-fast-forward rejection stops for new integration approval.
Out of scope: Rust source, dependencies, tests, fixtures, docs other than CHANGELOG.md, sensitive paths, packages, installation, tags, fetch, pull, rebase, force-push, and unrelated formatting.
Risks: the push includes four existing local commits, explicitly covered by the owner's request. origin/main may have moved; Git must reject rather than overwrite it. Older-version installer fixtures and examples must remain unchanged. Repo-wide rustfmt drift is pre-existing and no Rust file changes.
Checks: exact version read-backs, cargo check --locked for the build phase, whole-diff spec review, then cargo test --locked, cargo build --release --locked, rig 0.3.0, plan/ledger/observation/Backlog/sensitive-path gates, and post-push HEAD == origin/main with no ahead commits.
Ledger marks: "rig mark plan --task TASK-14" is already recorded. After this review run "rig mark plan-review --task TASK-14 --status ok"; after step 2 run "rig mark build --task TASK-14"; after step 3 run "rig mark review --task TASK-14 --status ok"; after step 4 run "rig mark verify --task TASK-14 --status ok"; after step 5 run "rig mark commit --task TASK-14".

1. Change only the package version in Cargo.toml and the rig package entry in Cargo.lock from 0.2.0 to 0.3.0. Add this entry at the start of [Unreleased] in CHANGELOG.md: "### TASK-14 chore: release rig 0.3.0" with one bullet stating that package metadata advances from 0.2.0 to 0.3.0 for the TASK-13 interactive rendering feature release. Do not claim the push in the changelog before it happens.
2. Read the diff back. Confirm tests/install.rs, docs/knowledge.md, every Rust source file, dependency entries, and intentional older-version fixtures are unchanged. Run cargo check --locked and git diff --check as the focused build check, then record the build mark.
3. Review the complete four-file diff with spec-reviewer against a saved status and SHA-256 manifest. Judge every finding; keep corrections delta-scoped. No taste, docs, security, performance, test, or uiux reviewer is routed without a concrete trigger.
4. Run the full Done when command. Confirm target/release/rig --version prints exactly rig 0.3.0. Run git diff --check, rig ledger check, rig observe check, backlog doctor, and explicit empty diffs for every sensitive path and for Rust source, tests, and dependency entries. Save logs under ignored target/.
5. Read the finalization guide, run the retrospective and observation gate, and record review/verification evidence, the reached phase chain, and a final summary that does not claim the push through the Backlog CLI. Stage only the four owned files by explicit path and assert the exact staged set with test "$(git diff --cached --name-only | sort)" = "$(printf '%s\n' 'CHANGELOG.md' 'Cargo.lock' 'Cargo.toml' 'backlog/tasks/task-14 - Release-rig-0.3.0.md' | sort)". Check each acceptance criterion against that evidence and mark TASK-14 Done; then re-stage the CLI-updated record, rerun the same assertion, and create one local commit titled "TASK-14 chore: release rig 0.3.0" with the required Mistral Vibe trailer. Record the commit mark and read the commit back to prove its four-file set.
6. After the task handoff and local commit are complete, run git push origin main under the owner's explicit authorization. Verify git rev-parse HEAD equals git rev-parse origin/main, git log origin/main..main is empty, and no tracked worktree change remains. If the push is rejected as non-fast-forward or authentication fails, stop and report the exact obstacle; do not fetch, pull, rebase, force-push, or tag without a new explicit go-ahead.

Done when: export PATH="$HOME/.cargo/bin:$PATH"; cargo test --locked && cargo build --release --locked && test "$(target/release/rig --version)" = "rig 0.3.0" && target/release/rig check-plan TASK-14 && git diff --check && test -z "$(git status --short -- src tests)" && test -z "$(git status --short -- harness/contract.md harness/HARNESS.md harness/agents harness/playbooks harness/skills harness/templates/task.md src/cli.rs src/roles.rs docs/design.md docs/harness-engineering.md)" && target/release/rig ledger check && target/release/rig observe check && backlog doctor

### Graph

```rig-graph
R | files=Cargo.toml,Cargo.lock,CHANGELOG.md,backlog/tasks/task-14 - Release-rig-0.3.0.md | waits=none | check=export PATH="$HOME/.cargo/bin:$PATH"; cargo check --locked && rig check-plan TASK-14 | isolation=shared | turns=50
```

Fan-out: one unit, because the shared release version key and serial verify-commit-push handoffs leave no independent disjoint deliverable.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Plan review: spec-reviewer clean in round 1, 6/12 turns, with two minors and one user decision. Added all six rig mark commands and the src/tests plus sensitive-path checks to Done when. Correction review clean in 3 additional turns with no findings; revised plan SHA-256 8a7f96b6d48749956d435663f15aa76e4ec92d96399fcf0e6ff27bdf555fc340 and rig check-plan TASK-14 passes. Settled option (a): close TASK-14 before push and report the push outcome only in the session report, with no second commit or push. No other reviewer is routed for this metadata-only release under the Vibe focused-work dispatch.

Build: changed only Cargo.toml package version, the rig package version in Cargo.lock, and added the TASK-14 changelog entry. Read-back diff shows no dependency, Rust source, test, fixture, docs/knowledge.md, or sensitive-path change. cargo check --locked exited 0 and checked rig v0.3.0; log is target/TASK-14-cargo-check.log. git diff --check and empty src/tests/sensitive-path status checks pass.

Diff review: spec-reviewer clean, 8/20 turns, with all four review-manifest hashes verified and no must-fix. Its minor identified the untracked .rig/ staging hazard; plan step 5 now requires explicit-path staging and an exact sorted four-file staged-set assertion before commit. Product-file hashes are unchanged. Settled the .gitignore user decision as option (a): leave .gitignore unchanged in this release, rely on explicit staging and the staged-set assertion, and record the ignore gap separately during retrospective rather than expanding the requested release or creating an unrequested task. Full verification remains pending.

Finalization plan correction: the original AC3 required a commit before the tracker could close, so its evidence was circular. AC3 now names the pre-commit proof directly: clean spec review plus the exact four owned files passing the staged-set assertion for one local release commit with this task id and an evidence-backed record. Scope is unchanged. Plan step 5 now stages and asserts before checking ACs, then re-stages the CLI-updated record, reruns the assertion, commits, and reads the commit back. The actual four-file commit remains mandatory.

Verification: the exact Done-when command exited 0 in target/TASK-14-done-when.log. Full suite: 301 passed, 0 failed across 19 suites. cargo build --release --locked compiled rig v0.3.0 and finished in 7.33s. target/release/rig --version and rig info print rig 0.3.0. Plan gate, git diff --check, empty src/tests and sensitive-path checks, ledger check, observation check, and backlog doctor all pass; logs contain no warnings.

Diff review: spec-reviewer clean in the original review, 8/20 turns. The staging-hazard correction review was clean in 3 additional turns and validated the exact staged-set assertion against empty, .rig/-containing, and exact-four inputs. The final AC3 circularity correction review was clean in 3 additional turns with no must-fix or minor; reviewed record SHA-256 before these handoff notes was 5a490ab37632a77148853b24bb50fbf6db813a9467fb9adb7786c1d7dee07d09. Product files remained byte-identical throughout both correction rounds.

Retrospective: the version target was corrected from patch to minor before product edits using the TASK-11 feature-release precedent. The staging hazard now has a machine assertion. The AC3 circularity was fixed before the verify mark without dropping the actual commit or read-back requirement. Fixed corrections need no observation. .gitignore remains unchanged; the separate ignore gap is recorded at observations/local/20261226T154121Z-ignore-the-project-ledger-to-prevent-accidental-commits.md. Queue: 7 open, 0 parked, 0 unreadable; review due: no. The automatic-upgrade pass follows the main commit. Phases: plan -> plan-review -> build -> review -> verify -> commit
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Bumped rig package metadata from 0.2.0 to 0.3.0 and added the TASK-14 changelog entry for the TASK-13 interactive rendering feature. Verified 301 locked tests across 19 suites, the locked release build, exact rig 0.3.0 read-backs, clean plan and diff reviews, and all final gates. The release is ready for its single exact-four-file local commit and the owner-authorized push. No tag, package, or reinstall is included; the push outcome is reported in the session.
<!-- SECTION:FINAL_SUMMARY:END -->
