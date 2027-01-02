---
id: DECISION-8
title: Review capture, invariants and evidence
date: 2027-01-02
---

## Context
Ankit Jain's "Fighting Slop" talk describes six practices that replace line-by-line diff review:
agents argue before a change is presented, intent and acceptance criteria are captured as they
emerge, repeated comments become standing invariants with an owner, each criterion carries
inspectable evidence, humans debate decisions, and people own the rules. Rig already has named
checks, `spec/`, `--review`, `suite::repo` deterministic checks and a binding `ARCHITECTURE.md`,
but three gaps remain: mid-run corrections, agent disagreements and failed-check choices disappear
with the session; rules carry a `Checked by:` command without a scope, provenance or owner; and
`rig spec validate` is never run by `scripts/check` or CI. At the start of this task
`spec/INDEX.md` also still named RIG-10 as the current task while RIG-10 and RIG-11 were Done,
which is the stale-spec drift the talk warns about. The `## Rules` section already exceeded the
2,048-byte `PART_LIMIT` in `apps/server/src/context/spec.rs`, so adding fields needs a bounded
increase in the pointer limits as well.

## Decision
- Extend the task template and `rig spec validate` so each task records decisions with an outcome
  (`decided`, `accepted risk`, `follow-up`, `human call`) and a source (`user`, `agent argument`,
  `failed check`), and pairs each numbered acceptance criterion with its check and actual evidence
  (H5-VERIFY, H8-CTX). Extend the standing workflow to tell the model to append clarifications and
  requirement changes as they happen, not at finalize.
- Make stage 5 adversarial in the standing workflow: a fresh-context reviewer looks for defects
  while the main agent defends the implementation, and every disagreement's outcome is written to
  the task's `## Decisions`, with accepted risk distinct from follow-up. Humans skim settled calls,
  settle open ones and reopen settled calls they dispute (H6-STAGES, H4-PHASES).
- Extend every rule in `spec/ARCHITECTURE.md` with compact `Scope`, `Provenance` and `Owner`
  fields beside `Checked by:`, and have `check::rule_ids` require all four fields and rule ids in
  ascending order within each prefix group, so a rule without an owner or a misplaced rule fails
  validation. Raise `BRIEF_LIMIT` and `PART_LIMIT` in `apps/server/src/context/spec.rs` enough to
  carry the whole `## Rules` section, and test that it is not truncated. The pointer lives in
  `now`, which stays frozen in one session (C4, H8-CTX), so the growth costs one cached prefix
  write per session, not one per turn (H5-VERIFY, L5-TEST).
- Add a `spec` check to `scripts/check` that runs
  `cargo run --quiet --locked --offline --bin rig -- spec validate`, emitted for `--all`,
  `--only spec` and changed `spec/` paths outside `--fast`, and wire
  `scripts/check --only spec` into CI's `check` job. Excluding `--fast` keeps the 240 s Stop-hook
  watchdog from paying for a debug binary build on every small change.
- Fix the existing spec drift in the same change: `spec/INDEX.md` points at RIG-12,
  `status: draft` comes off the binding `spec/ARCHITECTURE.md`, H7-MAP is ordered with the other
  rules, H5-VERIFY, H7-MAP and H9-GUARD name the check commands that actually run, and `AGENTS.md`
  documents the new check.

## Alternatives
- Add a new review tool, slash command, mode or approval prompt to enforce the stages: rejected
  because M1-SINGLE allows one mode with no approval prompts, C9 forbids pushing the model after a
  no-call answer, and `spec/decisions/4` rejected hard stage gates.
- Put the six practices into `packages/agent/src/prompt.md` or `packages/agent/src/lean.md`:
  rejected because C7 and L5 keep the core prompt general and technology-free, K10 keeps lean
  small, and C4 keeps the stable prefix compact and cacheable. The standing workflow in
  `apps/server/src/context/workflow.md` is the place for workflow guidance.
- Store decisions and evidence only in `rig memory`: rejected because memory is cross-run and
  personal, while a reviewer needs intent, criteria, decisions and proof attached to the change.
- Run `rig spec validate` on every `--fast` hook invocation: rejected so the 240 s Stop-hook
  watchdog does not pay for a debug binary build on every small change; `--all`, `--only spec`,
  changed `spec/` paths and CI cover the rules.
- Put Scope, Provenance and Owner in a separate `## Invariants` table: rejected because the
  approved rule line keeps each invariant and its metadata in one place, and inline parsing keeps
  the template's exact heading set small.

## Consequences
Every rule has an owner who can correct it when the codebase or the team's judgment changes, and
CI fails when `spec/` drifts or a rule loses its provenance. A reviewer can read why a change
exists, how each criterion was proved, what tradeoffs were made and which calls remain open,
including calls where verification changed the requirement rather than the code. The workflow
grows by a few lines in the stable cached prefix; no tool, mode, approval prompt, exit code or
`--json` event is added, and `SCHEMA` stays 9. Follow-up outside RIG-12: before promoting a new
deterministic invariant, run it in shadow mode against model review for one cycle and record the
comparison in a decision file.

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
