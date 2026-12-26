---
id: TASK-15
title: Release rig 0.3.1
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-26T15:46:01Z'
updated_date: '2026-12-26T17:12:35Z'
labels: []
dependencies: []
priority: high
type: chore
ordinal: 13000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Release rig 0.3.1 for the TASK-16 reasoning-content protocol fix, install the verified native binary and current harness on this Linux x86_64 PC, then push main under the owner explicit current-turn authorization. Reuse TASK-15 at the owner explicit choice, replacing its earlier 0.3.0/no-push plan. The push includes 16cdce1 and the new release commit; no tag, fetch, pull, rebase, or force-push is included.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Cargo.toml, the rig package in Cargo.lock, and CHANGELOG.md identify version 0.3.1 with TASK-15; dependencies, Rust source, tests, and intentional older-version fixtures remain unchanged
- [x] #2 cargo test --locked and cargo build --release --locked pass, target/release/rig --version prints rig 0.3.1, and the native x86_64-unknown-linux-gnu tarball and SHA256SUMS under target/release-package/v0.3.1/ pass safe-member, checksum, packaged-input, and isolated install.sh validation
- [x] #3 /home/thelong/.local/bin/rig --version prints rig 0.3.1, env -u RIG_HOME rig info names /home/thelong/.local/share/rig/harness, the installed binary matches the tar member and the installed harness matches the repository, and the pre-install rig 0.3.0 binary and harness backup is retained under target/release-package/v0.3.1/pre-install/
- [x] #4 The complete release diff and package evidence have a clean spec review, plan/diff/ledger/observation/Backlog checks pass, and the exact four owned files pass the staged-set assertion for one local release commit with this task id and an evidence-backed record
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Goal: Release rig 0.3.1 for the TASK-16 reasoning-content protocol fix, install the verified native binary and current harness on this Linux x86_64 PC, then push main under the owner's explicit current-turn authorization.
Scope: Cargo.toml, the rig package in Cargo.lock, CHANGELOG.md, and the CLI-managed TASK-15 record. Ignored target/release-package/v0.3.1/ artifacts and the authorized replacement of /home/thelong/.local/bin/rig and /home/thelong/.local/share/rig/harness follow isolated rehearsal and backup. After handoff, git push origin main includes 16cdce1 and the new release commit.
Requirements: AC1-AC4 cover metadata, build/package, installed read-backs, and review/staged-set evidence. The owner selected 0.3.1 and explicitly authorized reusing and rewriting the untracked TASK-15 record; its earlier 0.3.0/no-push plan is superseded and saved at /tmp/rig-task15-before-release.md. Push outcome is reported in the session after the task closes, following the TASK-14 handoff precedent, so no second record commit is needed.
Files: Cargo.toml package version; Cargo.lock rig package version; CHANGELOG.md TASK-15 entry under [Unreleased]; backlog/tasks/task-15 - Release-rig-0.3.1.md plan, evidence, and status. Package, checksum, backup, rehearsal, and logs stay under ignored target/.
Units and waits: R runs alone in the main session: plan review -> metadata and build -> package and isolated install -> diff/evidence review -> backup and real install -> full verification -> one local commit and observation gate -> owner-authorized push. Every handoff consumes the previous artifact or approval.
Routed playbooks: workflow.md, review.md, testing.md, docs.md, writing.md, observations.md. Vibe focused-work dispatch assigns one spec-reviewer for plan and whole-diff/evidence review; no other role has a concrete trigger for this metadata-only release.
Defaults: version 0.3.1 as a patch for the backward-compatible TASK-16 fix; native x86_64-unknown-linux-gnu only; install to /home/thelong/.local with RIG_NO_MODIFY_PATH=1; explicit isolated RIG_INSTALL_DIR for rehearsal; backup under target/release-package/v0.3.1/pre-install/; abort rather than delete if that package path already exists; no tag.
Out of scope: Rust source, dependencies, tests, fixtures, docs other than CHANGELOG.md, sensitive paths, other targets, package publishing, tags, fetch, pull, rebase, force-push, unrelated formatting, and manual edits to the pre-existing .rig/ directory (CLI ledger marks excepted).
Risks: install.sh replaces the binary and harness and removes harness.old during replacement, so rehearsal and a pre-install backup precede the real install. Ambient RIG_INSTALL_DIR or RIG_HOME could redirect installation or read-back, so rehearsal sets an explicit root and the real install unsets both. Existing package paths are preserved. origin/main may have moved; without fetch its latest state is UNVERIFIED, and a non-fast-forward rejection stops for new integration approval rather than overwriting remote work.
Checks: exact version read-backs, full locked tests and release build, safe bare tar members, SHA256SUMS validation, packaged-input comparisons, isolated install log, backup version and harness comparison, real install log, installed binary tar-member cmp, installed harness diff, whole-diff spec review, and final plan/ledger/observation/Backlog/diff gates.
Ledger marks: plan is already reached from the earlier TASK-15 record. After the rewritten plan gate and spec review, record plan-review ok. Record build after metadata, full build, package, and isolated-install evidence; review after the clean diff/evidence report; verify after the real install and Done when; commit after the local release commit and post-commit observation gate. Push follows the commit mark and has no separate ledger phase.

