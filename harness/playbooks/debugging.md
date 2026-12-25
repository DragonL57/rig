---
version: 1
---

# Debugging

Use this playbook when you fix a bug, or a failure whose cause is unknown.

1. **Reproduce it.** Find the smallest observable reproduction on the surface where the bug was reported: a command, a request, a test, or a UI step. Record the expected and the actual behavior.
2. **Write the regression test first.** For a reproducible bug in shipping code, turn the reproduction into a focused test at the closest stable boundary and run it. The test must fail for the reported reason; when it passes or fails for another reason, fix the test before touching the code. When the only test path is expensive, use the closest repeatable check (a script, a probe, a logged assertion) and say why. Follow `{{RIG_HOME}}/playbooks/testing.md`.
3. **Trace to the cause.** Follow the wrong value back to the first place the system went wrong. Read the real code path and the relevant external API; label every step you infer instead of observe.
4. **Refute a high-impact diagnosis first.** For a data loss, a security exposure, a broken released feature, or a wrong result users see, have one reviewer on a different model try to refute the diagnosis before the fix: it states what the diagnosis predicts, runs one probe that would disprove it, and reports the result. The orchestrator records the outcome in the task notes. Launch the reviewer with the `Agent` tool or `rig role <name> --brief <file> --task-id <TASK-id> --out <file.json>`; roles run in the shared checkout (`isolation=shared`), and a role's `model:` front-matter field or the backend's `RIG_MODEL` selects the model; plain `git worktree` with the owner's go-ahead covers isolated worktrees.
5. **Fix the cause.** Make the smallest change that corrects the first wrong step. Do not add a guard, retry, default, or special case for an illegitimate state; it moves the bug elsewhere. When the real cause is outside the current work, report it to the user.
6. **Test the premise after two failed fixes.** When two fixes based on the same assumption have failed the same check, stop fixing. Write the assumption down and test it directly before the next attempt.
7. **Confirm.** Rerun the regression test and the original reproduction. Both must now pass, and the surrounding checks must stay green.
