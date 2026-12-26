---
version: 1
---

# Review

Use this playbook when you launch or brief reviewers and when you handle their findings. The orchestrator judges what to act on; the plan's author defends the plan by default. Reviewers follow `{{RIG_HOME}}/playbooks/reviewing.md`.

## The standard

The approval standard is in `{{RIG_HOME}}/playbooks/reviewing.md`'s `The standard` section. You judge findings against the code, not the author.

## Steps

1. **Choose the reviewers.** The review runs in the run that built the change, once the stream or batch lands; the turn budgets in step 3 bound it, and there is no separate first-response deadline inside that run. A review requested outside the run that built the change starts when the orchestrator sends its brief, with no fixed response deadline. The orchestrator chooses the reviewers from the diff or plan. A diff review above the single-file exemption always owes `spec-reviewer` and `taste-reviewer` in parallel. A plan review always owes `spec-reviewer` and adds `taste-reviewer` only for an architecture sketch or user-visible code-shape choice. A single-file change under the exemption in `{{RIG_HOME}}/contract.md` sends no plan, diff, or message to a reviewer and takes no review step, except a change the security bullet sends to `security-reviewer`; A3's missing-reviewer finding does not apply to the exempt change. A review round stays within the active role-run cap in `{{RIG_HOME}}/contract.md`. Launch every reviewer of a round in one step as background `Agent` calls or background `rig role` jobs (`&` ... `wait`). Never launch every role by default and never start a reviewer per unit, per file, or per finding. The bullets below add a role to the baseline round only when the change touches what that role protects:
   - `test-reviewer` for every shipping behavior change, and when tests or test infrastructure changed;
   - `docs-reviewer` when a documented rule changed;
   - `security-reviewer` on the security checklist for a single-file or larger change that touches authentication, authorization, secrets, untrusted input, network exposure, crypto, personal data, or a new dependency, hardens or exposes a host, or is a security fix;
   - `performance-reviewer` only when the plan routes `{{RIG_HOME}}/playbooks/performance.md`;
   - `uiux-reviewer` when the change adds or alters anything a user sees or operates: a screen, component, layout, style, interface copy, or a flow.

   Focused review requires one plan spec-reviewer and one whole-diff spec-reviewer. Add `test-reviewer`, `docs-reviewer`, `security-reviewer`, `performance-reviewer`, `taste-reviewer`, and `uiux-reviewer` only for a concrete role trigger.

   Sensitive paths, multiple behaviors, diffs over 400 lines, or budget excess use standard gates unless the owner approves another path in the current turn. Above 400 lines, reduce or split by behavior; never multiply roles to cover overflow and never create follow-up tasks automatically. Stop for an owner scope decision when it cannot fit.

   For a change built by an implementer, the orchestrator confirms the evidence before any reviewer launches: it captures the pre-launch baseline (the launch commit SHA or a per-file sha256 manifest of the owned files, and in both cases the pre-launch `git status --porcelain` listing), runs or independently verifies the post-last-edit check and requires exit 0 after the last edit, and compares the implementer's certification block with the owned files and the recorded `Check:` line. Missing, stale, mismatched, or nonzero evidence returns the change to build; model-reported success alone is insufficient. Reviewers launch only after that check passes, as `{{RIG_HOME}}/playbooks/parallel.md` says.

   Reviewer choice is by role; `spec-reviewer` owns S1-S6 (product S6 only when the plan routes the product rules), `security-reviewer` owns S7, and `performance-reviewer` owns S8. The user reads a change touching a path on the sensitive-path list in `{{RIG_HOME}}/HARNESS.md`; no per-path owner file exists in this repository. Keep each reviewer to its role.

   A review round covers one landed stream while other streams keep running. One round may cover a batch only when the streams' combined diff stays within `{{RIG_HOME}}/playbooks/reviewing.md` E1's 400-line cap, the brief names each stream's revision and tree, and the round returns one verdict per stream or tree under A5's one approval per tree. When the combined diff exceeds the 400-line cap, split the round into under-cap batches by unit or stream and launch every batch's reviewers in the same step; mark a batch that cannot start within the active role-run cap `Unverified` until its own round. Never approve one tree from another tree's review.
