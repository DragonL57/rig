---
version: 1
---

# Workflow

Use this playbook to plan, delegate, and close implementation. The orchestrator's role and delegation rules are in `{{RIG_HOME}}/contract.md`.

Paths written as `{{RIG_HOME}}/...` in this playbook and other playbooks name the harness home. Harness assets are read in place from `{{RIG_HOME}}` (overridable with `RIG_HOME`), not rendered; `rig info` confirms the harness home, and there is no remote sync in v1.

Every step that applies runs. A change above the single-file exemption takes plan review and the review step; a single-file change under the exemption takes no reviewer, unless the security route sends it to `spec-reviewer` on the security checklist, and still writes the plan, starting from its defaults when it has 2+ steps. A change whose review step did not run is reported as a defect in the run.

## The run graph

The workflow is a directed graph. Resume is the entry node and writes no mark. One node is each numbered step 1 through 9, in fixed order; no node is merged or added, and a node is skipped only through one of the four skip cases in this section, including the single-file exemption in `{{RIG_HOME}}/contract.md`. Each node runs once per pass and writes its artifact and its mark. A skipped node does not run and is recorded in the `skipped` field of the mark that passes over it. A budgeted loop edge (plan review to plan, review must-fix to implementer) re-enters only its owning node within its two-round budget; the observation upgrade to policy stops at two failed fix attempts. A gate failure return repeats only to fix the failed check. Every gate is a command or read-back whose output is the edge: a failed check returns to the node that owns the fix.

The branch edges are:

- Step 1 (plan) check-plan gate: passes to step 2, or returns to step 1.
- Step 2 (plan-review): a must-fix verdict returns to step 1, or proceeds to step 3.
- Step 3 (proceed) records `proceed` on the normal path, or `mark stop` at a stop condition.
- Step 4 (invariants): goes to step 5.
- Step 5 (dispatch) implementer-check gate: passes to step 6, or a failed check returns to the node that owns the fix.
- Step 6 (review): a must-fix verdict returns to step 5, or proceeds to step 7.
- Step 7 (verify): a failed check returns to the node that owns the fix, or proceeds to step 8.
- Step 8 (handoff): goes to step 9.
- Step 9 (commit): finishes the run.

`rig mark` enforces this graph at write time: the normal successors run `plan` -> `plan-review` -> `proceed` -> `invariants` -> `dispatch` -> `review` -> `verify` -> `handoff` -> `commit`, and `commit` has no successor. A fail return on `plan-review` marks `plan`; a fail return on `review` marks `dispatch`; a failed `verify` returns to one of its owning nodes, `plan`, `invariants`, or `dispatch`, and after the fix the run reaches `verify` again through `review`. A rejected mark exits 2, appends nothing, names every allowed next phase or that the task is done at `commit`, and points at `rig next --task <TASK-id>`. `--status ok` and `--status fail` are accepted only on `plan-review`, `review`, and `verify`; omitting `--status` writes no `status` key.

`--skip <phase,phase>` on `rig mark` lists the exact phases passed over between the normal next phase and the requested phase, in chain order, and requires a non-empty `--note`; the record stores them in `skipped`. The four skip cases are `plan-review` for the single-file exemption in `{{RIG_HOME}}/contract.md`, `review` for the single-file exemption in `{{RIG_HOME}}/contract.md`, `invariants` when the change ships no code, and `dispatch` when the main session writes the change itself (no delegated implementer). `--skip` is rejected on a first mark, on a fail return, on `stop`, from a stopped state, and while any fail return is unresolved. A fail return is unresolved from a `fail` mark on `plan-review`, `review`, or `verify` until that same phase records without `fail`; while any fail return is unresolved, `rig mark` rejects `--skip` and names the unresolved phase.

