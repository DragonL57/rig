---
id: TASK-8
title: Strengthen residual workflow and subagent test coverage
status: To Do
assignee:
  - '@thelong'
created_date: '2026-12-26T01:47:00Z'
updated_date: '2026-12-26T04:02:00Z'
labels: []
dependencies: []
priority: low
type: task
ordinal: 8000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Optional follow-ups from the TASK-6 R review consolidation; none blocks TASK-6 acceptance and no behavior change is authorized by this task's creation.

Candidate structure work: derive LEDGER_PHASES from the existing phase lists instead of hand-copying; make legacy_next one explicit match; simplify the corrected legacy branch's nesting without changing its verified messages.

Candidate test-strength work: add the subagent request-count assertion; make the CLI malformed-ledger mark case use an otherwise-valid mark; tighten the multi-skip needle; add proceed/handoff and named stop-rule cases; pin fail-ban lifting including status-less re-marks (agent-state 4f294ac tools/riglog.py:364-374 discards on any later non-fail mark); mirror check.records == 0 and read-error needles for bad-schema/unknown-field cases; deduplicate legacy-tail fixture tables; assert Mermaid class lines directly instead of counting the substring reached; pin the distinguishing `is the resume phase after '<tail>'` clause; decide and document whether runs of four or more question marks should remain outside placeholder lint; verify max_turns Some(0) admissibility; and optionally cover reversed 3+ lists and non-adjacent duplicates beyond TASK-6's named matrix.

Pre-existing environment issues are tracked separately in observations/20261226T012957Z-sleep-based-subagent-tests-flake-under-load.md and observations/20261226T014315Z-install-test-depends-on-ambient-shell.md. Any synchronization or install-test edit needs its own plan, owned files, regression evidence, and review. Source: TASK-6 R review coordination, with zero open must-fix findings and full line coverage in four sub-400-line batches.
<!-- SECTION:DESCRIPTION:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
## Optional residuals from TASK-6 C-tests-roles (not TASK-6 acceptance work)

- Evaluate splitting or renaming `role_inventory_documents_twelve_roles_and_bounded_overrides`, which also pins coordinator, security-route, and fan-out behavior.
- Preserve the current exact security-route counts and byte-identical sentence pins unless a future reviewed change deliberately changes those requirements; their maintenance brittleness is known.
- Consider adding an assertion for the CLI qualifier `pass it at or below an explicit ceiling` and the clause that the CLI does not clamp, reject, or enforce an increase.
- Evaluate optional text-level pins for a thirteenth role and for `The implementer is the only editing role`; these were review observations, not demonstrated TASK-6 defects.

## Optional residuals from TASK-6 C-tests-workflow (not TASK-6 acceptance work)

- Fix the readiness-card counter so whitespace-only fence-indentation lines are excluded; add an exact 12-field boundary case and anchor extraction on the full cap sentence or a field-bearing fence. Orchestrator probe: current 10 fields count 11; hypothetical 12 fields count 13.
- Scope sensitive-path assertions to the Sensitive paths section or bullet form. Orchestrator probe: the current section has 10 correct bullets, but removing `harness/agents/` or `docs/design.md` from that section leaves all 10 file-wide contains pins green.
- Consider adding planner-wave pins for **one read-only `planner` per unit** and **one `planner` for synthesis**; the current C brief requires the asset text, not a separate assertion.
- Evaluate per-wave fan-out assertions instead of relying only on the global count of two, and improve the positional readiness-fence anchor.
- Preserve the intentional exact-count and byte-identical sentence pins unless a future reviewed requirement changes them.

## Optional residuals from TASK-6 O correction review (not TASK-6 acceptance work)

- Recast reviewing.md A3's restored trigger as parallel noun phrases, for example **a shipping behavior change or a change to tests or test infrastructure adds `test-reviewer`**, and update its needle in lockstep. Five correction reviewers identified the current grammar as minor; routing meaning is correct.
- Apply review.md's **and in both cases the pre-launch `git status --porcelain` listing** clarification to parallel.md's pre-dispatch gate and add a consistency pin. The parallel wording predates this delta; docs and performance identified the remaining ambiguity as minor.
- Evaluate broader automatic-runtime-report ban phrasings, the regression test's name versus its step-2 Check coverage, and the redundant shorter git-status needle. These are cosmetic or substring-drift residuals, not open must-fix findings.
- Carry forward the round-1 optional items: forward-guard labeling, coordinator-statement deduplication, default-RIG_MODEL prose, and exact-pin maintenance.

## Deferred A-cards residuals from TASK-6

Deferred by the TASK-6 orchestrator under the owner's stop-expanding instruction; do not implement them in TASK-6:

- `harness/agents/docs-reviewer.md:15` and `harness/agents/spec-reviewer.md:18` inline default homes `backlog/docs/specs/` and `backlog/decisions/`, duplicating `docs.md` authority (docs-reviewer minor).
- `harness/agents/test-reviewer.md:28` V8 overlaps `performance-reviewer.md:7,15` on benchmark-evidence authority (docs-reviewer minor).
- `harness/agents/test-reviewer.md:21` V1 points to nonexistent `testing.md step 1`; pre-existing except for the added `{{RIG_HOME}}` prefix (docs-reviewer minor).
- `harness/agents/taste-reviewer.md:25` has extra backticks around `design.md`/`architecture.md` not required by the three-attribution correction (spec-reviewer minor).
- `harness/agents/taste-reviewer.md:23` T7 attributes a list including `types` and `contrast` to `contract.md`, but the contract carries no corresponding types rule and no `contrast` occurrence; the list is pre-existing and the re-homing was the adjudicated A brief fix (taste-reviewer minor).
- `harness/agents/scout.md:7` says facts return `to the planner`, while the changed grilling skill dispatches scout directly from the briefing session; clarify the recipient (taste-reviewer minor).
- `harness/agents/test-reviewer.md` V2 contains the pre-existing unsourced `17% of real faults` claim (performance-reviewer residual).

