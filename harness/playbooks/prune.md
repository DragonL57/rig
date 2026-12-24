---
version: 1
---

# Prune rules

Every rule costs attention on every turn, so a rule earns its place by changing behavior. Run this procedure when the model or harness changes, or when someone doubts one rule in the contract. Drop the rule when its removal changes nothing the run does.

## Procedure

Test one rule at a time. Get the user's go-ahead for the `git worktree add` and `git worktree remove` commands under git hygiene in `{{RIG_HOME}}/contract.md`.

1. Pick the rule and one recent Backlog task whose work the rule applies to. Keep the task's plan prompt as the replay prompt. Do not test a rule on work it was not written for.
2. Make two worktrees from the same commit:
   ```bash
   git worktree add /tmp/prune-with <commit>
   git worktree add /tmp/prune-without <commit>
   ```
3. Remove the rule line from `/tmp/prune-without/harness/contract.md`.
4. Point each tree's run at its own harness directory. Harness assets are read in place from `RIG_HOME`, so set `RIG_HOME=/tmp/prune-with/harness` and `RIG_HOME=/tmp/prune-without/harness`; there is no sync or render step in rig v1. The model and key come from `RIG_MODEL`, `RIG_API_BASE`, and `RIG_API_KEY` or `RIG_API_KEY_FILE` in the environment on both sides, and `rig info` confirms the harness home.
5. Run the replay prompt in each tree, with the same model and a time limit of 10 minutes:
   ```bash
   cd /tmp/prune-with && RIG_HOME=/tmp/prune-with/harness timeout 600 rig run --task "<replay prompt>" --output /tmp/prune-with.json > /tmp/prune-with.out 2>&1
   cd /tmp/prune-without && RIG_HOME=/tmp/prune-without/harness timeout 600 rig run --task "<replay prompt>" --output /tmp/prune-without.json > /tmp/prune-without.out 2>&1
   ```
   Hold the model, harness, prompt, and commit the same on both sides apart from the removed rule line. The run output and `--output` trajectory are the records; the model, API base, and key environment variables are the same for both runs.
6. Compare the two trajectories `/tmp/prune-with.json` and `/tmp/prune-without.json` by the commands run, the files changed, and the final result. Keep the rule when removing it makes a run take a wrong step, miss a check, or fail. Drop the rule when both runs need the same steps and reach the same result. When a check already enforces a rule, delete the prose line without a replay and name the check.
7. After either outcome, remove both worktrees, both output files and trajectories, and any run directories the replays created under each tree's `.rig/runs/`. On a drop, delete the line and name the rule and the replay result in the change's changelog entry.