`mark stop` is legal after any phase except `commit` and is not legal as a second consecutive `stop`; the transition check and `next` read trailing `stop` marks through to the marks before them, so a stopped task resumes at the mark its pre-stop state reaches, and `next` prints that resume mark command or the owning-node marks after a failed verify on the stopped line. A stop after a fail cap keeps the cap stopped payload and adds the stop note, and its human line prints no mark command. On a task with no marks in the project ledger, the first mark is `plan`, or `stop`; any other phase in the chain, including `commit`, is a first mark only with a non-empty `--note` naming the task's recorded phase chain.

When the repository has `backlog/`, step 1 completes only when `rig check-plan <TASK-id>` exits 0. Without `backlog/`, step 1 keeps the plan and its `### Graph` block in the task note and skips the gate.

Each node writes one ledger mark with `rig mark <phase> --task <TASK-id>`: `plan` for step 1, `plan-review` for step 2, `proceed` for step 3's normal path, `invariants` for step 4, `dispatch` for step 5, `review` for step 6, `verify` for step 7, `handoff` for step 8, `commit` for step 9, and `stop` for step 3 at a stop condition.

`rig next --task <TASK-id>` prints the next node from the task marks and reads only; it writes no ledger line.

Three loop edges carry a budget:

- Plan review to plan: a must-fix verdict re-enters step 1 for at most two rounds; at the second round apply the must-fix and record `plan-review` with `--status ok` per step 2, while a second fail mark reaches the cap and stops at a stop condition in `{{RIG_HOME}}/contract.md`.
- Review must-fix to implementer: a must-fix verdict re-enters step 5 for at most two rounds; reaching the cap stops at a stop condition in `{{RIG_HOME}}/contract.md`.
- Observation upgrade to policy: the automatic upgrade pass in `{{RIG_HOME}}/playbooks/observations.md` stops at two failed fix attempts on the same edit, as that playbook states.

## Roles

The specialists `implementer`, `taste-reviewer`, `spec-reviewer`, `docs-reviewer`, `test-reviewer`, `uiux-reviewer`, and `fallback-runner` are defined in `{{RIG_HOME}}/agents/<name>.md`. The implementer is the only editing role. Each specialist runs the model in its agent definition's `model:` front matter, or the backend's `RIG_MODEL` when it names none. Give `fallback-runner` an explicit model different from the writer's. The work you do yourself is not the review step.

Run a role as a shell subprocess with `rig role <name> --brief <file> --task-id <TASK-id> --out <file.json>`. The agent has one bash tool, so role launches are shell commands. The role reads `{{RIG_HOME}}/contract.md` plus its role body, writes a JSON result at `<run-dir>/result.json` and a copy at `--out`, and returns `role`, `exit_status`, `submission`, `steps`, `cost_usd`, and `trajectory`. For a fan-out, launch several role runs as background shell jobs in one bash step (`rig role ... --out a.json & rig role ... --out b.json & wait`) and read the JSON result files. Rig v1 runs roles in the shared checkout (`isolation=shared`); plain `git worktree` with the owner's go-ahead covers isolated worktrees, and the role runs there with `--cwd <path>`.

## Resume

At the start of a session, when the repository has `backlog/`, run `backlog instructions overview` and read the open Backlog task including handoff notes in its notes and final summary. Run `rig observe brief`. Verify the state with `git status -sb`, `git log --oneline -5`, the referenced Backlog tasks, and the checks they name. Leave changes you did not make alone and report them. Read open observations and run any ready automatic upgrade under `{{RIG_HOME}}/playbooks/observations.md` before starting new work; after a harness instruction changes, the asset is read in place from `{{RIG_HOME}}` (overridable with `RIG_HOME`), so the edit takes effect on the next `rig run` or `rig role`; run `rig info` to confirm the harness home, and there is no remote sync in v1. When the repository has `backlog/`, run `rig next --task <TASK-id>` to print the next node from the task's ledger marks. When the project ledger has no marks for the task and its notes carry a `Phases:` line, read the last phase in that chain; when it is `stop`, read through trailing stops to the phase before and take its successor; record the phase after the last phase with `--note <chain>`; treat a chain ending at `commit` as done, with no mark.

