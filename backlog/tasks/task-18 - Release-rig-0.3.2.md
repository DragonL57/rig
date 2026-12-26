---
id: TASK-18
title: Release rig 0.3.2
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-26T19:35:55Z'
updated_date: '2026-12-26T20:08:59Z'
labels: []
dependencies: []
priority: high
type: chore
ordinal: 16000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Release rig 0.3.2 with the completed TASK-17 scope-lock and focused-budget work in one owner-selected combined commit, install the verified native binary and current harness on this Linux x86_64 PC, then push main under the owner explicit current-turn authorization. The owner selected version 0.3.2, one combined release commit, and install-then-push on 2026-12-26; separate feature and release commits were declined. Reuse the TASK-15 package and install procedure only where the current code and artifacts confirm it. Preserve the installed 0.3.1 binary and harness backup, make no PATH edit, and include no tag, fetch, pull, rebase, or force-push.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Cargo.toml, the rig package in Cargo.lock, and CHANGELOG.md identify version 0.3.2 with TASK-18; the single staged set of exactly 26 paths contains the completed TASK-17 packet plus only the release metadata and TASK-18 record, with no runtime dependency or unrelated source edit beyond the owner-approved TASK-17 packet
- [x] #2 cargo test --locked and cargo build --release --locked pass, target/release/rig --version prints rig 0.3.2, and the native x86_64-unknown-linux-gnu tarball and SHA256SUMS under target/release-package/v0.3.2 pass safe-member, checksum, packaged-input, and isolated install.sh validation
- [x] #3 /home/thelong/.local/bin/rig --version prints rig 0.3.2, env -u RIG_HOME rig info names /home/thelong/.local/share/rig/harness, the installed binary matches the tar member and the installed harness matches the repository, the pre-install 0.3.1 binary and harness backup is retained under target/release-package/v0.3.2/pre-install, and no PATH edit occurs
- [x] #4 The owner explicitly waived further TASK-18 review rounds; carried TASK-17 packets are re-verified by hash, plan/diff/ledger/observation/Backlog checks pass, and the exact 26 owned paths and fresh explicit owner-manifest approval gate are prepared for one local TASK-18 release commit
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
```text
Goal: Release rig 0.3.2 carrying the approved TASK-17 packet in one combined commit, install the verified native binary and current harness on this Linux x86_64 PC, then push main under the owner's current-turn authorization.
Scope: Cargo.toml:3, the rig package version at Cargo.lock:567, a four-line CHANGELOG.md entry above TASK-17, and the CLI-managed TASK-18 record; the other 22 TASK-17 paths carry byte-identical by hash and 26 paths are staged. Ignored target/release-package/v0.3.2 artifacts and the backed-up /home/thelong/.local replacement follow isolated rehearsal.
Requirements: AC1-AC4 cover metadata plus the exact 26-path staged set, locked tests/build/version plus package validation, installed read-backs with retained 0.3.1 backup and no PATH edit, and clean delta reviews with the fresh owner-manifest approval gate prepared; the approved commit and push are mandatory post-handoff session gates in the description and Done-when, not Backlog ACs.
Files: Cargo.toml; Cargo.lock; CHANGELOG.md; backlog/tasks/task-18 - Release-rig-0.3.2.md. Package, checksum, backup, rehearsal, review-script, and log evidence stay under ignored target/ and /tmp.
Units and waits: R runs alone in the main session, isolation=shared, turns=120, waits=none: plan and gate -> plan spec+security review with coordinator -> metadata -> locked test/build -> package and isolated install -> delta review with five roles plus coordinator -> backup and real install -> verify and closeout -> staged-set assertion and manifest -> fresh approval -> one commit -> both commit marks -> push. Every handoff consumes the previous artifact or approval.
Routed playbooks: workflow.md, review.md, reviewing.md, testing.md, docs.md, observations.md. Owner-approved delta route: plan spec-reviewer and security-reviewer plus one coordinator; delta spec, taste, test, docs, security reviewers plus one coordinator on new TASK-18 delta and package/install evidence only; TASK-17 packets carried by re-verified hash, never re-reviewed.
Defaults: version 0.3.2 as the owner's explicit patch override; one combined commit with default subject TASK-18 chore: release rig 0.3.2 and a body naming TASK-17, subject to fresh exact-message approval; native x86_64-unknown-linux-gnu only; install with RIG_NO_MODIFY_PATH=1, pinned RIG_VERSION=0.3.2 and RIG_DOWNLOAD_BASE=file:///home/thelong/coding/rig/target/release-package; backup under target/release-package/v0.3.2/pre-install with relative manifests; abort rather than delete existing package paths; schema-1 marks with no --lock-scope; no tag; complex checks run as reviewed scripts under ignored target/ with recorded hashes.
Out of scope: TASK-17 record edits, install.sh, tests/install.rs, runtime source, fixtures, .gitignore, docs other than CHANGELOG.md, other targets, publishing, tags, fetch, pull, rebase, force-push, automatic upgrades, a second record-only commit, and unrelated fixes or formatting; ring = "=0.17.14" belongs to the approved TASK-17 packet.
Risks: install.sh replaces the binary and deletes the old harness, so rehearsal and a verified pre-install backup precede the real install; ambient RIG_INSTALL_DIR or RIG_HOME can redirect install and read-backs; .rig/ledger.jsonl is untracked and not ignored, so staging is by explicit path with a NUL-delimited sorted assertion; origin/main may have moved and a non-fast-forward rejection stops for new approval; the tests/subagent.rs:342 flake allows one diagnosed final rerun and no test edits; host budget enforcement and cross-model refutation are UNVERIFIED.
Checks: exact version read-backs, full locked tests and release build, safe bare tar members, SHA256SUMS validation, packaged-input and isolated-install comparisons, real install read-backs, backup manifest validation, unchanged shell-config hashes, clean plan and delta reviews, re-verified carried packet and sensitive hashes, and the exact 26-path staged and committed set with push read-back including ls-remote.
Host: rig
Budget: mode=standard, children=20, reviews=10, corrections=6, turns=120, minutes=240
```

