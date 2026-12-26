---
id: TASK-9
title: Fix parallel rig role run-directory prune race at startup
status: To Do
assignee: []
created_date: '2026-12-25T18:16:37Z'
updated_date: '2026-12-25T18:16:38Z'
labels: []
dependencies: []
ordinal: 6000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Eight concurrent rig role runs raced on TrajectoryWriter::prune_runs at startup (src/agent.rs): two crashed with 'cannot prune run directory ... No such file or directory (os error 2)' because each process removed the same old run directories. Evidence: observation observations/20261225T181511Z-parallel-rig-role-runs-race-on-run-directory-pruning-at-star.md (filed under TASK-5, 2026-12-25). Breaks the workflow playbook's own fan-out pattern (rig role ... & ... wait). Proposed change, UNVERIFIED: make prune tolerate NotFound on remove_dir_all, or serialize pruning with the same flock the ledger uses. The automatic upgrade pass gate does not allow this fix (runtime behavior change in src/agent.rs), so it is tracked here and the observation stays open.
<!-- SECTION:DESCRIPTION:END -->
