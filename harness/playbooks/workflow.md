---
version: 1
---

# Workflow

Use this playbook to plan, delegate, and close implementation. The orchestrator's role and delegation rules are in `{{RIG_HOME}}/contract.md`.

Paths written as `{{RIG_HOME}}/...` in this playbook and other playbooks name the harness home. Harness assets are read in place from `{{RIG_HOME}}` (overridable with `RIG_HOME`), not rendered; `rig info` confirms the harness home, and there is no remote sync.

Every step that applies runs. A change above the single-file exemption takes plan review and the review step; a single-file change under the exemption takes no reviewer, unless the security route sends it to `security-reviewer` on the security checklist, and still writes the plan, starting from its defaults when it has 2+ steps. A change whose review step did not run is reported as a defect in the run.

## The run graph

The workflow is a directed graph. Resume is the entry node and writes no mark. The six-node chain and stored-legacy reads are common; the transitions, skips, stop read-through, and per-phase budgets in the following paragraphs are schema-1-only, with the schema-2 exception below. One node is each numbered step 1 through 6, in fixed order; no node is merged or added, and a node is skipped only through one of the two skip cases in this section, including the single-file exemption in `{{RIG_HOME}}/contract.md`. Each node runs once per pass and writes its artifact and its mark. A skipped node does not run and is recorded in the `skipped` field of the mark that passes over it. A budgeted loop edge (plan review to plan, review must-fix to build) re-enters only its owning node within its two-round budget; the observation upgrade to policy stops at two failed fix attempts. A gate failure return repeats only to fix the failed check. Every gate is a command or read-back whose output is the edge: a failed check returns to the node that owns the fix.

The branch edges are:

- Step 1 (plan) check-plan gate: passes to step 2, or returns to step 1.
- Step 2 (plan-review): a must-fix verdict returns to step 1, or proceeds to step 3.
- Step 3 (build) implementer-check gate: passes to step 4, or a failed check returns to step 3.
- Step 4 (review): a must-fix verdict returns to step 3 and resumes the unit's implementer session, or proceeds to step 5.
- Step 5 (verify): a failed check returns to step 1 on a plan defect or step 3 on a build defect, or proceeds to step 6.
- Step 6 (commit): finishes the run.

`rig mark` enforces this graph at write time: the normal successors run `plan` -> `plan-review` -> `build` -> `review` -> `verify` -> `commit`, and `commit` has no successor. A fail return on `plan-review` marks `plan`; a fail return on `review` marks `build`; a failed `verify` returns to one of its owning nodes, `plan` or `build`, and after the fix the run reaches `verify` again through `review`. A rejected mark exits 2, appends nothing, names every allowed next phase or that the task is done at `commit`, and points at `rig next --task <TASK-id>`. `--status ok` and `--status fail` are accepted only on `plan-review`, `review`, and `verify`; omitting `--status` writes no `status` key. Stored legacy marks (`proceed`, `invariants`, `dispatch`, `handoff`) stay readable by `rig ledger check`, `rig next`, and `rig graph`, but `rig mark` accepts the six current phases and `stop` only and rejects a legacy phase on a new mark. A task whose last stored mark is a legacy phase advances into the current chain: `proceed`, `invariants`, or `dispatch` to `build`, and `handoff` to `commit`, with no `--skip`.

`--skip <phase,phase>` on `rig mark` lists the exact phases passed over between the normal next phase and the requested phase, in chain order, and requires a non-empty `--note`; the record stores them in `skipped`. New marks allow only the two single skip moves: `plan` -> `build` with `--skip plan-review` and `build` -> `verify` with `--skip review`, both single-file exemption cases in `{{RIG_HOME}}/contract.md`; multi-phase skip lists are stored-legacy compatibility only, readable in stored records and never accepted on a new mark. `--skip` is rejected on a first mark, on a fail return, on `stop`, from a stopped state, and while any fail return is unresolved. A fail return is unresolved from a `fail` mark on `plan-review`, `review`, or `verify` until that same phase records without `fail`; while any fail return is unresolved, `rig mark` rejects `--skip` and names the unresolved phase.