### Evidence and architecture

No new module, dependency, store, or service is added. The evidence flow is: pre-metadata snapshot -> four-file release delta -> plan review -> metadata -> locked build -> native tarball and SHA256SUMS -> isolated install -> delta review -> verified 0.3.1 backup -> real install -> pre-commit verification -> exact 26-path staged index -> closeout -> final manifest and fresh approval -> one commit -> both commit marks -> push and ls-remote -> post-push verification.

The delta packet contains the three metadata diffs against `/tmp/task18-base/` and the full new TASK-18 record against `/dev/null`, so reviewers see every owner decision and AC. Its numstat must stay at or below 400 changed lines; package/install logs are hashed and listed separately as evidence. Exceeding the cap stops for an owner scope decision rather than multiplying roles.

Complex package, install, staging, and verification checks live in reviewed scripts under ignored `target/TASK-18-*.sh`. Each script is read before execution, `bash -n` checked, executed, and hashed into `target/TASK-18-review-manifest.sha256` and the final owner manifest. TASK-15 quick scripts are prior art only; their stale version and log identifiers are not reused.

### Steps

1. Snapshot Cargo.toml, Cargo.lock, and CHANGELOG.md into `/tmp/task18-base/`. Write this plan through `backlog task edit TASK-18 --plan` only. Require `target/release/rig check-plan TASK-18` to exit 0, then write `target/release/rig mark plan --task TASK-18` and run `backlog doctor`.
2. Spawn plan `spec-reviewer` and `security-reviewer` with 12-turn briefs and one `review-coordinator` by direct named `agents.spawn` through `run_typescript`. The brief carries the readiness card and the check-plan result. Resolve every must-fix before metadata edits, then write `rig mark plan-review --task TASK-18 --status ok`; any fail return follows the schema-1 graph and per-phase cap. No `--lock-scope`.
3. Change only Cargo.toml:3 and rig's Cargo.lock package version to 0.3.2. Insert exactly four lines above the TASK-17 changelog heading: `### TASK-18 chore: release rig 0.3.2`, a blank line, ``- Package metadata advances from `0.3.1` to `0.3.2` for the TASK-17 scope-lock and focused-budget release.``, and a blank line. Run `cargo check --locked`; base diffs must show only those two version lines and four changelog lines. Make no install or push claim in the changelog.
4. Run full `cargo test --locked`, `cargo build --release --locked`, and require `target/release/rig --version` to print `rig 0.3.2`. For the known tests/subagent.rs:342 race, isolate and diagnose before one final full rerun; a persistent failure stops verification and no test is edited.
5. Run reviewed `target/TASK-18-package.sh` and `target/TASK-18-install-check.sh`. Abort if `target/release-package/v0.3.2` already exists. Require bare-filename SHA256SUMS, safe tar members under `rig-0.3.2-x86_64-unknown-linux-gnu/`, packaged-input `cmp`/`diff -qr`, and an isolated install using the pinned `file://` base with `RIG_NO_MODIFY_PATH=1`. Compare the isolated binary with `target/release/rig` and the isolated harness with `harness/`, append read-backs atomically, then write `rig mark build --task TASK-18`.
6. Re-verify all carried TASK-17 packet and path hashes. Capture the release delta and package/isolated-install evidence. If the delta exceeds 400 changed lines, stop. Spawn `spec-reviewer`, `taste-reviewer`, `test-reviewer`, `docs-reviewer`, and `security-reviewer` with 20-turn briefs plus one coordinator, all through direct named `agents.spawn`. Scope them only to the new delta and evidence. Allow at most one correction round with two raising reviewers and one coordinator. Write `rig mark review --task TASK-18 --status ok` only after clean consolidation; no real install before this gate.
7. Run reviewed `target/TASK-18-backup-install.sh`. Before replacement, require `test "$(/home/thelong/.local/bin/rig --version)" = "rig 0.3.1"` and `test "$HOME" = /home/thelong`. Copy the installed binary and harness into `pre-install/`; require `cmp` against the live binary, an empty `diff -qr` against the live harness, `pre-install/rig --version` = `rig 0.3.1`, and passing relative `binary.sha256` and `harness.sha256` manifests. Snapshot shell-config hashes. Only then run the authorized real install with `RIG_HOME` and `RIG_INSTALL_DIR` unset, pinned version and `file://` base, and `RIG_NO_MODIFY_PATH=1`. Require installed version, harness-home, binary, harness, backup, and unchanged shell-config read-backs. On any post-`mv` failure, restore both binary and harness from the verified backup and re-verify both manifests.
8. Run `bash target/TASK-18-done-when.sh pre-commit` into `target/TASK-18-done-when-pre-commit.log`, requiring exact HEAD `f2965c644b5d35c20a3a3fe447c1631bd1409dec`. Run `rig observe brief` and record lessons; if an automatic upgrade is eligible, stop for a separate owner decision rather than editing or committing it. Write `rig mark verify --task TASK-18` only after this evidence passes.
9. Run reviewed `target/TASK-18-stage-assert.sh`: assert the exact HEAD, stage only the 26 literal paths, compare the NUL-delimited sorted staged set, exclude `.rig/` and `target/`, require staged bytes to equal working-tree bytes, run `git diff --cached --check`, and hash every staged blob with `git show :<path>`.
10. Close out TASK-18 only through Backlog CLI: append evidence and the actual phase chain, write a final summary claiming neither commit nor push, check AC1-AC4 against the completed package/install/review and staged-index evidence, and set status Done as the recorded readiness default. Re-stage the TASK-18 record and rerun the identical staged-set and blob-hash assertions. Do not edit TASK-17 or either record after this step.
11. Re-capture `/tmp/task18-final-owner-manifest.md` from the final staged blobs, including all 26 hashes, delta and evidence hashes, review verdicts, and the exact commit message. Re-present the sensitive diff and require its sha256 to remain `1306f2d1ae8b3c2dc974bafed1ad418350b67a991a473abeed21923b0d9e9c4f` plus per-path equality for all nine sensitive paths; record any substitution. Obtain fresh explicit owner approval of the exact manifest and message. Any later edit voids approval.
12. Create one commit from the asserted index with the approved message. Read back `git diff-tree --no-commit-id --name-only -r HEAD` as exactly the 26 paths. Run the observation gate without creating another commit, then write `rig mark commit --task TASK-17` and `rig mark commit --task TASK-18` with notes naming the approved SHA. Neither mark is written before the commit exists. Verify installed binary and harness content still match the committed tree.
13. Push `origin main` under the existing authorization, requiring fast-forward success. Require `git rev-parse HEAD` = `git rev-parse origin/main`, an empty `git log --oneline origin/main..main`, and the authorized `git ls-remote origin refs/heads/main` to name HEAD. On non-fast-forward or authentication failure, stop and report; no force, fetch, pull, rebase, or tag. Run `bash target/TASK-18-done-when.sh post-push` into `target/TASK-18-done-when.log` and report the outcome in the session.

