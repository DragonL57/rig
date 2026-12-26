---
id: TASK-11
title: Release rig 0.2.0 and install it locally
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-26T14:18:31Z'
updated_date: '2026-12-26T14:33:27Z'
labels: []
dependencies: []
priority: high
type: chore
ordinal: 9000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Fetch and pull found no upstream updates. Build and package rig 0.2.0 for Linux x86_64, verify the release through install.sh, and install it under /home/thelong/.local so this PC uses the new binary and harness. Keep artifacts in ignored target/release-package/. No tag or push is included.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Cargo.toml, the rig package in Cargo.lock, and CHANGELOG.md identify version 0.2.0 with this task code; intentional 0.1.0 installer fixtures remain unchanged.
- [x] #2 cargo test --locked and cargo build --release --locked pass, and target/release/rig --version prints rig 0.2.0.
- [x] #3 The native x86_64-unknown-linux-gnu tarball and SHA256SUMS are retained under target/release-package/v0.2.0/, and checksum plus install.sh validation pass.
- [x] #4 /home/thelong/.local/bin/rig --version prints rig 0.2.0, rig info reports /home/thelong/.local/share/rig/harness, and the installed binary matches the packaged binary.
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
```text
Goal: Release and install rig 0.2.0 on this Linux x86_64 PC after fetch and pull found no updates.
Scope: Bump package metadata, record the release, build and checksum the native tarball, then install through install.sh.
Requirements: TASK-11 acceptance criteria 1-4; preserve the intentional 0.1.0 installer fixtures.
Files: Cargo.toml: package version 0.2.0; Cargo.lock: rig package version 0.2.0; CHANGELOG.md: TASK-11 entry under [Unreleased]; backlog/tasks/task-11 - Release-rig-0.2.0-and-install-it-locally.md: CLI-managed plan, status, and evidence.
Units and waits: R runs alone; metadata -> test/build -> package -> install-check -> local install because each step consumes the previous artifact.
Routed playbooks: harness/playbooks/workflow.md, parallel.md, review.md, testing.md, docs.md, writing.md, observations.md.
Defaults: version 0.2.0; native x86_64-unknown-linux-gnu only; ignored target/release-package/; install to ~/.local with RIG_NO_MODIFY_PATH=1; no tag or push.
Out of scope: Rust source changes, dependency changes, test fixture edits, unrelated formatting, other targets, tagging, and pushing.
Risks: installation replaces the existing binary and harness; back them up under target/release-package/v0.2.0/pre-install/; repo-wide rustfmt drift is pre-existing and no Rust files change.
Checks: the Done when command below plus target/release/rig check-plan TASK-11, git diff --check, and installed binary/harness read-backs.
```

1. Change only the package version in `Cargo.toml` and the `rig` package entry in `Cargo.lock` from `0.1.0` to `0.2.0`. Add `### TASK-11 chore: release rig 0.2.0` at the start of `[Unreleased]` in `CHANGELOG.md`, naming the 0.2.0 metadata and native package. Read the diff back and confirm `tests/install.rs` and the `docs/knowledge.md` examples remain unchanged.
2. Run `cargo test --locked` and `cargo build --release --locked` with `$HOME/.cargo/bin` on PATH. Confirm `target/release/rig --version` prints exactly `rig 0.2.0` and `target/release/rig check-plan TASK-11` exits 0.
3. Create `target/release-package/v0.2.0/rig-0.2.0-x86_64-unknown-linux-gnu/` with `target/release/rig` as `rig` and the repository `harness/` beside it. From inside `target/release-package/v0.2.0/`, tar with `-C` into that directory so members have no `./` prefix, and write `SHA256SUMS` with the bare tarball filename. Run `sha256sum -c SHA256SUMS` from that directory and inspect the tar members for absolute, `./`-prefixed, or `..` paths.
4. Validate the tarball through `install.sh` into ignored `target/release-package/v0.2.0/install-check` with an explicit `RIG_INSTALL_DIR=/home/thelong/coding/rig/target/release-package/v0.2.0/install-check`, plus `RIG_DOWNLOAD_BASE=file:///home/thelong/coding/rig/target/release-package`, `RIG_VERSION=0.2.0`, and `RIG_NO_MODIFY_PATH=1`. Verify that binary and harness before any real install. Back up the current `~/.local/bin/rig` and `~/.local/share/rig/harness` under `target/release-package/v0.2.0/pre-install/`, then run the same installer with `RIG_INSTALL_DIR` unset so it uses the default `$HOME/.local` install root. Verify the installed version, `env -u RIG_HOME rig info` harness home, binary equality with the tar member, and harness equality with the repository.
5. Review the whole tracked diff with `spec-reviewer`. Run the final global checks, including `git diff --check`, `target/release/rig observe check`, and `backlog doctor`; record the review and verification evidence in TASK-11 through the Backlog CLI.
6. Check each acceptance criterion against its evidence, run the retrospective and automatic-upgrade gate, write the final summary and reached phase chain, and mark TASK-11 Done. Land only the TASK-11 Backlog file, `Cargo.toml`, `Cargo.lock`, and `CHANGELOG.md` as one local commit titled `TASK-11 chore: release rig 0.2.0`. Keep the tarball, checksums, backups, and install-check under ignored `target/`; create no tag and perform no push.