`mark stop` is legal after any phase except `commit` and is not legal as a second consecutive `stop`; the transition check and `next` read trailing `stop` marks through to the marks before them, so a stopped task resumes at the mark its pre-stop state reaches, and `next` prints that resume mark command or the owning-node marks after a failed verify on the stopped line. A stop after a fail cap keeps the cap stopped payload and adds the stop note, and its human line prints no mark command. On a task with no marks in the project ledger, the first mark is `plan`, or `stop`; any other phase in the chain, including `commit`, is a first mark only with a non-empty `--note` naming the task's recorded phase chain.

### Schema-2 scope-locked graph

`rig mark plan-review --task TASK-N --status ok --lock-scope` reruns `rig check-plan TASK-N` and writes a ring 0.17.14 SHA-256 over canonical Implementation Plan plus AC numbers/text. Checkbox state, frontmatter, notes, and final summary are excluded. Later marks and `next` reject drift without append, except `rig mark stop --task TASK-N --terminal`. Schema 2 requires `scope` as exactly 64 lowercase hex characters; `resume` and `terminal` appear only as `true`. Schema 1 rejects those keys and keeps its existing JSON bytes and transitions.

One global correction budget of two fail marks spans `plan-review`, `build`, `review`, and `verify`, including pre-lock history. The second fail is recorded and stops `next`; later non-stop marks are rejected. Locked status is accepted on those four phases. Locked `build`/`review`/`verify` fails return only to `build`. Post-lock `plan-review` fail is rejected. Every locked skip is disabled and `commit` is terminal.

A plain locked `stop` takes neither `--skip` nor `--resume`. A generic locked stop resumes only with a new mark of the pending phase, `--resume`, and an `Owner resume: <reason>` note: `rig mark <pending-phase> --task TASK-N --resume --note "Owner resume: <reason>"`. Terminal, cap, and commit states cannot resume. Schema-1-only tasks retain per-phase caps, verify branches, skips, and automatic stop read-through. NextPayload adds skip-serialized `scoped`, `corrections`, `resume`, and `terminal` fields; legacy JSON keeps them absent.

Where the repository has `backlog/`, at a stop condition in `{{RIG_HOME}}/contract.md`, record the obstacle, options, and next action in the task notes with `backlog task edit <id> --append-notes "Stopped: <obstacle>; options: <choices>; next: <action>"` before `rig mark stop --task <TASK-id>`.

When the repository has `backlog/`, step 1 completes only when `rig check-plan <TASK-id>` exits 0. Without `backlog/`, step 1 keeps the plan and its `### Graph` block in the task note and skips the gate.

Each node writes one ledger mark with `rig mark <phase> --task <TASK-id>`: `plan` for step 1, `plan-review` for step 2, `build` for step 3, `review` for step 4, `verify` for step 5, `commit` for step 6, and `stop` at a stop condition.

`rig next --task <TASK-id>` prints the next node from the task marks and reads only; it writes no ledger line.

Three loop edges carry a budget:

- Plan review to plan: a must-fix verdict re-enters step 1 for at most two rounds; at the second round apply the must-fix and record `plan-review` with `--status ok` per step 2, while a second fail mark reaches the cap and stops at a stop condition in `{{RIG_HOME}}/contract.md`.
- Review must-fix to build: a must-fix verdict re-enters step 3 for at most two rounds and resumes the unit's implementer session; the correction check resumes the raising reviewer's session with only the delta; reaching the cap stops at a stop condition in `{{RIG_HOME}}/contract.md`.
- Observation upgrade to policy: the automatic upgrade pass in `{{RIG_HOME}}/playbooks/observations.md` stops at two failed fix attempts on the same edit, as that playbook states.

## Roles