1. Replace TASK-15 through the Backlog CLI with title "Release rig 0.3.1", the owner-authorized description and AC1-AC4, and this plan. Run target/release/rig check-plan TASK-15 and backlog doctor. Launch one focused spec-reviewer on the complete backlog record and current status; judge every finding and keep corrections delta-scoped. Record plan-review ok only after the report is clean or all findings are settled. Do not edit product metadata before this gate.
2. Change only the package version in Cargo.toml and the rig package entry in Cargo.lock from 0.3.0 to 0.3.1. Add this entry at the start of [Unreleased] in CHANGELOG.md: "### TASK-15 chore: release rig 0.3.1" with one bullet stating that package metadata advances from 0.3.0 to 0.3.1 for the TASK-16 reasoning-content protocol fix. Do not claim installation or push in the changelog before they happen. Read the diff back and confirm no dependency, Rust source, test, fixture, docs/knowledge.md, or sensitive-path change. Run cargo check --locked and git diff --check.
3. Run cargo test --locked and cargo build --release --locked with /home/thelong/.cargo/bin on PATH; confirm target/release/rig --version prints exactly rig 0.3.1. Create target/release-package/v0.3.1/rig-0.3.1-x86_64-unknown-linux-gnu/ with that binary as rig and the repository harness/ beside it. Tar with -C so every member starts with rig-0.3.1-x86_64-unknown-linux-gnu/ and has no absolute, ./, or .. path. Write SHA256SUMS with the bare tarball filename and run sha256sum -c. Compare staged and tar-member inputs with target/release/rig and repository harness/.
4. Run install.sh into target/release-package/v0.3.1/install-check with explicit RIG_INSTALL_DIR, RIG_VERSION=0.3.1, RIG_DOWNLOAD_BASE=file:///home/thelong/coding/rig/target/release-package, and RIG_NO_MODIFY_PATH=1; unset RIG_HOME. Verify the isolated binary prints rig 0.3.1, its info names the isolated harness, and its binary and harness match the package. Save target/TASK-15-install-check.log, then record the build mark.
5. Save git status and SHA-256 manifests for the four owned files, package, checksum, and isolated install. Launch one spec-reviewer for the complete tracked diff and package/isolated-install evidence. Judge every finding and keep corrections delta-scoped. Record review ok only after the report is clean or all findings are settled; do not run the real install before this review.
6. Create target/release-package/v0.3.1/pre-install/ without deleting any existing path. Back up /home/thelong/.local/bin/rig as pre-install/rig and /home/thelong/.local/share/rig/harness as pre-install/harness. From inside pre-install/, write binary.sha256 with sha256sum rig > binary.sha256 and harness.sha256 with find harness -type f -exec sha256sum {} + > harness.sha256, keeping every manifest entry relative to pre-install/. Record the old version read-back and prove the backup binary prints rig 0.3.0 and the backup harness matches the currently installed harness before replacement.
7. Run the real install from the repository with RIG_INSTALL_DIR and RIG_HOME unset, RIG_VERSION=0.3.1, RIG_DOWNLOAD_BASE=file:///home/thelong/coding/rig/target/release-package, and RIG_NO_MODIFY_PATH=1. Save target/TASK-15-v0.3.1-install.log; the older target/TASK-15-install.log is pre-existing evidence and remains byte-untouched. This is the owner-authorized replacement; no shell config is edited.
8. Run the full Done when command. Confirm command -v rig resolves to /home/thelong/.local/bin/rig, the installed version is 0.3.1, env -u RIG_HOME rig info names the installed harness, the installed binary matches the tar member, and the installed harness matches the repository. Record the verify mark.
9. Read backlog instructions task-finalization, record evidence and the reached phase chain, and run the retrospective. Stage only Cargo.toml, Cargo.lock, CHANGELOG.md, and backlog/tasks/task-15 - Release-rig-0.3.1.md by explicit path; assert the exact sorted four-file staged set with test "$(git diff --cached --name-only | sort)" = "$(printf '%s\n' 'CHANGELOG.md' 'Cargo.lock' 'Cargo.toml' 'backlog/tasks/task-15 - Release-rig-0.3.1.md' | sort)". Check AC1-AC4 against the completed evidence including that assertion, write a final summary that does not claim the push, and mark TASK-15 Done through the CLI. Re-stage the CLI-updated record and rerun the identical assertion. Create one local commit titled "TASK-15 chore: release rig 0.3.1" with the required Mistral Vibe trailer. Read the commit back, run the post-commit observation gate, and record the commit mark.
10. After the task handoff and local commit are complete, run git push origin main under the owner's explicit current-turn authorization. Verify git rev-parse HEAD equals git rev-parse origin/main and git log origin/main..main is empty. If the push is rejected as non-fast-forward or authentication fails, stop and report the exact obstacle; do not fetch, pull, rebase, force-push, or tag without a new explicit go-ahead. Report the push outcome in the session without a second task-record commit.

