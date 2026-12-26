+++
version = 1
title = "Update sensitive design transcript wording after TASK-10"
date = 2026-12-26
targets = ["tool:transcript"]
kind = "gap"
status = "open"
task = "TASK-10"
+++

Renumbered from TASK-7 during the rebase; original evidence is unchanged.

TASK-7 changes interactive bash observations to tagged `<command>`, `<output>`, and `<returncode>` blocks and replaces the conditional `[exit code: N]` line. `docs/design.md:22` and `docs/design.md:120` will then describe the old untagged transcript and exit-code notes. That file is on the sensitive-path list in `harness/HARNESS.md`, so this change leaves it untouched. The owner needs to read `docs/design.md` and approve a separate wording update before that file is edited or committed. Evidence: the TASK-7 reviewed plan and the current transcript renderer in `src/transcript.rs`.