The A-cards `review-coordinator.md:16` conflict-resolution wording is not deferred: TASK-6 accepted it as a required authority-boundary must-fix and authorized one focused correction.

## Deferred A-tests residuals from TASK-6

Deferred by the TASK-6 orchestrator after five clean reviews; do not implement them in TASK-6:

- Normalize CRLF and align header termination in `tests/assets_roles.rs` `front_matter_header` with the production parser, with a focused boundary case (spec/taste minor). Current cards are all LF; this is latent test-helper hardening.
- Resolve S7/S8 absence-pin semantics consistently across spec/security/performance. Conflict preserved: performance favors bare-substring absence on all three or documented asymmetry; test/taste favor marker-scoped ownership pins so cross-references do not fail; spec recommends keeping the mention ban or aligning it. Design assertions that distinguish ownership from mere mention rather than blindly choosing one substring form.
- Simplify the front-matter key assertions only if the intentional exact `version`/`description`/`max_turns` whitelist is preserved or deliberately changed through requirements. Test/taste found the forbidden-key loop redundant with length plus required keys; spec recommended keeping the closed whitelist.
- Remove or justify the five-token absence loop already enforced by `assert_asset_markdown` (taste/test; security observation).
- Remove or replace the substring-redundant `unmeasured claims` needle while retaining distinct S8 evidence (test minor).
- Strengthen coordinator schema pins for the merge-findings and merge-coverage bullets instead of relying on bare `consolidate`/`coverage` words (test minor). Preserve the required no-verdict/no-acceptance and orchestrator-resolver pins.

General substring/exact-pin maintenance remains optional TASK-8 work. D-owned `docs/design.md` and other authority documentation are required TASK-6 work and are not transferred to TASK-8.

## Correction to prior A residual transcriptions

- For the five-token absence-loop residual, remove the erroneous `test` attribution: `task6-a-tests-test` did not file it. Correct attribution is `task6-a-tests-taste` as the filed minor and `task6-a-tests-security` as an examined observation; spec routed the topic to test, but test did not adopt it.
- Clarify the A-cards V1 residual: `harness/playbooks/testing.md` exists, but the coordinator found no `step 1` string in it. The residual is a stale step pointer, not a nonexistent file.
- Clarify T7: the coordinator found zero `contrast` occurrences in contract.md and one `types` occurrence at line 164 in an API-version rule, not the code-quality types rule at issue. Keep the attribution-accuracy residual optional.

## Deferred P residuals from TASK-6

Deferred by the TASK-6 orchestrator after five clean reviews; do not implement them in TASK-6:

- Extract a shared sorted-playbook-names helper or remove duplicate inventory evidence only if the landed requirement for the new routed-playbook test to assert the exact 18-file inventory and its independent failure evidence are preserved (taste/test minor). TASK-6 deliberately retains the brief-mandated duplication.
- Add a negative pin for the retired `handoff step 5` workspaces routing phrase, or a deliberately scoped `handoff step` sweep, with a partial-edit regression case (test minor). No such stale phrase exists in the current tree; D's required six-playbook read-back remains separate.
- Exact-string negative-pin maintenance for alternate stale phrasings remains optional hardening; current fail-closed grep evidence found no stale step references.

## Deferred D residuals from TASK-6

Deferred by the TASK-6 orchestrator; do not implement them in the focused D accuracy correction:

- Resolve the project-knowledge one-home tension for the mirrored phase/legacy/override text. TASK-6 deliberately keeps both landed homes under the plan and D brief. Future options are an authority pointer, a single-source plan amendment, or a consistency/drift guard between knowledge.md and design.md (spec/docs/taste/test/security).
- Scope the design.md Mermaid wording more narrowly for the dynamic `%% task <id>` comment and conditional `class ... reached` line, or include those dynamic lines in the example (test minor). The current six-node/five-edge/flowchart-LR claim is accurate.
- Add proportionate automated docs-to-code drift coverage for current-phase tables, fail-cap trigger wording, README ledger roles, and rendering-scope claims (test evidence gap). Current orchestrator scripts are one-off evidence, not repo tests.

The README ledger-role and rendering-scope corrections and both fail-cap trigger corrections are required TASK-6 accuracy work and are not deferred.

## Additional deferred D evidence coverage

Add a review-phase counterpart to the external cap counterexample probe and a trailing-stop-after-cap case when TASK-8 schedules residual coverage. The TASK-6 probe directly exercises plan-review: latest second fail stops, later ok advances to build, and later plan advances to plan-review. The symmetric review branch is verified by adjacent src/workflow.rs code and the existing repository suite, but no separate external review-phase counterexample was run. Security marked repo coverage of the post-cap resume nuance UNVERIFIED rather than proven absent. R-owned tests remain closed and unchanged in TASK-6.
<!-- SECTION:NOTES:END -->
