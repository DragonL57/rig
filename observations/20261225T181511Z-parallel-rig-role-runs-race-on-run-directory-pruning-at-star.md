+++
version = 1
title = "Parallel rig role runs race on run-directory pruning at startup"
date = 2026-12-25
targets = ["tool:agent"]
kind = "gap"
status = "open"
task = "TASK-5"
+++

Eight concurrent `rig role` runs (launched as background shell jobs for a review round) raced on `TrajectoryWriter::prune_runs` at startup: two runs crashed with `rig: cannot prune run directory /home/thelong/coding/rig/.rig/runs/<old-dir>: No such file or directory (os error 2)` because each process tried to remove the same old run directories and one removed them first. Evidence: /tmp/cr/A-test.log, B-docs.log, B-taste.log, B-test.log from the 2026-12-25 code-review round (logs since deleted); six of eight runs survived. Consequence: parallel `rig role` invocations against the same project can fail at startup nondeterministically, which breaks the workflow playbook's own fan-out pattern (`rig role ... & ... wait`). The change that surfaced this (TASK-5) does not fix it. Suggested fix, UNVERIFIED: make prune tolerate NotFound on remove_dir_all, or serialize pruning with the same flock the ledger uses.