The workers `implementer`, `scout`, `planner`, `plan-critic`, and `review-coordinator`, and the reviewers `spec-reviewer`, `taste-reviewer`, `test-reviewer`, `docs-reviewer`, `uiux-reviewer`, `security-reviewer`, and `performance-reviewer`, are defined in `{{RIG_HOME}}/agents/<name>.md`. The implementer is the only editing role. `spec-reviewer` owns S1-S6, `security-reviewer` owns S7, and `performance-reviewer` owns S8. Native `Agent` resolution is the role card's `model:`, then the request's `model`, then the parent model; `rig role --model` wins over the card model. A native `Agent` call clamps an above-ceiling `max_turns` request to an explicit role ceiling, and only an increase above an explicit ceiling requires an owner card-ceiling edit reported with the run's report; a role without an explicit ceiling keeps its existing request/default raise path. `rig role --max-turns` is deliberately an unclamped CLI override that wins over the card value: pass it at or below an explicit ceiling; the CLI path does not clamp, reject, or enforce an increase. When a role cannot launch or complete, launch the same role again with an explicit different `model` override when the role is model-less; a native `Agent` call keeps role-pin precedence, so a pinned-model role uses a fresh `rig role --model <model>` whose CLI override wins over the card model; report the substitution as a defect in the run's report; no separate fallback role exists. The work you do yourself is not the review step.

Run a role with the native `Agent` tool when the session allows subagents, or as a shell subprocess with `rig role <name> --brief <file> --task-id <TASK-id> --out <file.json>`. The role reads `{{RIG_HOME}}/contract.md` plus its role body, writes a JSON result at `<run-dir>/result.json` and a copy at `--out`, and returns `role`, `exit_status`, `submission`, `steps`, `cost_usd`, and `trajectory`. For a fan-out, launch several background `Agent` calls in one response, or several role runs as background shell jobs in one bash step (`rig role ... --out a.json & rig role ... --out b.json & wait`), and read the results. Roles run in the shared checkout (`isolation=shared`); plain `git worktree` with the owner's go-ahead covers isolated worktrees, and the role runs there with `--cwd <path>`.

## Resume

At the start of a session, when the repository has `backlog/`, run `backlog instructions overview` and read the open Backlog task including handoff notes in its notes and final summary. Run `rig observe brief`. Verify the state with `git status -sb`, `git log --oneline -5`, the referenced Backlog tasks, and the checks they name. Leave changes you did not make alone and report them. Read open observations and run any ready automatic upgrade under `{{RIG_HOME}}/playbooks/observations.md` before starting new work; after a harness instruction changes, the asset is read in place from `{{RIG_HOME}}` (overridable with `RIG_HOME`), so the edit takes effect on the next `rig run` or `rig role`; run `rig info` to confirm the harness home, and there is no remote sync. When the repository has `backlog/`, run `rig next --task <TASK-id>` to print the next node from the task's ledger marks. When the project ledger has no marks for the task and its notes carry a `Phases:` line, read the last phase in that chain; when it is `stop`, read through trailing stops to the phase before and take its successor; record the phase after the last phase with `--note <chain>`; treat a chain ending at `commit` as done, with no mark.

After a session restart or compaction, finish the playbook reads that Delegation requires first, then review your session checklist before anything else and close it out: mark finished items done, drop abandoned items, clear the list when the whole list belongs to a finished job; only then create the new plan. Rig has no separate checklist tool; keep the checklist in the task notes or a scratch file with bash. Keep fewer than 8 open items; before adding one, when 8 or more are open or in progress, close them out first. Never remove an item to hide failed or blocked work. Before ending a turn, close every item as done, or blocked with a one-sentence reason; leave no item in progress. When working code is the deliverable, do not deliver only a plan. Do not skip a phase: plan, plan-review, build, review, verify, commit.

## Focused mode

Focused path is automatic only for one non-sensitive behavior up to 400 changed lines with `Host: rig` and `Budget: mode=focused, children=4, reviews=2, corrections=1, turns=40, minutes=30`, after `rig check-plan` passes. The single-file exemption omits `Host`/`Budget` and keeps its zero-review path.

