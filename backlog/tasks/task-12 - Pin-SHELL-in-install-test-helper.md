---
id: TASK-12
title: Pin SHELL in install test helper
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-26T14:34:32Z'
updated_date: '2026-12-26T14:37:04Z'
labels: []
dependencies: []
priority: low
type: task
ordinal: 10000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Automatic upgrade from observations/20261226T014315Z-install-test-depends-on-ambient-shell.md. On release commit 7bb7066, the focused install test exited 101 with ambient SHELL=/bin/fish at tests/install.rs:132 because install.sh emitted fish_add_path while the test expected an export line. Pin the shared helper default shell and preserve explicit per-test overrides. This is test-only and changes no installer behavior.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 run_install defaults SHELL to /bin/bash while extra_env overrides still work, proven by focused tests with ambient bash and fish shells.
- [x] #2 SHELL=/bin/fish cargo test --locked and cargo test --locked both pass after the helper edit.
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
```text
Goal: Make the install tests independent of the caller's ambient SHELL.
Scope: Add one default SHELL env in run_install and preserve every explicit extra_env override.
Requirements: TASK-12 acceptance criteria 1-2 and the reproduced ambient-fish regression.
Files: tests/install.rs: default run_install to SHELL=/bin/bash before the extra_env loop; the Backlog record is CLI-managed run metadata.
Units and waits: A runs alone; reproduced failure -> helper edit -> focused checks -> full checks -> upgrade commit -> observation resolution.
Routed playbooks: harness/playbooks/workflow.md, testing.md, writing.md, observations.md, review.md.
Defaults: use /bin/bash for the existing export-line assertion; apply extra_env afterward so fish and other explicit overrides still win.
Out of scope: install.sh, product source, version fixtures, other TASK-8 residuals, tagging, and pushing.
Risks: a default placed after extra_env would break the explicit fish test; the plan places it before the loop and runs that test with ambient bash.
Checks: focused ambient-fish and ambient-bash regressions, the explicit fish override, both full-suite shell environments, and git diff --check.
```

1. In `run_install` in `tests/install.rs`, add `.env("SHELL", "/bin/bash")` to the existing command chain before `.env("HOME", root.join("home"))` and before the `extra_env` loop. Change no test expectation and no installer or product file. Read back the one-hunk diff.
2. Run the original focused test with ambient `SHELL=/bin/fish` and with ambient `SHELL=/bin/bash`. The fish run failed before the edit at `tests/install.rs:132` with exit 101; both must pass after it. Run `fish_shell_uses_single_quoted_add_path_and_prints_source_next_step` with ambient `SHELL=/bin/bash` to prove its explicit `/usr/bin/fish` override still wins.
3. Run the full suite with ambient `SHELL=/bin/fish` and with the normal shell using `cargo test --locked`. Run `git diff --check` and `rig check-plan TASK-12`. This one-file, one-line test-only change uses the single-file exemption, so plan-review and diff review are skipped and no security route applies.
4. Record the evidence, check both acceptance criteria, write the final summary and phase chain, and mark TASK-12 Done. Commit `tests/install.rs` and its CLI-managed Backlog record as `TASK-12 test: pin install helper shell`.
5. Resolve `20261226T014315Z-install-test-depends-on-ambient-shell` as done with the upgrade commit hash and `--archive`. Run `rig observe check`, then commit only the observation resolution move as `TASK-12 chore: resolve install shell observation`. Create no tag and perform no push.

Done when: export PATH="$HOME/.cargo/bin:$PATH"; SHELL=/bin/fish cargo test --locked --test install install_from_local_tarball_verifies_selected_line_and_installs_both_paths -- --exact && SHELL=/bin/bash cargo test --locked --test install install_from_local_tarball_verifies_selected_line_and_installs_both_paths -- --exact && SHELL=/bin/bash cargo test --locked --test install fish_shell_uses_single_quoted_add_path_and_prints_source_next_step -- --exact && SHELL=/bin/fish cargo test --locked && cargo test --locked && git diff --check

### Graph

```rig-graph
A | files=tests/install.rs | waits=none | check=export PATH="$HOME/.cargo/bin:$PATH"; SHELL=/bin/fish cargo test --locked --test install install_from_local_tarball_verifies_selected_line_and_installs_both_paths -- --exact && SHELL=/bin/bash cargo test --locked --test install fish_shell_uses_single_quoted_add_path_and_prints_source_next_step -- --exact | isolation=shared | turns=30
```

Fan-out: one unit, because one shared helper default covers every install-test call site and no disjoint file unit exists.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Verification: before the edit, target/TASK-12-ambient-shell-before.log records the original focused test exiting 101 with ambient SHELL=/bin/fish at tests/install.rs:132 because the output contained fish_add_path instead of the expected export line. After the one-line helper edit, the original focused test passes with ambient fish and ambient bash, and fish_shell_uses_single_quoted_add_path_and_prints_source_next_step passes with ambient bash, proving the explicit fish override still wins. The complete target/TASK-12-verify.sh rerun exited 0; target/TASK-12-final-verify-retry.log contains three focused results and two full-suite results of 294 passed across 19 suites with 0 failed each. The initial complete run target/TASK-12-final-verify.log passed the full fish suite but hit the pre-existing subagent timing flake at tests/subagent.rs:467 during the normal full suite; the isolated normal test passed in target/TASK-12-subagent-isolated-normal.log and the complete rerun passed without any unrelated test edit. git diff --check and rig check-plan TASK-12 exit 0. Review: not run under the single-file exemption for one file with one inserted line; no security route applies. Retrospective: this change resolves the existing ambient-SHELL observation after the upgrade commit; no new observation is needed. Skipped: plan-review and review under the single-file exemption. Phases: plan -> build -> verify -> commit
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Pinned run_install to SHELL=/bin/bash before applying extra_env, so the install tests no longer depend on the caller's shell and explicit fish overrides still work. The original regression failed with ambient fish before the edit and now passes under ambient fish and bash. Both full-suite environments pass with 294 tests across 19 suites each. The change is one inserted line in tests/install.rs and uses the single-file review exemption. The initial unrelated subagent flake passed in isolation and in the complete rerun; its test was not changed.
<!-- SECTION:FINAL_SUMMARY:END -->