After a session restart or compaction, finish the playbook reads that Delegation requires first, then review your session checklist before anything else and close it out: mark finished items done, drop abandoned items, clear the list when the whole list belongs to a finished job; only then create the new plan. Rig v1 has no separate checklist tool; keep the checklist in the task notes or a scratch file with bash. Keep fewer than 8 open items; before adding one, when 8 or more are open or in progress, close them out first. Never remove an item to hide failed or blocked work. Before ending a turn, close every item as done, or blocked with a one-sentence reason; leave no item in progress. When working code is the deliverable, do not deliver only a plan. Do not skip a phase: plan, plan-review, proceed, invariants, dispatch, review, verify, handoff, commit.

## Steps

1. **Write the plan.** Write it before the first edit; reading, searching, and running read-only commands to write it is expected. Confirm the working directory and the branch before the first edit.

   The plan names what changes, in which files, the steps with their checks, the exit condition as a command whose success settles it (`Done when: <command>`, a read-back for a document), a default for each open decision, the sketch each routed playbook defines, and what is out of scope.

   When the project has a knowledge file, read it before the plan, as the `project-knowledge` skill says.

   Run the information sweep before drafting: read the task entry, relevant repository files, git status and recent history, and open observations; resolve every unknown a repository read, command, or public source can settle; record every user-only unknown with a recommended default. Do not ask a question a command can answer. Run the command, and report the result. When the sweep spans two or more independent areas, split 2 to 4 background read-only bash jobs in one bash step for the areas that do not decide the plan, and read the files that do. Parallel recon roles are out of scope in rig v1; read-only recon uses bash. Read-only recon runs beside plan review. When a task is difficult, mature, or controversial, plan, execute, and verify it like any other.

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

   Where the repository has `backlog/`, reuse an open task that covers the work or create one with `backlog task create "<title>" --plain`, then start it with `backlog task edit <id> -s "In Progress" -a @thelong`, record the plan with `backlog task edit <id> --plan "<steps>"`, and record the acceptance criteria with `--ac`. Then record the session steps in your session checklist (bash or the task notes, with no separate checklist tool in rig v1); reuse an open item that covers the work and add one only for work the list does not have. Record the assumptions and defaults in the plan. Use grilling when the user asks for it or when a user-only answer with no safe default blocks the plan; ask the whole frontier in one round with a recommended answer per question. When `command -v backlog` fails, install it with `npm i -g --prefix ~/.local backlog.md`, confirm `~/.local/bin` is on PATH, and run `backlog instructions overview` at the start of each conversation; read `task-creation`, `task-execution`, or `task-finalization` before the matching action, use `backlog <command> --help` for an unfamiliar command, and edit tasks only through the CLI.

   Plan as a graph. Write it in three passes, in this order, in the shape `{{RIG_HOME}}/playbooks/parallel.md` shows:

   - **Name the files before the steps.** List each changed file with what changes in it. Put two steps that need the same file into one unit, whatever the file is: code, a shared test helper, a registry, a fixture, or a document. A docs-only change is a unit of its own.
   - **Group into units by file set.** A unit is the smallest self-contained deliverable: one behavior with its code, tests, and docs in one role run. A piece every unit needs (a constant, a type, an enum, a helper, a fixture, a schema) is its own first unit. One Backlog task can fan out into several units. Name each unit's owned files, check command, isolation (shared checkout, worktree, or workspace), turn budget, and the unit it waits for, if any.
   - **Write the steps inside each unit.** A step names one file and one edit. A unit's steps run in the order the unit lists its files.

   End the plan with its `Fan-out:` line, in the form `Fan-out: F first; A, B, C after F in one message`. When no unit waits, write `Fan-out: A, B, C in one message`. When the work does not split, write `Fan-out: one unit, because <the one file or key>`. When two or more ready units run serially, the line names why in one clause.

   The plan carries the mandatory `### Graph` block below, and step 1 runs the check-plan gate stated in `## The run graph`. The `Fan-out:` line sits after the closing fence, outside the fenced `rig-graph` block.

   `rig mark plan --task <TASK-id>`