Focused work stays in the main session by default and uses at most one implementer. It has no scout/planner/critic swarm. Fan-out is earned: 1-4 children only for independent deliverables with disjoint files and independent checks where parallel work shortens the critical path; more needs explicit owner approval. A specialist trigger moves work to standard mode. The orchestrator owns one-behavior classification and actual assignment count and stops at the cap. Current spawn has no host turn/count enforcement; actual host budget enforcement and live speedup are UNVERIFIED.

Focused review requires one plan spec-reviewer and one whole-diff spec-reviewer. Add `test-reviewer`, `docs-reviewer`, `security-reviewer`, `performance-reviewer`, `taste-reviewer`, and `uiux-reviewer` only for a concrete role trigger. Allow at most one correction re-review of only the changed delta and affected evidence. Unchanged packets and approvals remain valid while their hashes are unchanged. This is separate from the schema-2 global two-fail budget; the focused `corrections<=1` allowance is one delta re-review, not two fails.

Sensitive paths, multiple behaviors, diffs over 400 lines, or budget excess use standard gates unless the owner approves another path in the current turn. Above 400 lines, reduce or split by behavior; never multiply roles to cover overflow and never create follow-up tasks automatically. Stop for an owner scope decision when it cannot fit.

Focused work creates no automatic Backlog tasks or observation upgrades. Capture observations without running upgrades. Notes-only closeout does not rerun unchanged code checks; code or instruction edits rerun affected checks. Every standard-mode, security, Git, and owner-read gate remains in force.

## Steps