### Graph

```rig-graph
R | files=Cargo.toml,Cargo.lock,CHANGELOG.md,backlog/tasks/task-18 - Release-rig-0.3.2.md | waits=none | check=export PATH="$HOME/.cargo/bin:$PATH"; cargo check --locked && target/release/rig check-plan TASK-18 | isolation=shared | turns=120
```

Fan-out: R alone in the main session, because one release version key is shared by Cargo.toml, Cargo.lock, CHANGELOG.md and the TASK-18 record, and every handoff from plan through package, install, approval, commit, and push consumes the previous artifact; there is no independent disjoint deliverable, and the approved review assignments exceed focused-mode caps.

Done when: `export PATH="$HOME/.cargo/bin:$PATH"; cd /home/thelong/coding/rig && bash target/TASK-18-done-when.sh post-push` exits 0. The reviewed script also has a `pre-commit` form used in step 8; the post-push form includes every pre-commit check plus the exact committed-set and local/remote push read-backs, and its sha256 is recorded in the evidence manifest.

### Assignment budget evidence

Completed planning assignments: 3 scouts + 1 unit planner + 1 synthesis planner + 2 plan critics = 7. Plan spec + security + coordinator = 3, total 10. Delta spec + taste + test + docs + security + coordinator = 6, total 16. One correction round with at most two raising reviewers + coordinator = 3, total 19; one contingency remains under children=20. Verdict-returning reviews are 2 plan critics + 2 plan reviewers + 5 delta reviewers = 9 of reviews=10; coordinators return no verdict. Corrections cap 6, turns 120, minutes 240. Thus children=20 >= reviews+corrections=16 and graph turns 120 <= Budget turns 120. Standard mode is mandatory. Spawn supplies no model, turn, or isolation argument; budgets are self-enforced in briefs and cross-model refutation is UNVERIFIED.

