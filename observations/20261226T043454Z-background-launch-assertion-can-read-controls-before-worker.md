+++
version = 1
title = "Background launch assertion can read controls before worker starts"
date = 2026-12-26
targets = ["tool:subagent"]
kind = "gap"
status = "open"
task = "TASK-10"
+++

Renumbered from TASK-7 during the rebase; original evidence is unchanged.

One concurrent reviewer full `cargo test` run failed `tests/subagent.rs:336`, which asserts `controls.len() == 1` immediately after two background spawns. The isolated test and the sequential full suite passed, including 259 tests across 18 suites after the TASK-7 changes. `SubagentManager::spawn_background` in `src/subagent.rs` queues a job, notifies a worker, and returns; `tests/support/fake_launcher.rs` pushes into `controls` inside the worker's `launch` call. The assertion can therefore read the list before the worker runs. The reviewer did not retain the actual failed length, so the precise interleaving is UNVERIFIED. Consequence: this unchanged test can be flaky under parallel load. Proposed next step: reproduce it independently, then synchronize the fake launcher or poll the assertion with a timeout in a separate change. TASK-7 does not modify these files.