1. **Write the plan.** Write it before the first edit; reading, searching, and running read-only commands to write it is expected. Confirm the working directory and the branch before the first edit.

   The plan names what changes, in which files, the steps with their checks, the exit condition as a command whose success settles it (`Done when: <command>`, a read-back for a document), a default for each open decision, the sketch each routed playbook defines, and what is out of scope.

   The plan carries a plan-readiness card of at most 12 lines as a fenced block at the start of its plan; its template has exactly 12 fields, one per line, in this fixed order:

   ```text
   Goal: <one sentence>
   Scope: <what the change does>
   Requirements: <acceptance criterion id and requirement>
   Files: <each owned path: the change>
   Units and waits: <unit IDs, waits, and the Fan-out line>
   Routed playbooks: <playbook paths and skills>
   Defaults: <open decision and chosen default>
   Out of scope: <non-goals>
   Risks: <unverified assumptions and known limits>
   Checks: <done-when and routed check commands>
   Host: rig
   Budget: mode=<standard|focused>, children=<positive integer>, reviews=<positive integer>, corrections=<positive integer>, turns=<positive integer>, minutes=<positive integer>
   ```

   When present, Host and Budget appear once each and together in the opening readiness card; check-plan accepts exactly `Host: rig` and `Budget` keys in fixed order `mode,children,reviews,corrections,turns,minutes`. Mode is `standard` or `focused`. The five numeric values are positive integers, the graph turn sum must fit `Budget` turns, and `children >= reviews + corrections`. Focused mode requires one graph unit, `children<=4`, `reviews=2`, `corrections<=1`, `turns<=40`, `minutes<=30`, and no sensitive graph file. Standard mode and plans without `Host`/`Budget` keep legacy validation and do not load the sensitive list.

   Focused sensitive loading uses the existing harness resolver and the exact `## Sensitive paths` section in `HARNESS.md`. Matching is lexical: empty segments and `.` disappear, interior `..` is resolved; absolute, empty, and parent-escape paths are refused only in focused matching, and directory entries match the directory and descendants. Symlink and case-insensitive filesystem aliases remain UNVERIFIED limits. Missing, unreadable, malformed, or empty sensitive lists fail with a named check-plan problem.

   Standard declarations use `Budget: mode=standard, children=<positive integer>, reviews=<positive integer>, corrections=<positive integer>, turns=<positive integer>, minutes=<positive integer>`; focused declarations replace `standard` with `focused` and obey the caps above. The automatic focused declaration appears in Focused mode.

   When the project has a knowledge file, read it before the plan, as the `project-knowledge` skill says.

   In standard mode, run the information sweep before drafting: read the task entry, relevant repository files, git status and recent history, and open observations; resolve every unknown a repository read, command, or public source can settle; record every user-only unknown with a recommended default. Do not ask a question a command can answer. Run the command, and report the result. When the sweep spans two or more independent areas, name 2 to 4 areas, one unit entry per disjoint-file unit, and 2 to 4 lenses, then fan out with direct native `Agent` calls in one response or background `rig role` shell jobs: one read-only `scout` per area, one read-only `planner` per unit, one `planner` for synthesis, and one `plan-critic` per lens. No saved workflow or script orchestrates these waves; read the files that decide the plan yourself, verify each draft against the repository, and write the merged plan, its card, and its graph yourself. Read-only recon runs beside plan review. When a task is difficult, mature, or controversial, plan, execute, and verify it like any other.

   - **Route the task.** Read the playbook for each condition that matches, and include its sketch when the playbook defines one:
     - product scope, a user flow, or a new or changed AI feature: `{{RIG_HOME}}/playbooks/product.md`;
     - new modules, public interfaces, or types that cross a module boundary: `{{RIG_HOME}}/playbooks/design.md`;
     - a new or changed module, service, dependency, persistent store, cross-module contract, or LLM feature: `{{RIG_HOME}}/playbooks/architecture.md`;
     - a screen, component, layout, style, interface copy, or flow: `{{RIG_HOME}}/playbooks/ui.md`;
     - documented behavior, a recorded choice, or a falsified hypothesis: `{{RIG_HOME}}/playbooks/docs.md`; any document, playbook, prompt, or multi-line commit message: `{{RIG_HOME}}/playbooks/writing.md`;
     - a bug fix or a failure whose cause is unknown: `{{RIG_HOME}}/playbooks/debugging.md`;
     - shipping code or tests: `{{RIG_HOME}}/playbooks/testing.md`;
     - any work that writes two or more files, or several ready Backlog tasks: `{{RIG_HOME}}/playbooks/parallel.md`;
     - a unit that runs a server, database, or other stack, or a task that changes workspaces: `{{RIG_HOME}}/playbooks/workspaces.md`;
     - a change that touches authentication, authorization, secrets, untrusted input, network exposure, crypto, personal data, or a new dependency, hardens or exposes a host, or is a security fix: `{{RIG_HOME}}/playbooks/security.md`;
     - a change to a request path, loop, query, index, cache, batch, concurrency limit, benchmark, startup or bundle step, or a latency, memory, or scale limit, or a performance claim: `{{RIG_HOME}}/playbooks/performance.md`;
     - editing any instruction file: load the `instruction-craft` skill at `{{RIG_HOME}}/skills/instruction-craft/SKILL.md` before drafting the wording;
     - changing this harness or another agentic system: its workflow, decision routing, agent roles, context handoff, autonomy boundaries, guardrails, review loop, or learning loop: load the `agentic-system-design` skill at `{{RIG_HOME}}/skills/agentic-system-design/SKILL.md`;
     - the user asks whether something works in the running app, or the change touches a feature in the target app's feature map: load the `verify-app` skill at `{{RIG_HOME}}/skills/verify-app/SKILL.md`; when `verify/features.tsv` or `verify/drive.py` is absent, the plan adds them to the change.

   A run that asks for a grant goes through the gate first: does a check exist that can fail? Does one command print a number that improves? Both yes picks the loop shape (`{{RIG_HOME}}/playbooks/loop.md`); a check with no number picks this plan-build-review flow; no check means no unattended run, and the plan is built with the user present. The plan records the shape and, for a granted run, the judge files (tests, the metric script, fixtures, data, the exit command) as read-only for the run, the budget (time, tries, kill limit per try), and the stop conditions. Enforce the budget outside the agent. A loop run also names the metric command and the may-change list.

   Under a grant, proceed through reversible steps without asking; do the step, and write its row to the decision trail. Keep going after the first implementation lands to a stop condition or completion, and do not relax the exit condition to call a run done; report an unfinished run with the evidence that blocks it. When a plateau hits (`{{RIG_HOME}}/contract.md`), change the approach. Write the decision trail as `{{RIG_HOME}}/playbooks/loop.md` says; a loop try follows that playbook.

   Where the repository has `backlog/`, reuse an open task that covers the work or create one with `backlog task create "<title>" --plain`, then start it with `backlog task edit <id> -s "In Progress" -a @thelong`, record the plan with `backlog task edit <id> --plan "<steps>"`, and record the acceptance criteria with `--ac`. Then record the session steps in your session checklist (bash or the task notes, with no separate checklist tool); reuse an open item that covers the work and add one only for work the list does not have. Record the assumptions and defaults in the plan. Use grilling when the user asks for it or when a user-only answer with no safe default blocks the plan; ask the whole frontier in one round with a recommended answer per question. When `command -v backlog` fails, install it with `npm i -g --prefix ~/.local backlog.md`, confirm `~/.local/bin` is on PATH, and run `backlog instructions overview` at the start of each conversation; read `task-creation`, `task-execution`, or `task-finalization` before the matching action, use `backlog <command> --help` for an unfamiliar command, and edit tasks only through the CLI.

   Plan as a graph. Write it in three passes, in this order, in the shape `{{RIG_HOME}}/playbooks/parallel.md` shows:

   - **Name the files before the steps.** List each changed file with what changes in it. Put two steps that need the same file into one unit, whatever the file is: code, a shared test helper, a registry, a fixture, or a document. A docs-only change is a unit of its own.
   - **Group into units by file set.** A unit is the smallest self-contained deliverable: one behavior with its code, tests, and docs in one role run. A piece every unit needs (a constant, a type, an enum, a helper, a fixture, a schema) is its own first unit. One Backlog task can fan out into several units. Name each unit's owned files, check command, isolation (shared checkout, worktree, or workspace), turn budget, and the unit it waits for, if any.
   - **Write the steps inside each unit.** A step names one file and one edit. A unit's steps run in the order the unit lists its files.

   End the plan with its `Fan-out:` line, in the form `Fan-out: F first; A, B, C after F in one message`. When no unit waits, write `Fan-out: A, B, C in one message`. When the work does not split, write `Fan-out: one unit, because <the one file or key>`. When two or more ready units run serially, the line names why in one clause.

   The plan carries the mandatory `### Graph` block below, and step 1 runs the check-plan gate stated in `## The run graph`. The `Fan-out:` line sits after the closing fence, outside the fenced `rig-graph` block.

   `rig mark plan --task <TASK-id>`