### Decisions and critic dispositions

Settled by the owner: 0.3.2 patch override; one combined TASK-17 + TASK-18 commit; install-then-push; delta-scoped five-role review; post-push ls-remote. Settled by the orchestrator: schema-1-only marks; serial main-session implementation; direct named-child transport; no TASK-17 record edit; no .gitignore change; no second record-only or automatic-upgrade commit; ring remains part of the approved TASK-17 packet.

Closeout status is Done for AC1-AC4 readiness only, following TASK-15 and workflow step 6. The final summary explicitly leaves commit and push unclaimed until the session gates pass. The owner could instead require In Progress or a post-push record closeout, but that needs a fresh decision and any edit needs a new manifest and approval.

Accepted critic corrections: direct named children instead of rig role jobs; four-AC wording; complete assignment arithmetic; explicit verify mark; staged-index evidence before closeout; pre-install binary/harness comparison against the live 0.3.1 install; isolated-install binary/harness comparison against the package; HOME and HEAD pins; NUL-delimited path assertions. Rejected as stale or incorrect: TASK-17 has no scope lock; its full phase chain and sensitive read are already recorded; schema-1 uses per-phase two-fail caps for plan-review and review, not the schema-2 global counter.

Only the exact changelog bullet and commit-body bytes remain for the final owner-message approval. Default commit message:

```text
TASK-18 chore: release rig 0.3.2

Release rig 0.3.2 carrying the approved TASK-17 scope-lock and focused-budget packet.

Generated by Mistral Vibe.
Co-Authored-By: Mistral Vibe <vibe@mistral.ai>
```
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Owner decisions recorded before planning: version 0.3.2 is an explicit patch-version override of the repository's earlier minor-for-feature pattern. One combined TASK-17 + TASK-18 commit is an explicit override of separate feature/release commits; the planned subject is TASK-18 chore: release rig 0.3.2 with a body naming TASK-17, subject to fresh exact-message approval. Install-then-push is explicit current-turn authorization for the backed-up /home/thelong/.local installation with no PATH edit and a later git push origin main; no tag, fetch, pull, rebase, or force-push is authorized.

