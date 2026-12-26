---
id: decision-10
title: TASK-17 scope locks and focused rig budgets
date: '2026-12-26T18:20:34Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
TASK-17 ports agent-state TASK-79 at 3e1719d, TASK-80 at dfbc89c, and TASK-83 at 0ec400b into the native Rust rig as one owner-selected large task. The upstream scope-lock and focused-budget behavior needs a native home: rig keeps its per-project flock ledger, read-in-place RIG_HOME harness assets, native Agent and rig role orchestration, and existing stores, and the owner selected a Host: rig plan declaration with a direct exact-version ring dependency for SHA-256 scope hashes.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Add schema 2 to the native per-project flock JSONL ledger: every schema-2 record requires scope as exactly 64 lowercase hex characters, and resume/terminal are optional fields that appear only as true, while schema 1 rejects those keys and keeps byte and behavior compatibility with no history migration. `rig mark plan-review --status ok --lock-scope` reruns check-plan and hashes the canonical Implementation Plan plus AC numbers and text with ring pinned as the direct exact dependency `ring = "=0.17.14"`; checkbox and finalization state are excluded, and later marks or next reject drift without append except stop --terminal. One global two-fail correction budget spans plan-review, build, review, and verify including pre-lock history; locked fail returns for build, review, and verify go only to build, post-lock plan-review fail and all locked skips are rejected, commit is terminal, and a generic stop resumes only with the pending phase, --resume, and an `Owner resume: <reason>` note. check-plan accepts exactly `Host: rig` and Budget keys mode,children,reviews,corrections,turns,minutes in that order with arbitrary-size decimal comparison, focused caps of one unit, children<=4, reviews=2, corrections<=1, turns<=40, minutes<=30, and sensitive matching against the exact ## Sensitive paths section through the existing harness resolver with lexical normalization. The per-project flock ledger, read-in-place harness assets, native stores, and orchestration are preserved. Rejected alternatives: the TASK-84/Vibe renderer port; a Host: vibe declaration; serial task splitting; a new sha2 crate or custom SHA-256 code; an embedded sensitive list; a sidecar scope file; host-enforcement claims; history migration; a baseline-aware Done-when; repo-wide formatting; and fixing the unrelated subagent flake.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Schema-2 tasks gain scope locking, the global correction budget, build-only locked returns, and explicit owner resume; schema-1-only tasks keep legacy phases, per-phase caps, skips, verify branches, and stop read-through, and legacy JSON keeps the new fields absent. Focused plans are limited to one non-sensitive behavior up to 400 lines with main-session default, at most one implementer, no planning swarm, earned 1-4 child fan-out, plan and whole-diff spec reviews, one delta correction, no automatic tasks or upgrades, and notes-only closeout; standard, security, owner-read, and Git gates remain. Advisory evidence at https://rustsec.org/advisories/RUSTSEC-2025-0009.html names CVE-2025-4432 fixed in ring 0.17.12 and later, and the locked direct version is 0.17.14; the orchestrator web evidence is accepted and independent reviewer refetch is UNVERIFIED. Actual host budget enforcement, cross-model refutation, live speedup, and symlink or case-insensitive filesystem aliases are UNVERIFIED.
<!-- SECTION:CONSEQUENCES:END -->
