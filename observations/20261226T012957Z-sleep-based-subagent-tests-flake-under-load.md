+++
version = 1
title = "Sleep-based subagent tests flake under load"
date = 2026-12-26
targets = ["tool:subagent"]
kind = "gap"
status = "open"
task = "TASK-6"
+++

During TASK-6 R verification, sleep-based subagent tests failed intermittently under full-suite/build load and passed on isolated and repeated re-runs. Instances: `queue_full_rejects_before_allocating` (tests/subagent.rs:167) failed once for the implementer, then passed 20/20 orchestrator iterations; `cancelled_queued_and_running_records_write_results_and_accounting` (tests/subagent.rs:449) failed once each for the spec and test reviewers, then passed isolated and full-suite re-runs; `steer_delivers_to_queued_and_running_and_rejects_finished_or_unknown` failed once in the spec reviewer's first combined run, again in the round-2 security reviewer's first combined run, and once in the CLI test reviewer's first combined run, passing in isolation and full-suite re-runs each time. The R diff does not touch these tests or the worker-pool, queue, resume, or accounting implementation; its only src/subagent.rs change is explicit max_turns resolution, which is inert for these requests. Generalizable rule: concurrency tests should synchronize with gates or poll-until conditions rather than fixed sleeps, because load-dependent scheduling makes green evidence nondeterministic. Proposed change, UNVERIFIED and outside TASK-6 R scope: replace sleep-based synchronization with gate/poll-until synchronization in a separately planned test-only change, then stress the full subagent suite under build load. Evidence: TASK-6 R review reports and /tmp/task6-flake-check.sh output (20/20 passing iterations); no production regression is claimed.
