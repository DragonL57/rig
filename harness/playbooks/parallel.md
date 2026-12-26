---
version: 1
---

# Parallel agents

Read this at plan time (workflow step 1) for any work that writes two or more files, and at workflow steps 3, 4, and 5 for build, review, and global verification. It owns units, the fan-out default, isolation, the brief, global verification, tail handling, and batched review.

## The fan-out default

When a task or batch has two or more units that write disjoint files, launch one role run per unit in one step. A session with subagent tools launches background `Agent` calls in one response and collects them with `get_subagent_result`; a bash-only session launches background shell jobs together (`rig role ... --out <file.json> & ... wait`) and reads each JSON result file (`role`, `exit_status`, `submission`, `steps`, `cost_usd`, `trajectory`). A single serial implementer is the exception the plan justifies in one clause. Four moments carry the work:

- Read-only recon: during plan drafting (workflow step 1), when the sweep spans two or more independent areas, launch 2 to 4 read-only `scout` role runs in one step as background `Agent` calls or background `rig role scout --brief <file> --out <file.json> &` jobs, each with its area's question and paths. Read-only recon needs no isolation and no go-ahead; keep it within 25 turns.
- Plan drafts: when the work has two or more units with disjoint files, launch one read-only `planner` role run per unit in one step from a shared settled-facts brief, each with its unit's owned files; one `planner` synthesizes the merged plan, and 2 to 4 `plan-critic` role runs critique it by lens. The orchestrator verifies each draft against the repository and writes the only accepted plan, card, and graph.
- Build units: after the plan, compute the wait-ordered waves from the plan's `### Graph` and launch one test-first `implementer` role per ready unit of a wave in one step; budget 50 turns per unit with `--max-turns 50` or `max_turns`, and narrow the unit instead of raising the budget.
- Review batches: after a unit's check passes, launch every reviewer of a batch in one step (the review playbook owns the roles and budgets); when two or more reports cover one unit, one `review-coordinator` consolidates them.

A feature stream is one ready Backlog task that runs its own plan, units, review, and verification on its own branch, worktree, or workspace. A task waits when a dependency is not done, when another active unit or stream writes one of its files, or when its reviewer has not closed the last must-fix. Work in two or more active streams that touch no shared file runs at the same time.

## Focused exception

Focused work stays in the main session by default and uses at most one implementer. It has no scout/planner/critic swarm. Fan-out is earned: 1-4 children only for independent deliverables with disjoint files and independent checks where parallel work shortens the critical path; more needs explicit owner approval. A specialist trigger moves work to standard mode. The orchestrator owns one-behavior classification and actual assignment count and stops at the cap. Current spawn has no host turn/count enforcement; actual host budget enforcement and live speedup are UNVERIFIED. The automatic path and its exact Host/Budget declaration are in `{{RIG_HOME}}/contract.md` and `{{RIG_HOME}}/playbooks/workflow.md`; the standard routes above remain unchanged.

## Units

A unit is the smallest self-contained deliverable: one behavior with its code, tests, and docs in one role run. Do not split one behavior's code and tests across two role runs. One Backlog task can fan out into several units; a Backlog task per unit is not required. A unit names its owned files, check command, isolation, turn budget, and the unit it waits for.

## Foundations first, then parallel

Put the foundations in the working tree before the parallel units start: one unit or the orchestrator owns the enum every unit touches, the state machine, the shared constants, and any shared test helper or fixture. Dependent units name the foundation unit in their wait. When two units would write the same file, branch, or key, split the target so each owns its part, or run them one after the other. Add coordination only when one shared writer is a real invariant.

When you change an API, keep its callers working.

## Isolation ladder

Pick the cheapest rung that fits the unit:

- Read-only work: no isolation, no go-ahead.
- Shared-checkout writers own disjoint files, run at most five in one checkout, run no git command, and regenerate no shared artifact: lockfile, codegen output, formatter output, snapshot, or shared test helper. Each check covers the unit's own files; a failure outside them is reported and left alone. The orchestrator commits only after the wave lands.
- Worktree units: roles run in the shared checkout (`isolation=shared`). Plain `git worktree` with the owner's go-ahead covers isolated worktrees. Create the worktree (`git worktree add <path> -b <branch>`; see `{{RIG_HOME}}/playbooks/workspaces.md`) and run the role with `--cwd <path>` (or `cd <path> && rig role ...`), with its `model:` front matter or the backend's `RIG_MODEL` selecting the model. Use a worktree when the unit runs git, needs an isolated check, or the checkout already holds five writers.
- Runtime units: a server, database, containers, or service-backed tests use a plain git worktree with a documented project setup and check command, following `{{RIG_HOME}}/playbooks/workspaces.md`.