2. **Review the plan.** Launch `spec-reviewer` with `rig role spec-reviewer --brief <file> --task-id <TASK-id> --out <file.json>` before any code exists, except for a single-file change under the exemption. Launch `taste-reviewer` the same way when the plan carries an architecture sketch or a code-shape choice the user will see. Launch `uiux-reviewer` when the plan touches anything `{{RIG_HOME}}/playbooks/review.md` step 1 gives that reviewer. Pass the budget from `{{RIG_HOME}}/playbooks/review.md` step 3 with `--max-turns <n>`, read each JSON result file, fix what they find, and continue without a user approval gate; report what you rejected and why in the final report.

   When a must-fix verdict returns the work to step 1, add `--status fail` to the mark command; at the second round, apply the reviewer's must-fix in the plan, then mark `plan-review` with `--status ok` and a note that the two-round budget forbids a third verdict round.

   `rig mark plan-review --task <TASK-id>`
3. **Resolve blockers and proceed.** Build on the reviewed plan. Apply each plan default and each reviewer's user decision with a safe default, record the choice in the task notes, and continue. When a user-only answer with no safe default blocks the next edit, ask the whole set once in one numbered message with a recommended answer per question, and stop only for that answer. Where no stop condition in `{{RIG_HOME}}/contract.md` holds, do not wait at a checkpoint; start the next step, and record the normal-path mark:

   `rig mark proceed --task <TASK-id>`

   For a single-file change under the exemption in `{{RIG_HOME}}/contract.md`, record `proceed` with `--skip plan-review` and a non-empty `--note` per the skip cases in `## The run graph`.

   Where the repository has `backlog/`, record the obstacle, options, and next action in the task notes with `backlog task edit <id> --append-notes "Stopped: <obstacle>; options: <choices>; next: <action>"` before `mark stop`.

   At a stop condition in `{{RIG_HOME}}/contract.md`, record `mark stop` as the alternative:

   `rig mark stop --task <TASK-id>`
4. **Write the invariants as failing tests** for shipping code, and watch them fail, following `{{RIG_HOME}}/playbooks/testing.md`. When a check fails for a reason the plan does not name, follow `{{RIG_HOME}}/playbooks/debugging.md`.

   `rig mark invariants --task <TASK-id>`
5. **Hand off to the implementer** for a delegated change. The failing tests are the verified first edit that proves the approach. Give it the reviewed plan; a map of the relevant files and what matters in each; rejected approaches and why; the landed first edit and its verification; the remaining steps and their checks. Write each unit's brief to a file, then launch every ready unit of a task and every ready feature stream in one bash step as background `rig role implementer --brief <file> --task-id <TASK-id> --out <file.json> --max-turns <n> &` jobs, followed by `wait`, following `{{RIG_HOME}}/playbooks/parallel.md`; name each unit's owned files, isolation, and turn budget in the brief, and read each JSON result file (`role`, `exit_status`, `submission`, `steps`, `cost_usd`, `trajectory`). A serial single implementer is the exception the plan justifies in one clause.

   Run `{{RIG_HOME}}/playbooks/parallel.md` when several Backlog tasks are ready, and start feature streams for the ready tasks within the active role-run cap in `{{RIG_HOME}}/contract.md`.

   When a stream needs a running stack, name every worktree the batch needs in the current-turn go-ahead request, create its worktree before launching the implementer, commit step 4's failing tests on the worktree branch, and put the worktree path, branch, URL when it serves one, and check command in the brief, following `{{RIG_HOME}}/playbooks/workspaces.md`.

   `rig mark dispatch --task <TASK-id>`
6. **Review** using `{{RIG_HOME}}/playbooks/review.md`. Review each landed unit or stream while others keep running; launch every reviewer of a round in one bash step as background `rig role` jobs (`&` ... `wait`), and launch under-cap split batches concurrently, per `{{RIG_HOME}}/playbooks/review.md`. A single stream takes its own round; a batch takes one round only when its combined diff stays within the 400-line cap, with one verdict per stream or tree.

   When a must-fix verdict returns the work to step 5, add `--status fail` to the mark command.

   `rig mark review --task <TASK-id>`