2. **Review the plan.** In standard mode, launch `spec-reviewer` before any code exists, except for a single-file change under the exemption, as a background native `Agent` call or a `rig role spec-reviewer --brief <file> --task-id <TASK-id> --out <file.json>` job. Launch `taste-reviewer` the same way when the plan carries an architecture sketch or a code-shape choice the user will see. Launch `uiux-reviewer` when the plan touches anything `{{RIG_HOME}}/playbooks/review.md` step 1 gives that reviewer. Pass the budget from `{{RIG_HOME}}/playbooks/review.md` step 3 with `max_turns` on the native `Agent` call or `--max-turns <n>` on `rig role`, following that step's path-specific ceiling rule, read each JSON result file, fix what they find, and continue without a user approval gate; report what you rejected and why in the final report. Send the plan-review brief through the template in `{{RIG_HOME}}/playbooks/review.md`: it carries the plan's plan-readiness card and a `Check:` line naming the `rig check-plan` gate result (`gate skipped: no backlog/` when the repository has no `backlog/`), not the whole task.

   When a must-fix verdict returns the work to step 1, add `--status fail` to the mark command; at the second round, apply the reviewer's must-fix in the plan, then mark `plan-review` with `--status ok` and a note that the two-round budget forbids a third verdict round.

   `rig mark plan-review --task <TASK-id>`