## Cap and concurrency

Count implementers and reviewers together. The cap is eight active role runs by default (`RIG_MAX_SUBAGENTS`); five is the recommended start when the split is uncertain. Launch every ready unit of a wave in one step, at most the active cap at once, and read every result when the wave settles. A finished role run frees a slot. Raising the cap above eight takes a user go-ahead recorded in `{{RIG_HOME}}/contract.md`. Background `Agent` calls queue on a fixed worker pool of `RIG_MAX_SUBAGENTS` threads with a FIFO queue capped at four times that count; a bash-only session waits for a slot before starting another background job.

Persistent worktrees (`git worktree add`) and worktree removal keep the user's go-ahead: one explicit current-turn go-ahead names every planned worktree, and removal keeps its own go-ahead; `git worktree remove` follows the same rule.

## The brief is the whole context

Give each role run the goal, the files it owns, and its check command in the brief; step 3's brief covers the rest. Do not rely on context outside the brief: a fresh role run knows only what its brief contains. Do not split a task into a brief you cannot write. Put the brief on a durable path inside the repo or the worktree, pass it with `--brief <file>`, and when it points at `/tmp`, repeat the essentials in the brief.

Every unit brief also carries the owned file list, the invariants, the anti-goals and banned patterns, the check command, and the reply fields. A reference example is labelled "example of quality, not a template to copy"; the unit learns from its quality and chooses its own form.

Every implementer brief also states:

- You are not alone in this repo. Do not edit, revert, or reformat anything outside your files.
- Do not launch other roles yourself.
- Run at most two builds or tests at once.
- Stop the background jobs you started and delete your temp files before you finish.
- Reply in at most 15 lines with findings and file paths, and no raw logs.
- When the unit runs in a workspace or worktree, state its path and branch, the check command, and the URL when it serves one.

## The pre-dispatch gate

Before launching an implementer, the orchestrator checks the brief on three points:

- Atomicity: one deliverable that lands on its own, with no other active stream writing its files.
- Self-containment: the brief carries the goal, reviewed plan, owned files, verified first edit, check command, and acceptance criteria, so a fresh role run needs nothing outside it.
- Executable success criteria: each acceptance criterion maps to a command or read-back the implementer can run.

Before launch, the orchestrator captures the baseline: the launch commit SHA, or a sha256 manifest of each owned file plus the pre-launch `git status --porcelain` listing.

Every implementer ends its reply with this block after running the check on its last edit:

```text
Diff: <files changed, each with one-line behavior change>
Check: <command> -> exit <code>: <result line>
Criteria: <each acceptance criterion met, or the one unmet>
Risks: <unresolved risk or none>
```

The orchestrator reads the block from the result's `submission` field or the implementer's reply, and compares it with the owned files against that baseline and the recorded Check line before launching reviewers. A missing field, a check run before the last edit, or a mismatch returns the work to the implementer.

## Verify the fan-out globally

Per-unit checks report counts; the orchestrator runs one global check after every shared-checkout writer in the wave settles. Compare the whole changed set with the baseline: assert every immutable region exactly, allow only the expected mutable changes, and check the flag criteria below.

Flag a changed immutable region, a changed unowned file, a count or structure mismatch, a banned string, a duplicate, and a missing or extra word. Inspect every flag plus samples; a count drop in a deliberately rewritten region is a suspect to investigate.

When a unit makes a judgment call, the unit reports the call and its evidence; the orchestrator verifies the call because a structural check cannot judge meaning.

## Handle the tail

Launch all units of a wave in one step and do not poll while they run. When the wave settles, check the results missing by `--out` path or agent id, read each result (`role`, `exit_status`, `submission`, `steps`, `cost_usd`, `trajectory`) and the trajectory path when a result is truncated or failed, then rerun or steer the straggler (`steer_subagent` or a new role run), or finish its unit with a deterministic script. One straggler does not block validating the finished units. A worktree straggler is recovered from its branch and outputs with `git apply`, not by resuming the role.

Prefer per-file atomic edits or idempotent scripts. When a unit stops at its turn limit, apply its valid outputs instead of rerunning the batch; a new role run gets a fresh turn budget. Record each role name, task id, and result output path.

## A stream on its own branch

Worktree units follow the isolation ladder above. Because roles run in the shared checkout (`isolation=shared`), a worktree stream is a plain `git worktree` created with the owner's go-ahead; its roles run with `--cwd <path>`. Before worktree units start, the orchestrator commits the session's foundation and verified first edit by owned path so `HEAD` is the launch base, and records the launch commit; no user approval is needed for that local commit. It commits no file the user changed and starts no worktree unit that depends on uncommitted user changes.