2. **Brief each reviewer** with the template below. State in the brief the turn budget set in step 3, the efficiency instruction from `{{RIG_HOME}}/playbooks/reviewing.md`, and the shared-machine rules from the template. The reviewer chooses its checks and judges independently. When the change includes the target app's feature map `verify/features.tsv` and driver `verify/drive.py`, load `verify-app`, run it, and put its result under `Existing evidence:` with the screenshot path. Do not create map or driver files during review; report a missing map as an evidence gap. `Task and specification` carries what the change does and why; the public record is the Backlog task and the commit subject, as the repository's contribution conventions define. When a description no longer matches the diff, ask the author to correct it before the review starts. A plan review fills `Plan-readiness card:` with the plan's readiness card and `Check:` with the actual `rig check-plan <TASK-id>` gate result; a diff review carries the implementer's recorded `Check:` line from its certification block. Do not paste the whole task.
3. **Set the budget** in the launch call: 12 turns for a plan review, 20 for ordinary reviews, 30 for interface review, 8 for a correction check. Pass it as `max_turns` on the `Agent` call or `--max-turns <turns>` on the `rig role` command. Lower budgets freely. On a native `Agent` call, an explicit role `max_turns` ceiling is owner-controlled: a request lowers it but never raises it; an above-ceiling request is clamped to the ceiling, and the orchestrator reports the requested and effective budgets in the run's report; a real increase above that explicit ceiling needs an owner card-ceiling edit reported with the run's report; a role with no explicit ceiling keeps its existing request/default raise path. On `rig role`, `--max-turns <turns>` is deliberately an unclamped CLI override that wins over the card value: pass it at or below an explicit ceiling, because the CLI path does not clamp, reject, or enforce an increase. Roles run in the shared checkout (`isolation=shared`); a native `Agent` call resolves the model from the role card's `model:`, then the request's `model`, then the parent model, and `rig role --model` wins over the card model; plain `git worktree` with the owner's go-ahead covers isolated worktrees.
4. **Decide each finding.** Fix valid, in-scope, proportionate findings yourself on a change you write alone. Hand every other finding to an `implementer` role run. Reject a finding that is wrong, duplicated, out of scope, or disproportionate with a reason someone else can check against the code, the contract, or the evidence (for example "rejected: needs input above 65,535, which `parse.py:40` rejects"). Judge severity by the definitions in `{{RIG_HOME}}/playbooks/reviewing.md` rather than the reviewer's heading, and say when you reclassify a finding. For every user decision, apply the plan default, or the conservative option when the plan names none, record the choice and what the user could say instead in the task notes, and continue. Stop only at a stop condition in `{{RIG_HOME}}/contract.md`; put its options and costs in one message. Give every must-fix an explicit outcome; fix it, or stop and report the blocking finding without keeping a valid must-fix unresolved. A finding is settled by a change in the code or by a reason someone can check; a promise to clean up later is not a settlement. If the fix belongs outside this change, file the Backlog task and assign it to the author. If the author is right, drop the finding and say so. Keep report-only audits report-only until the user asks for changes.
5. **Check corrections locally.** After a must-fix lands, identify what changed and which findings or evidence it affects, and resume the reviewers that raised it with only that delta when native resume exists, with the correction-check turn budget from step 3 passed explicitly in the launch call; a `rig role` subprocess or a lost record gets a fresh full brief instead, reported as a fallback (on rig, `rig role <name> --brief <file> --task-id <TASK-id> --max-turns <turns> --out <file.json>`). Reopen settled or rejected findings only with new evidence. When two reviewers disagree on one finding, or the same finding returns twice, decide it only after one refutation from a reviewer on a different model.
   Allow at most one correction re-review of only the changed delta and affected evidence. Unchanged packets and approvals remain valid while their hashes are unchanged. This is separate from the schema-2 global two-fail budget; the focused `corrections<=1` allowance is one delta re-review, not two fails.

6. **Record the cost.** Append each review's `Turns` line, its wall-clock minutes, and any timed-out commands to the task notes, and record the reviewer result fields `exit_status`, `steps`, `cost_usd`, `submission`, and `trajectory` from the JSON result file. Record each finding's outcome beside them: fixed, waived, or wrong. The review baseline is the working diff.

## Brief template

```
Revision: <branch against its merge base, commit range on the default branch, or the working diff limited to the named paths>
Scope for this role: <what to judge; what belongs to other reviewers>
Task and specification: <IDs and paths>
Plan-readiness card: <the plan's readiness card, for a plan review>
Check: <command> -> exit <code>: <result line>
Existing evidence: <checks already run and their results>
Settled findings: <findings already decided, with their outcome>
Open questions: <what you want answered>
Shared machine: you are not alone in this repo. Do not edit outside your scope, do not launch other role runs, stop the jobs you started, and delete your temp files. Your report follows `{{RIG_HOME}}/playbooks/reviewing.md`.
Budget: <turns> turns. Work efficiently, as `{{RIG_HOME}}/playbooks/reviewing.md` says.
```

## Small changes

A change carries one thing, its tests, and the documentation that is no longer true, in one diff. Split the change at `{{RIG_HOME}}/playbooks/reviewing.md` E1's 400-line cap before review. `{{RIG_HOME}}/contract.md`'s single-file exemption is the floor below it. Keep a refactor and a behavior change in separate changes. `{{RIG_HOME}}/playbooks/workflow.md` owns how units are planned.

## When a reviewer cannot run

When a reviewer cannot launch or complete because its provider, quota, session, or model is unavailable, relaunch the same failed role with the same brief and card: pass the failed role's turn budget explicitly in the launch call (`--max-turns <turns>` on `rig role`, `max_turns` on the `Agent` call), under the step 3 rule for that path: a native `Agent` request is clamped to an explicit role ceiling, while `rig role --max-turns` is an unclamped override, so pass the CLI value at or below that ceiling, and name an explicit different model when the role's card names no `model:`. A native `Agent` call keeps role-pin precedence, so a pinned-model role uses a fresh `rig role --model <model>`, whose CLI override wins over the card model in `src/roles.rs::run_role`. Report every substitution as a defect in the run; the review still counts.

## Limits

Turn budgets and the timeouts in `{{RIG_HOME}}/playbooks/reviewing.md` are experimental. Do not rely on a turn limit to stop a long single command or an unproductive line of inquiry; it stops only a reviewer that keeps taking turns.

## Emergencies

An emergency is a small change that keeps a major launch alive, fixes a production bug that hurts users, addresses a legal obligation, or closes a major security hole. The definition is narrow: wanting to ship this week, a long-built feature, a reviewer in another timezone, a Friday afternoon, or a manager's soft deadline is not an emergency.

No expedited path exists: every change above the single-file exemption takes the review step (`{{RIG_HOME}}/playbooks/workflow.md`), and a sensitive-path change keeps the user's own read from step 1.