Done when: export PATH="$HOME/.cargo/bin:$PATH"; cargo test --locked && cargo build --release --locked && test "$(target/release/rig --version)" = "rig 0.2.0" && target/release/rig check-plan TASK-11 && (cd target/release-package/v0.2.0 && sha256sum -c SHA256SUMS) && test "$(/home/thelong/.local/bin/rig --version)" = "rig 0.2.0" && env -u RIG_HOME /home/thelong/.local/bin/rig info | grep -F 'harness home: /home/thelong/.local/share/rig/harness' && tar -xOf target/release-package/v0.2.0/rig-0.2.0-x86_64-unknown-linux-gnu.tar.gz rig-0.2.0-x86_64-unknown-linux-gnu/rig | cmp - /home/thelong/.local/bin/rig && diff -qr harness /home/thelong/.local/share/rig/harness

### Graph

```rig-graph
R | files=Cargo.toml,Cargo.lock,CHANGELOG.md,backlog/tasks/task-11 - Release-rig-0.2.0-and-install-it-locally.md | waits=none | check=export PATH="$HOME/.cargo/bin:$PATH"; cargo test --locked && cargo build --release --locked && target/release/rig check-plan TASK-11 | isolation=shared | turns=50
```

Fan-out: one unit, because the shared release version key and serial artifact handoffs leave no disjoint file unit.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Plan review round 1: spec-reviewer changes needed, 8 of 12 turns, timed-out commands none; wall-clock minutes UNVERIFIED. Named Vibe child result: completed; steps 8; cost_usd UNVERIFIED; trajectory UNVERIFIED; submission is the review report in this session; no rig-role JSON result exists. Finding: install-check could hit the real home because RIG_INSTALL_DIR was only implicit; fixed with an explicit isolated RIG_INSTALL_DIR before the backup and real install. Finding: taste-reviewer was omitted; rejected because /home/thelong/coding/agent-state/vibe/HARNESS.md Vibe dispatch scope takes precedence over broader review wording and assigns focused work one whole-diff spec-reviewer, adding taste only for a concrete trigger; this metadata release has no architecture sketch or user-visible code-shape choice. Minor owned-file coverage: fixed in the card and graph. Minor bare tar and checksum names: fixed. Minor RIG_HOME-dependent info check: fixed with env -u RIG_HOME. User decision on backups: kept the pre-install backup under ignored target/release-package/v0.2.0/pre-install/; the owner could instead say to drop it to avoid the extra step and disk copies.

Plan review round 2: spec-reviewer clean, 3 of 8 turns, timed-out commands none; wall-clock minutes UNVERIFIED. Named Vibe child result: completed; steps 3; cost_usd UNVERIFIED; trajectory UNVERIFIED; submission is the correction report in this session; no rig-role JSON result exists. The report covers HEAD 63e337c plus the round-2 TASK-11 plan delta. All round-1 findings are fixed or settled, with no open must-fix, minor, or user decision. target/release/rig check-plan TASK-11 exits 0 after the corrections. The two-round plan-review budget is reached; no third verdict round will run.

Build evidence: the main session wrote the single release unit; no implementer or parallel unit was used because Cargo.toml, Cargo.lock, and CHANGELOG.md share one release version key. Launch HEAD was 63e337c486306ce8d567b95d5d230039ee368c92. Product edits are limited to the package version in Cargo.toml, the rig package version in Cargo.lock, and the TASK-11 entry under [Unreleased] in CHANGELOG.md. tests/install.rs and docs/knowledge.md are unchanged; no Rust source, dependency, or fixture changed. cargo test --locked exited 0 with 294 passed across 19 suites and 0 failed; full log is target/TASK-11-cargo-test.log. cargo build --release --locked exited 0, compiled rig v0.2.0, and finished the release profile in 8.98s; log is target/TASK-11-cargo-build.log. target/release/rig --version printed rig 0.2.0 and target/release/rig check-plan TASK-11 exited 0 with TASK-11: plan gate passes. The build mark is recorded.