3. **Build units with tests first.** Build on the reviewed plan. Apply each plan default and each reviewer's user decision with a safe default, record the choice in the task notes, and continue. When a user-only answer with no safe default blocks the next edit, ask the whole set once in one numbered message with a recommended answer per question, and stop only for that answer. Where no stop condition in `{{RIG_HOME}}/contract.md` holds, do not wait at a checkpoint; start the build.

   For shipping code, write the invariants as failing tests and watch them fail, following `{{RIG_HOME}}/playbooks/testing.md`; every implementer also works test-first. The failing tests are the verified first edit that proves the approach. When a check fails for a reason the plan does not name, follow `{{RIG_HOME}}/playbooks/debugging.md`.

   In standard mode, hand off to the implementer for a delegated change. Give it the reviewed plan; a map of the relevant files and what matters in each; rejected approaches and why; the landed first edit and its verification; the remaining steps and their checks. Write each unit's brief to a file, then launch every ready unit of a task and every ready feature stream in one step as background `Agent` calls or background `rig role implementer --brief <file> --task-id <TASK-id> --out <file.json> --max-turns <n> &` jobs, following `{{RIG_HOME}}/playbooks/parallel.md`; name each unit's owned files, isolation, and turn budget in the brief, and read each result (`role`, `exit_status`, `submission`, `steps`, `cost_usd`, `trajectory`). A serial single implementer is the exception the plan justifies in one clause.

   Run the waves as direct native `Agent` calls or background `rig role` shell jobs: spawn every ready unit's `implementer` in one message, and launch a unit's routed reviewers in parallel only after its check passes. When two or more reviewer reports cover one unit, one `review-coordinator` consolidates duplicates, conflicts, findings, coverage, and user decisions only and returns no verdict; the orchestrator computes the verdict and states the decision.

   Run `{{RIG_HOME}}/playbooks/parallel.md` when several Backlog tasks are ready, and start feature streams for the ready tasks within the active role-run cap in `{{RIG_HOME}}/contract.md`.

   When a stream needs a running stack, name every worktree the batch needs in the current-turn go-ahead request, create its worktree before launching the implementer, commit step 3's failing tests on the worktree branch, and put the worktree path, branch, URL when it serves one, and check command in the brief, following `{{RIG_HOME}}/playbooks/workspaces.md`.

   For a single-file change under the exemption in `{{RIG_HOME}}/contract.md`, record `build` with `--skip plan-review` and a non-empty `--note` per the skip cases in `## The run graph`.

   `rig mark build --task <TASK-id>`
4. **Review.** Review using `{{RIG_HOME}}/playbooks/review.md`. Review each landed unit or stream while others keep running; launch every reviewer of a round in one step as background `Agent` calls or background `rig role` jobs (`&` ... `wait`), and launch under-cap split batches concurrently, per `{{RIG_HOME}}/playbooks/review.md`. A single stream takes its own round; a batch takes one round only when its combined diff stays within the 400-line cap, with one verdict per stream or tree. When a must-fix verdict returns the work to step 3, resume the unit's implementer session with the accepted finding, and resume the raising reviewer's session for the correction check with only the delta and the new revision; re-brief a fresh agent only when resume cannot run and report the fallback.

   Focused mode uses the whole-diff spec-reviewer here and allows only the delta correction re-review described above; standard reviewer waves remain unchanged.

   When a must-fix verdict returns the work to step 3, add `--status fail` to the mark command.

   `rig mark review --task <TASK-id>`