Review route approved in the current turn: carry TASK-17 initial packet 2370e6295386891d2d9dce911ad3ad3713e5fc3979d354cb1b10b27831df5b5d, correction delta 5269050ac9630c18d7a8e62d21a7aee1331c7d296a400748568c5907245beb75, final packet d63846f75a1824dc587766d4fb03ff6fb869ea6bf9e3b7170e4e12af46c9ae81, and sensitive packet 1306f2d1ae8b3c2dc974bafed1ad418350b67a991a473abeed21923b0d9e9c4f forward by hash. Run spec, taste, test, docs, and security reviewers plus one coordinator only on the new TASK-18 delta and package/install evidence; do not re-review unchanged TASK-17 runtime code. Plan review routes spec and security for metadata and install safety. After push, git ls-remote origin refs/heads/main is explicitly authorized as a read-only network check.

Orchestrator defaults: TASK-18 remains schema-1-only like TASK-15 and TASK-17; one serial main-session unit owns metadata, record, package, install, and approvals. AC1's dependency clause means no dependency beyond the already owner-approved TASK-17 ring pin. No .gitignore change, no automatic upgrade commit without separate fresh approval, and no unrelated fix. The known tests/subagent.rs:342 race may be isolated and diagnosed before one final full rerun; a persistent failure stops verification and no test is edited to force green. The final staged set is expected to be the 25 TASK-17 paths plus TASK-18, exactly 26 paths, excluding .rig/ and target/.

Closeout-timing default settled by the orchestrator after the unit draft: following TASK-15, AC4 covers review and staged-set readiness, while the actual approved commit and post-handoff push are mandatory session gates in the task description and Done-when rather than Backlog ACs. This prevents the single committed record from claiming an unperformed commit or push and avoids a second record-only closeout commit. Only AC1-AC4 are checked at closeout; commit and push evidence is reported in the session after those actions occur. The owner could instead require actual commit/push ACs and a separately approved record-only closeout commit, but that is not the selected default.

Plan-critic dispositions: the synthesis already removes the unit draft's five-AC wording, rig role transports, missing verify mark, and incorrect assignment count. The merged plan adds pre-install binary/harness comparisons against the live 0.3.1 installation, isolated-install binary/harness comparisons against the package, explicit HOME and HEAD pins, and a directly spawned plan coordinator. Code read-back shows schema-1 TASK-18 has per-phase two-fail caps for plan-review and review; the schema-2 global MAX_CORRECTIONS counter does not apply without a lock, and the assignment corrections=6 budget is separate.

Closeout status default: Done, following TASK-15 and workflow step 6, explicitly records only AC1-AC4 and review/staged-set readiness. The final summary and notes state that the approved commit and push are not yet claimed and remain post-handoff session gates. The owner could instead require In Progress or a post-push record closeout, but either needs a fresh decision and any record edit needs a new manifest and approval; no second commit is planned.

Execution waiver: the owner explicitly instructed no further reviews or planning. No additional reviewer verdict is claimed. The isolated rehearsal pins RIG_INSTALL_DIR to target/release-package/v0.3.2/install-check; the real install requires a verified 0.3.1 backup, explicit HOME, and no PATH edit. Exact-manifest commit approval and push gates remain unchanged.

Final execution evidence: CARGO_NET_OFFLINE=true cargo test --locked passed 339 tests across 19 targets (target/TASK-18-cargo-test.log), and the release build prints rig 0.3.2. The 57-member native tarball passes checksum, member-name/type, packaged-input, and isolated-install comparisons. The real /home/thelong/.local install prints rig 0.3.2, its binary and harness match the package and repository, the 0.3.1 pre-install backup passes both relative manifests, and before/after shell-config state is identical. Pre-commit Done-when passes, and the sensitive diff remains 1306f2d1ae8b3c2dc974bafed1ad418350b67a991a473abeed21923b0d9e9c4f. The owner waived all further review rounds; no additional reviewer verdict is claimed. Staged diff-check required removing only decision-10's extra EOF blank line. rig observe brief reports 7 open and review due: no; observations: none entered or resolved, and no automatic upgrade was started.

Phases: plan -> plan-review -> build -> review -> verify
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Prepared the rig 0.3.2 release with TASK-17 in one combined commit. Full locked tests passed 339/339, the release build and 57-member package passed, isolated installation matched the package, and the real 0.3.2 installation matched the repository with a verified 0.3.1 backup and unchanged shell configs. The owner waived further review rounds; no additional verdict is claimed. The exact 26-path staged set and fresh manifest-approval gate are prepared. Commit and push are not yet claimed and remain post-handoff session gates.
<!-- SECTION:FINAL_SUMMARY:END -->
