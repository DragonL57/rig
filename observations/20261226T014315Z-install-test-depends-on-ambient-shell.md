+++
version = 1
title = "Install test depends on ambient SHELL"
date = 2026-12-26
targets = ["playbook:testing"]
kind = "gap"
status = "open"
task = "TASK-6"
+++

With ambient `SHELL=/bin/fish`, the pre-existing `install_from_local_tarball_verifies_selected_line_and_installs_both_paths` test fails at tests/install.rs:132: the test expects an `export PATH=...` line while install.sh emits `fish_add_path '...'`; the filtered command exits 101. The identical filtered command with `SHELL=/bin/bash` exits 0. TASK-6 R does not touch tests/install.rs or install.sh, so this is not an R regression. Generalizable rule: a test that asserts shell-specific installer output must pin `SHELL` or assert the expected branch for each supported shell; otherwise the repository's full-suite result depends on the caller's environment. Proposed change, UNVERIFIED and outside TASK-6 R scope: pin `SHELL` in the install test helper or add explicit fish expectations in a separately planned test-only change. Evidence: `/tmp/task6-install-ambient.log` (ambient fish, exit 101) and `/tmp/task6-install-bash.log` (bash, exit 0), reproduced by the orchestrator on 2026-12-26. Final TASK-6 full-suite evidence must name any shell pin rather than claiming ambient-shell independence.
