---
id: TASK-7
title: Resolve loop reset authority contradiction
status: To Do
assignee:
  - '@thelong'
created_date: '2026-12-26T00:40:00Z'
labels: []
dependencies: []
priority: medium
type: task
ordinal: 7000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Pre-existing issue found during TASK-6 plan review, outside TASK-6 scope. harness/contract.md requires explicit owner go-ahead for every reset, while harness/playbooks/loop.md instructs a loop run to use git reset --keep to its last kept commit. agent-state had a loop-branch exception before TASK-73, so this is not part of the TASK-6 behavioral port. Choose and document one policy; do not run a reset while deciding.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The owner selects and records one reset policy, and harness/contract.md plus harness/playbooks/loop.md state the same authority and preconditions.
- [ ] #2 A focused regression check covers the selected policy, and no reset is executed without the authority that policy grants.
<!-- AC:END -->
