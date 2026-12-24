---
id: decision-3
title: >-
  TASK-1: store versioned per-project ledger, trajectories, observations,
  harness assets, and treat Backlog task files as read-only
date: '2026-12-24T16:34:00Z'
status: accepted
---
## Context

TASK-1 needs durable per-project state for workflow marks, runs, observations, and harness assets. The previous setup kept run logs and observations in project files and rendered harness sources into a host directory. A host-global store would hide the audit trail from the repository, and unversioned records would make schema changes ambiguous. Backlog task files are owned by the Backlog CLI and must stay readable by the workflow commands without being rewritten by them.

## Decision

Store state per project in versioned formats. The ledger lives at `<cwd>/.rig/ledger.jsonl` (`RIG_LEDGER` overrides it; relative values resolve against `cwd`), holds one `schema: 1` mark record per line, and is written under an exclusive `flock` around read-validate-append. Trajectories live at `<cwd>/.rig/runs/<YYYYMMDDTHHMMSSZ>-<slug>-<pid>/trajectory.json` (or `--output <path>`) with `trajectory_format: "rig-1.0"`, offloaded outputs under the run's `outputs/`, and run directories pruned at start to the newest `RIG_KEEP_RUNS` (default 20). Observations live under `<cwd>/observations/` with a TOML `+++` header carrying `version = 1`; local entries live under `observations/local/` and stay untracked. Harness assets live under `<repo>/harness/` (`RIG_HOME` overrides it), each markdown asset carrying `version: 1` front matter. `workflow` reads `backlog/tasks/*.md` and never writes them; the Backlog CLI owns those files. The loop trail lives at `<cwd>/.rig/loops/<slug>.tsv` and is untracked.

## Consequences

Alternatives rejected: a host-global XDG ledger, because it hides the audit trail from the project; and unversioned records, because loaders and readers must reject unknown versions instead of guessing. Constraint: every loader rejects a missing or unsupported version and names the path; schema `1` records and `version = 1` headers are the only accepted current formats. Retention and deletion: run directories are gitignored as `/.rig/runs/` and deleted with `.rig/runs/` or pruned by `RIG_KEEP_RUNS`; the ledger is append-only for the project's life and removed after task closure only by the owner; observations are removed by `--archive` moves to `observations/archive/` or `observations/local/archive/`, or by deleting the file; `.rig/loops/` is kept by the owner and deleted with the project `.rig` directory. Cost: the project carries its own state files, and concurrent marks serialize on the ledger lock.