7. **Verify and stop.** Read the diff, run proportionate checks, and trace the affected path when needed. Run the build, lint, typecheck, and test checks the repository documents or the change needs. When one is missing or disabled, follow `{{RIG_HOME}}/playbooks/testing.md`. When the plan routes `{{RIG_HOME}}/playbooks/performance.md`, run its performance check and report the before and after numbers with the interval or spread and the memory reading; report a claim with no such measurement as unverified. Report the real output, a failure included. For a fan-out, run the global baseline check over the whole changed set before the combined-tree check, following `{{RIG_HOME}}/playbooks/parallel.md`. When the plan has a `Done when` line, mark each clause of it met or not met against the check output, and end the report with one line naming what the checks did not cover. When the user asks whether a feature works in the running app, load the `verify-app` skill. When a check fails for a reason the plan does not name, follow `{{RIG_HOME}}/playbooks/debugging.md`. A loop run verifies once, at the end, on the best kept commit (`{{RIG_HOME}}/playbooks/loop.md`). Run a check; do not sit through it. Do not wait out a long real period (timer, cron, timeout, retry backoff) to prove it works: copy the artifact with a short period, or read the scheduler's computed next elapse, then delete the copy. A test that would block for minutes is a test to redesign. Once current criteria and checks pass, remove dispensable work and stop. Run a command in the foreground with bash when the next step needs its output; when a command can hang, run it as a background shell job (`<command> &`) under `timeout 600`, or `timeout 7200` for a server or watcher, and record its PID. Do not start a multi-model workflow unless the user asks; rig v1 has no multi-model workflow. Before reporting done, stop any running server, watcher, or background job you started with `kill` and `wait`. When a task fails, times out, or is killed, report its real terminal state. Group related files or guesses into one role run; every role run spends tokens.

   When a verify check fails and the work returns to its owning node, add `--status fail` to the mark command. After a failed verify mark, re-enter its owning node, `plan`, `invariants`, or `dispatch`, fix the defect, and reach `review` again before recording `verify`; see `## The run graph`.

   `rig mark verify --task <TASK-id>`
8. **Hand off the session state** where the next session will find it: the task notes, which hold the plan, acceptance criteria, verification evidence, and final summary. Do this once the change is verified. Where the repository has `backlog/`, check each met criterion with `backlog task edit <id> --check-ac <n>`, append the verification evidence with `--append-notes`, and write the final summary with `--final-summary`. Append the recorded phase chain to the task notes as `Phases: <phase> -> ...`, joining the reached `phase` values in order from `rig graph --task <TASK-id> --json`.

   `rig mark handoff --task <TASK-id>`
9. **Learn and commit once.** After the spec is done, reviewed, and verified, run the retrospective in `{{RIG_HOME}}/playbooks/observations.md`: fix in this change any correction or stale line that is within scope; write one open observation for each lesson the change does not fix. Run `rig observe brief` and note when `review due: yes`. Update the project knowledge file in the same commit when the work changed how the project works, as the `project-knowledge` skill says. Where the repository has `backlog/`, mark the task done with `backlog task edit <id> -s "Done"`. Land the work as one local commit without asking, made with `git commit`; push, merge, or another gated git action stays on the user's explicit go-ahead. Work on a worktree branch commits there per `{{RIG_HOME}}/playbooks/workspaces.md`. An automatic upgrade also commits its resolution moves, as `{{RIG_HOME}}/playbooks/observations.md` says. After that commit, unless this change is itself an automatic upgrade, run the automatic upgrade pass in `{{RIG_HOME}}/playbooks/observations.md` for the clearest open observation the gate allows, or drain the queue when `rig observe brief` reported `review due: yes`. Report `observations: none` when no entry was written or resolved; otherwise name each entered or resolved observation.

   `rig mark commit --task <TASK-id>`