5. **Verify and stop.** Read the diff, run proportionate checks, and trace the affected path when needed. Run the build, lint, typecheck, and test checks the repository documents or the change needs. When one is missing or disabled, follow `{{RIG_HOME}}/playbooks/testing.md`. When the plan routes `{{RIG_HOME}}/playbooks/performance.md`, run its performance check and report the before and after numbers with the interval or spread and the memory reading; report a claim with no such measurement as unverified. Report the real output, a failure included. For a fan-out, run the global baseline check over the whole changed set before the combined-tree check, following `{{RIG_HOME}}/playbooks/parallel.md`. When the plan has a `Done when` line, mark each clause of it met or not met against the check output, and end the report with one line naming what the checks did not cover. When the user asks whether a feature works in the running app, load the `verify-app` skill. When a check fails for a reason the plan does not name, follow `{{RIG_HOME}}/playbooks/debugging.md`. A loop run verifies once, at the end, on the best kept commit (`{{RIG_HOME}}/playbooks/loop.md`). Run a check; do not sit through it. Do not wait out a long real period (timer, cron, timeout, retry backoff) to prove it works: copy the artifact with a short period, or read the scheduler's computed next elapse, then delete the copy. A test that would block for minutes is a test to redesign. Once current criteria and checks pass, remove dispensable work and stop. Run a command in the foreground with bash when the next step needs its output; when a command can hang, run it as a background shell job (`<command> &`) under `timeout 600`, or `timeout 7200` for a server or watcher, and record its PID. Do not start a multi-model workflow unless the user asks; rig has no multi-model workflow. Before reporting done, stop any running server, watcher, or background job you started with `kill` and `wait`. When a task fails, times out, or is killed, report its real terminal state. Group related files or guesses into one role run; every role run spends tokens.

   When a verify check fails and the work returns to its owning node, add `--status fail` to the mark command. After a failed verify mark, re-enter its owning node, `plan` or `build`, fix the defect, and reach `review` again before recording `verify`; see `## The run graph`. For a single-file change under the exemption in `{{RIG_HOME}}/contract.md`, record `verify` with `--skip review` and a non-empty `--note`.

   `rig mark verify --task <TASK-id>`
6. **Hand off and commit once.** Hand off the session state where the next session will find it: the task notes, which hold the plan, acceptance criteria, verification evidence, and final summary. Do this once the change is verified. Where the repository has `backlog/`, check each met criterion with `backlog task edit <id> --check-ac <n>`, append the verification evidence with `--append-notes`, and write the final summary with `--final-summary`. Append the recorded phase chain to the task notes as `Phases: <phase> -> ...`, joining the reached `phase` values in order from `rig graph --task <TASK-id> --json`.

   After the spec is done, reviewed, and verified, run the retrospective in `{{RIG_HOME}}/playbooks/observations.md`: fix in this change any correction or stale line that is within scope; write one open observation for each lesson the change does not fix. Run `rig observe brief` and note when `review due: yes`. Update the project knowledge file in the same commit when the work changed how the project works, as the `project-knowledge` skill says. Where the repository has `backlog/`, mark the task done with `backlog task edit <id> -s "Done"`. Land the work as one local commit without asking, made with `git commit`; push, merge, or another gated git action stays on the user's explicit go-ahead. Work on a worktree branch commits there per `{{RIG_HOME}}/playbooks/workspaces.md`. An automatic upgrade also commits its resolution moves, as `{{RIG_HOME}}/playbooks/observations.md` says. After that commit, unless this change is itself an automatic upgrade, run the automatic upgrade pass in `{{RIG_HOME}}/playbooks/observations.md` for the clearest open observation the gate allows, or drain the queue when `rig observe brief` reported `review due: yes`. Report `observations: none` when no entry was written or resolved; otherwise name each entered or resolved observation.

   For focused work, apply the no-side-quests exception above: capture observations but do not create tasks or run automatic upgrades, and use notes-only closeout without rerunning unchanged code checks.

   `rig mark commit --task <TASK-id>`
