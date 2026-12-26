---
version: 1
---

# Observations review

Run the observation loop at workflow step 6, at session start in Resume, and when the user asks. `rig observe brief` reports the open queue and whether a full review is due at 10 open entries or when the oldest entry is 14 days old. A clear, safe fix is handled at the next session start or task close without waiting for the threshold.

Run the commands through `rig observe` from inside the target project; targets resolve against the harness home in `{{RIG_HOME}}` (overridable with `RIG_HOME`; `rig info` confirms it).

Each observation is a markdown file with a TOML header delimited by `+++`; the header carries `version = 1`, title, date, targets, kind, status, and optional task, session, and commit. Tracked observations live in `observations/`; local entries live in `observations/local/` with `--local` and stay untracked. Resolving with `--archive` moves a tracked observation to `observations/archive/` and a local one to `observations/local/archive/`. `rig observe check` validates headers, targets, and that no local entry is tracked. `--status parked` needs `--until <date>`; `--status open` reopens a parked entry; `--status done`, `declined`, or `superseded` needs `--note <why>`, and `--status` names one of `open`, `parked`, `done`, `declined`, or `superseded`.

## Capture at the moment

When the user corrects a turn, a check fails for a workflow reason, the same workflow repeats, or a rule turns stale, write one observation with `rig observe new --kind <correction|gap|blindspot> --title "<title>" --target <type:name> ... [--task <TASK-N>] [--session <id>] [--commit <sha>] [--local] [--body-file <file>]` at the moment it appears unless the same change fixes it. Name the target (one or more of `skill:<name>`, `agent:<name>`, `playbook:<name>`, `contract:<heading>`, `tool:<name>`), kind, title, task, and session. Put what happened, the generalizable rule, the proposed change, and the evidence in the body, passed with `--body-file <file>` or on stdin. Use `--local` for project-specific or private content. A correction fixed by a check or rule edit in the same change needs no file; the commit is the record.

## Drain the queue

1. Run `rig observe brief` and `rig observe list --open`.
2. Read every open body.
3. Cluster by target. Put a second example of the same rule as an `## Instance` under Evidence, not as another entry.
4. For each cluster choose the cheapest fix, in this order: a check that fails on the mistake; a rule line in an existing skill; a line in an existing playbook, agent, prompt, contract, or doc; a new skill. A new skill or a contract change becomes a Backlog task.
5. When a parked entry's condition is met, run `rig observe resolve <key> --status open`, then treat it in this review.

## Focused no-side-quests exception

Focused work creates no automatic Backlog tasks or observation upgrades. Capture observations without running upgrades. Notes-only closeout does not rerun unchanged code checks; code or instruction edits rerun affected checks. The standard automatic-upgrade procedure below is unchanged for standard mode.

## Automatic upgrade

At workflow step 6 after the main task commit, and at session start in Resume, apply one cluster that passes every gate below. Do not wait for the user to approve a safe upgrade. A full queue drain handles every qualifying cluster when `rig observe brief` reported `review due: yes`; a full drain is one review pass over every qualifying cluster, not a second automatic pass.

Apply the cluster when all hold:

- Evidence is concrete: an explicit user correction, a failing check, the same gap twice, or a reviewer `must-fix` with a reproducible cause. A single unverified opinion stays open until a second instance or a failing check arrives.
- The change is one rule line, one focused check, or one small edit to an existing skill, playbook, agent, or doc, and it deletes or merges existing text before adding any.
- Every edited path is outside the sensitive-path list in `{{RIG_HOME}}/HARNESS.md`; no runtime behavior changes.
- A regression check or a routing assertion in the repository's test suite fails before the edit and passes after it.
- One lesson per change.

Run the normal workflow for the upgrade as its own change: plan, route the plan and diff to the reviewers `{{RIG_HOME}}/playbooks/review.md` step 1 requires (a single-file change uses the exemption), run the project's documented check command (in this repository, `cargo test`), keep tests, fixtures, and the metric honest (add or update the regression test or assertion for this lesson; do not weaken another check to pass), and land one local commit. Harness assets are read in place from `{{RIG_HOME}}` (overridable with `RIG_HOME`), so an edit takes effect on the next `rig run` or `rig role`; run `rig info` to confirm the harness home. There is no remote sync, and the old sync and check tooling is out of scope. Resolve each settled entry with its resolution and commit:

```bash
rig observe resolve <key> \
  --status done --note "<what landed>" --commit <sha> --archive
```

Commit the resolution moves and run `rig observe check`. Use `--status declined` or `--status superseded` with `--note <why>` and the same resolve command when the review rejects or replaces an entry. An automatic upgrade ends after its own commit, its resolution commit, and the observation check; it starts no second automatic upgrade pass.

When a cluster needs a sensitive path, a larger edit, a missing check that cannot be added safely, a contract change, or two failed fix attempts on the same edit, stop at the stop condition in `{{RIG_HOME}}/contract.md`: create or update one Backlog task with the evidence and proposed change, leave the observation open, and report the exact next action. Do not widen a check, add a task-specific shortcut, or specialize a rule to one repository or benchmark to make an upgrade land.