Done when: set -o pipefail; export PATH="$HOME/.cargo/bin:$PATH"; cargo test --locked && cargo build --release --locked && test "$(target/release/rig --version)" = "rig 0.3.1" && (cd target/release-package/v0.3.1 && sha256sum -c SHA256SUMS) && test "$(target/release-package/v0.3.1/install-check/bin/rig --version)" = "rig 0.3.1" && test "$(command -v rig)" = "/home/thelong/.local/bin/rig" && test "$(/home/thelong/.local/bin/rig --version)" = "rig 0.3.1" && env -u RIG_HOME /home/thelong/.local/bin/rig info | grep -F 'harness home: /home/thelong/.local/share/rig/harness' && tar -xOf target/release-package/v0.3.1/rig-0.3.1-x86_64-unknown-linux-gnu.tar.gz rig-0.3.1-x86_64-unknown-linux-gnu/rig | cmp - /home/thelong/.local/bin/rig && diff -qr harness /home/thelong/.local/share/rig/harness && test "$(target/release-package/v0.3.1/pre-install/rig --version)" = "rig 0.3.0" && (cd target/release-package/v0.3.1/pre-install && sha256sum -c binary.sha256 && sha256sum -c harness.sha256) && test -f target/release-package/v0.3.1/pre-install/harness/contract.md && target/release/rig check-plan TASK-15 && git diff --check && test -z "$(git status --short -- src tests)" && test -z "$(git status --short -- harness/contract.md harness/HARNESS.md harness/agents harness/playbooks harness/skills harness/templates/task.md docs/design.md docs/harness-engineering.md docs/knowledge.md)" && target/release/rig ledger check && target/release/rig observe check && backlog doctor

### Graph

```rig-graph
R | files=Cargo.toml,Cargo.lock,CHANGELOG.md,backlog/tasks/task-15 - Release-rig-0.3.1.md | waits=none | check=export PATH="$HOME/.cargo/bin:$PATH"; cargo check --locked && target/release/rig check-plan TASK-15 | isolation=shared | turns=50
```

Fan-out: one unit, because the shared release version key and serial package, install, commit, and push handoffs leave no independent disjoint deliverable.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Owner decisions at 2026-12-26T16:47Z: release version 0.3.1 and reuse TASK-15. The earlier untracked 0.3.0/no-push plan is superseded at the owner explicit request; its original bytes are saved at /tmp/rig-task15-before-release.md. Current main is ahead of origin/main by TASK-16 commit 16cdce1, and the installed binary currently prints rig 0.3.0. Push is authorized only after the release handoff and local commit.

Plan review round 1: spec-reviewer changes needed, 7/12 turns. Accepted all four findings: the review source is now the complete backlog record rather than the plan-body extract; step 9 now stages and asserts the exact four-file set before checking AC1-AC4 or marking Done, then re-stages and re-asserts after the CLI update; the literal sorted-set assertion is quoted; and docs/knowledge.md is added to the protected-path Done when check. No product metadata was edited before these corrections.

Plan review round 2: spec-reviewer clean, 4/4 turns, no must-fix, minor, or user decision. Full record and review copy hashes match; plan-body extract matches SECTION:PLAN; literal staged-set assertion and complete Done when pass bash -n; product metadata remains unchanged. Two-round plan-review budget is closed.