Diff review: spec-reviewer clean, 3 of 20 turns, timed-out commands none; wall-clock minutes UNVERIFIED. Named Vibe child result: completed; steps 3; cost_usd UNVERIFIED; trajectory UNVERIFIED; submission is the diff-review report in this session; no rig-role JSON result exists. The verdict covers HEAD 63e337c486306ce8d567b95d5d230039ee368c92 and the four file hashes in target/TASK-11-review-manifest.sha256, with status identical to target/TASK-11-review-status.txt. No must-fix, minor, or user-decision finding remains. The reviewer independently verified the manifest, 294 tests across 19 suites, the 8.98s locked build, rig 0.2.0, the plan gate, and fixture preservation. Packaging and installation evidence remains pending by workflow phase order. Taste-reviewer was not run under the recorded Vibe focused-work dispatch rule; no other reviewer trigger applies to this metadata-only diff.

Verification evidence: the native package is target/release-package/v0.2.0/rig-0.2.0-x86_64-unknown-linux-gnu.tar.gz (3.0M), with SHA256 6f8609f61a7893f35175ab8018b01c9b080f158f244ecc5580f6abbeecb4d56d in target/release-package/v0.2.0/SHA256SUMS. sha256sum -c exited 0. The archive has 57 bare relative members, no absolute, ./-prefixed, or .. paths, and contains the expected rig binary and harness/contract.md; the packaged binary and harness match target/release/rig and the repository harness. The isolated install.sh run exited 0 into target/release-package/v0.2.0/install-check with explicit RIG_INSTALL_DIR; its binary printed rig 0.2.0, info named the isolated harness, and binary/harness comparisons passed. Log: target/TASK-11-install-check.log. The pre-install backup retains the old rig 0.1.0 binary and 344K harness under target/release-package/v0.2.0/pre-install/, with binary.sha256. The real install.sh run then exited 0, installed rig 0.2.0 to /home/thelong/.local/bin/rig and the harness to /home/thelong/.local/share/rig/harness, and reported PATH already contains /home/thelong/.local/bin; RIG_NO_MODIFY_PATH=1 made no shell-config edit. Log: target/TASK-11-install.log. command -v rig resolves to /home/thelong/.local/bin/rig and rig --version prints rig 0.2.0. env -u RIG_HOME rig info names the installed harness, this project ledger, and a configured model. The installed binary matches the tar member and the installed harness matches the repository. The full Done when script target/TASK-11-verify.sh exited 0 with pipefail; target/TASK-11-final-verify.log records 294 passed across 19 suites with 0 failed, the locked release build, plan gate, checksum, installed version and harness, binary cmp, and harness diff. Final global checks: git diff --check exit 0; the three product-file hashes still match the review manifest; tests/install.rs and docs/knowledge.md remain unchanged; installed rig check-plan TASK-11 exits 0; rig ledger check reports 52 valid records; rig observe check reports 6 valid files; backlog doctor reports no duplicate IDs, self-referential dependencies, or cycles; rig observe brief reports 6 open and review due no. Not covered: other OS/architecture packages, a tagged GitHub release, and a push, all outside the approved scope. Repo-wide rustfmt drift remains pre-existing; this change edits no Rust source.

Retrospective: the plan-review install-root correction was fixed before any installer ran and is covered by the isolated and real install evidence; no new observation entry is needed. The spec/taste routing conflict was settled by the recorded higher-priority Vibe dispatch rule and required no rule edit in this release. The six pre-existing observations remain open and review due is no. The standing automatic-upgrade pass follows this main commit as its own gate. Phases: plan -> plan-review -> plan -> plan-review -> build -> review -> verify -> commit
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Released rig 0.2.0 metadata and the TASK-11 changelog entry. Built the native Linux x86_64 tarball and SHA256SUMS under target/release-package/v0.2.0/, validated them through an isolated install.sh run, and installed to /home/thelong/.local without a PATH edit. The rig command now prints rig 0.2.0 and uses /home/thelong/.local/share/rig/harness; the installed binary and harness match the package. Verified 294 tests across 19 suites twice, the locked release build, clean plan and diff reviews, and final ledger, observation, Backlog, and diff checks. The old 0.1.0 binary and harness are backed up under target/release-package/v0.2.0/pre-install/. No other targets, tag, or push are included.
<!-- SECTION:FINAL_SUMMARY:END -->
