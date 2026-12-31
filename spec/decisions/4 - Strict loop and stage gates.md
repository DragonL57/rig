---
id: DECISION-4
title: Strict loop and stage gates
date: 2026-12-31
---

## Context
DECISION-3 stated the two loops, bounded context, enforced limits and phase handoffs, but left
the order of the outer loop's stages implicit. The owner asked for a strict flow: parallel research
before planning, the main agent writing the plan, an independent reviewer of the plan, fan-out
implementation, fan-out review, and a final pass back through the plan and spec before a
user-commanded commit or push.

## Decision
State the ordered stages in `apps/server/src/context/workflow.md`, `ARCHITECTURE.md` (K13, F5),
`AGENTS.md` and `spec/ARCHITECTURE.md` (H6-STAGES). The main agent runs each stage's named check
before it starts the next, as workflow guidance rather than a new core transition. Research fans out independent reads and checks with `agents spawn`;
the main agent writes the plan; one independent fresh-context reviewer checks it before
implementation; implementation fans out `agents split` on the pieces the model names with a failing check per
part; review uses bounded fresh-context reviewers (at most two rounds) and grounded findings;
commit or push happens only when the person's goal names it and after the plan, spec and checks are
complete. Each model turn still ends on a message with no call (C9), and no tool, approval prompt
or allow/deny rule is added (B1, K5).

## Alternatives
- Enforce a commit or push ban in `apps/server/src/gate.rs`: rejected because K5 and M1-SINGLE
  allow every effect and forbid allow/deny rules and approval prompts; the existing git hooks and
  the user's explicit goal supply the check and the command instead.
- Add the strict stage list to `packages/agent/src/lean.md`: rejected because K10 and
  `apps/cli/tests/suite/lean.rs` keep lean runs short and without `agents`, while `lean.md` already
  restricts commit or push to the goal that names it.
- Let review fan out without a round limit until everything looks healthy: rejected because K11,
  K12 and F5 bound review to at most two rounds and send repeated failures back to the app.

## Consequences
Full runs see the stage order in their standing workflow and can check each gate with a named
command; lean runs are unchanged. Hard gate-level enforcement of commit or push is deliberately
absent, so the finalization check relies on the workflow rule, `rig spec validate` and the git
hooks. No exit code, `--json` event or tool changes.

## Touched rules
- H6-STAGES
- H1-LOOP
- H3-GUARD
- H4-PHASES
- H5-VERIFY
- M1-SINGLE