Build evidence: cargo check --locked and the full cargo test --locked suite pass; cargo build --release --locked compiled rig 0.3.1 in 6.58s and target/release/rig --version prints rig 0.3.1. Logs: target/TASK-15-cargo-test.log and target/TASK-15-cargo-build.log. Package target/release-package/v0.3.1/rig-0.3.1-x86_64-unknown-linux-gnu.tar.gz has 57 safe bare members, SHA256SUMS validation passes, and tar-extracted binary/harness match the release inputs. Tarball SHA-256 is 590d74a4c80da5e441b205f2f9216cfebec41653c9561369c3e48261c009b3bb. Isolated install.sh validation prints rig 0.3.1, names the isolated harness, and matches packaged binary/harness; log: target/TASK-15-install-check.log. No real install has run.

Diff review round 1: spec-reviewer clean, 8/20 turns, with three minors accepted. Actual isolated --version, rig info, cmp, and diff read-back outputs are now appended to target/TASK-15-install-check.log. Done when now verifies both pre-install binary.sha256 and harness.sha256. Scope wording now excludes manual .rig/ edits while explicitly allowing CLI ledger marks. The reviewer reported that its optional cargo metadata probe populated only the local Cargo registry cache; no repository or lockfile content changed. The real install remains pending until correction review closes.

Diff correction review round 2: spec-reviewer clean, 2/4 turns, with two minors accepted. Step 6 now generates binary.sha256 and harness.sha256 from inside pre-install/ so every entry is relative to that directory. The read-back script now builds its block in a temporary file and appends only after every command succeeds; an isolated test reproduced the complete existing evidence log byte-for-byte. The real install remains pending.

Diff correction review round 3: spec-reviewer clean, 1/2 turns, no remaining must-fix, minor, or user decision. Relative backup-manifest generation and atomic evidence append are verified; all 15 review-manifest entries pass. Real install is now authorized by the completed review gate.

Pre-install preservation delta: target/TASK-15-install.log already exists and records the actual 0.3.0 installation at 2026-12-26T15:48Z, so it will remain byte-untouched. The new install log is target/TASK-15-v0.3.1-install.log. The installed harness differs from the repository only in harness/contract.md, exactly the later TASK-16 reasoning_content and rig-1.2 edits; the backup will preserve that older installed harness before replacement.

Verification: the real install preserved target/TASK-15-install.log byte-for-byte (SHA-256 bc66a0b2a2230ac21af81f87f97bd00ac9893ff7ddb5ee5252da50ff053a597e before and after), backed up the installed 0.3.0 binary and harness under target/release-package/v0.3.1/pre-install/, and installed rig 0.3.1 to /home/thelong/.local without a PATH edit. Installed binary matches the tar member; installed harness matches the repository; both backup manifests pass. New logs: target/TASK-15-v0.3.1-install.log, target/TASK-15-install-readback.log, and target/TASK-15-backup.log. The complete updated Done when exited 0 and is saved at target/TASK-15-done-when.log, including full locked tests/build, package checksum, isolated and real read-backs, plan/diff/protected-path checks, ledger, observation, and Backlog doctor.

Retrospective and phase evidence: plan-review source, AC4 ordering, literal staged-set, and protected-path findings were fixed before metadata edits. Diff-review log, backup-manifest, atomic-append, and scope-wording findings were fixed before the real install. The pre-existing 0.3.0 install log and older harness were preserved with a versioned new log and a verified backup; these corrections need no new observation. The reviewer cargo metadata probe populated only the local registry cache and changed no repository content. Queue at retrospective: 7 open, 0 parked, 0 unreadable; review due no. The automatic-upgrade gate follows the main commit. Reached phases: plan -> plan-review -> build -> review -> verify; next is commit, then the already-authorized push.

Preservation delta review: spec-reviewer clean, 1/1 turns, no remaining must-fix, minor, or user decision. The historical 0.3.0 log is covered by the manifest, all 16 entries pass, the versioned new log path is absent, and the installed-versus-repository harness difference is exactly the later TASK-16 contract edit.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Released rig 0.3.1 metadata and the TASK-15 changelog entry for the TASK-16 reasoning-content protocol fix. Built and validated the 57-member native tarball and isolated install, backed up the installed 0.3.0 binary and harness with verified manifests, and installed 0.3.1 under /home/thelong/.local with matching binary and harness read-backs. Verified 307 locked tests across 19 suites, the release build, clean plan and diff reviews, and all final gates. The older install log is preserved. No tag or push is claimed; the authorized push remains a post-handoff step with remote verification.
<!-- SECTION:FINAL_SUMMARY:END -->