After a worktree unit finishes, check that `git diff --name-only <launch>..<branch>` lists only owned files and report every extra file. Apply the owned files with `git diff <launch> <branch> -- <owned files> | git apply`; merge, cherry-pick, and push stay on the user's go-ahead. Integrate a worktree unit by its branch, never by `git status`.

## A runtime stream gets a workspace

When a stream runs a server, database, containers, or service-backed tests, give it a plain git worktree following `{{RIG_HOME}}/playbooks/workspaces.md` instead of the shared checkout. Name every worktree the batch needs in one go-ahead request, create the worktrees before launching the implementers, and put each worktree path, branch, URL when it serves one, and check command in its brief. A code-only unit stays in the shared checkout or a worktree.

## Start a batch

1. Collect the ready Backlog tasks in plan order. A task is ready when its plan is reviewed, its dependencies are done, and its files overlap no active stream.
2. Give each stream its tree: the shared checkout or a worktree following `{{RIG_HOME}}/playbooks/workspaces.md`. Creating a persistent worktree takes one explicit go-ahead in the current turn that names every planned one; removal keeps its own go-ahead.
3. Put each stream's brief together before the first launch, write each brief to a file, and launch the whole wave in one step as background `Agent` calls or background `rig role implementer --brief <file> --task-id <TASK-id> --out <file.json> &` jobs, up to the active role-run cap; wait, then read each result.
4. When a unit or stream lands, review it under `{{RIG_HOME}}/playbooks/review.md` while other units and streams keep running. Read every diff as it lands; a change still being written stays out of review.

## Reviewing landed streams

Review each landed unit or stream as soon as its check passes and it is ready, while the others keep running. A batch whose combined diff stays within the 400-line cap in `{{RIG_HOME}}/playbooks/reviewing.md` gets one review round launched in one step as background `Agent` calls or background `rig role` jobs, with one verdict per stream or tree and the brief naming each stream's revision and tree. When the batch is over the 400-line cap, split the diff into under-cap batches by unit and launch every batch's reviewers in the same step; mark a batch that cannot start within the active role-run cap `Unverified` until its own round. When two or more reports cover one unit, one `review-coordinator` consolidates duplicates, conflicts, findings, coverage, and user decisions for the orchestrator; it returns no verdict and accepts no finding, and the orchestrator computes the verdict and states the decision. Never approve one tree from another tree's review.

After each merge, run the combined-tree build and test before the next merge or the batch report; a failure returns to that stream's implementer.

## Work no stream covers

Before integrating, check work no stream covers for a constant that disagrees across two units, documentation describing deleted behavior, or a stub that stops the feature working end to end.

Hand any leftover work to an `implementer` role run and integrate: read each diff, run checks matched to each artifact's purpose, and trace one user path end to end. Run one integration pass under `{{RIG_HOME}}/playbooks/review.md`.

## The plan that makes parallel work

The plan keeps the three passes from workflow step 1 and carries the unit graph under a `### Graph` heading and one fenced `rig-graph` block. Each nonblank line is one unit in the fixed key order:

```text
<ID> | files=<comma-separated paths> | waits=<none|comma-separated ids> | check=<command> | isolation=<shared|worktree|workspace> | turns=<positive int>
```

Short example:

```rig-graph
F | files=src/enum.rs | waits=none | check=cargo test | isolation=shared | turns=50
A | files=src/reader.rs,tests/fixtures/r.rs | waits=F | check=cargo test | isolation=worktree | turns=50
B | files=src/writer.rs,tests/fixtures/w.rs | waits=F | check=cargo test | isolation=worktree | turns=50
C | files=docs/schema.md | waits=F | check=cargo test | isolation=shared | turns=30
```

Fan-out: F first; A, B, C after F in one message.

The `Fan-out:` line follows the closing fence, outside the fenced `rig-graph` block. It lists every unit ID in a wait-consistent order, with a waited-on unit first; a single-unit plan may use the `Fan-out: one unit, because <the one file or key>` form from workflow step 1 instead. Units own disjoint files, waits name only defined units or none, isolation is one of `shared`, `worktree`, or `workspace`, and a check value never contains ` | `. `worktree` is a plain git worktree created with the owner's go-ahead, and `workspace` is accepted by the plan lint and uses the same worktree workflow.

Each ready task keeps its own plan and `Fan-out:` line. A batch is the set of ready tasks whose streams run together; it names each task's tree, files, and check before any launch.
