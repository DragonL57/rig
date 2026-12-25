---
version: 1
---

# Loop

Use this shape for work one command scores. It runs short tries instead of one long pass. Pick it at `{{RIG_HOME}}/playbooks/workflow.md` step 1 when both gate questions answer yes: a check can fail, and one command prints the number that check improves.

## Write the plan

Set these in the plan before the first try:

1. **Metric.** One command prints one number. Record the exact command, the line it prints, and which direction is better.
2. **May change.** List the files or folders one try may change. Everything else in the repo is read-only. Add no dependency and call no new network service.
3. **Judge.** List the files that score the run: the metric script, the tests it scores, the fixtures, the data, and the exit command. Leave them read-only for the run. When a judge file differs from the baseline commit before the report, stop and report the run as invalid.
4. **Kill limit.** Set it in minutes for one try. Kill a try at the limit and log `crash`.
5. **Exit.** The plan's `Done when` states the target the number must reach. Budget exhaustion ends the loop without calling it done.
6. **Budget and stops.** Write the time budget, the try budget, the kill limit, and the stop conditions below.
7. **Trail.** One row per iteration in `<cwd>/.rig/loops/<slug>.tsv`, where the slug is the branch name or the task code. The first row creates the directory and writes the header. Tab-separated columns: time (ISO), phase, decision, reason, evidence, result. The `decision` column names the approach, which is how a plateau is counted. Write the row after the iteration's check returns, never before. The report at the end reads that file. The trail records each branch the run commits on. Keep logs in an untracked file or `/tmp`, never committed.

## Start

1. Make the loop branch from a clean tree: `git checkout -b loop/<task>-<tag>`. The grant covers the branch and the commit.
2. Commit the unchanged baseline first.
3. Run the metric command on the baseline with its full output in the untracked log file, and read the number. No number means the baseline fails: stop the loop here and report the output.
4. Write the baseline row: phase `baseline`, decision `baseline`, reason `unchanged tree`, evidence `<metric>=<number> commit=<short sha>`, result `keep`.
5. Start each try from the last kept commit.

## Each try

1. Make one change for one idea.
2. Commit it with a one-line message.
3. Run the metric command with its full output in the untracked log file. Do not print the log into the context.
4. Read the number from the log. No number means a crash: read the last 50 lines of the log, fix a typo or a missing import once, then log `crash` and move on when the idea itself is broken.
5. After the check returns, write one trail row: phase `try`, the approach in one phrase for `decision`, the hypothesis for `reason`, `<metric>=<number> commit=<short sha>` for `evidence`, and `keep`, `discard`, or `crash` for `result`. Write no row for a try that did not run.
6. Keep the change when the number improves. Keep it when the number is equal and `git diff --numstat <baseline>` adds and deletes fewer lines in total than the last kept commit. Otherwise check the branch, HEAD, and that no unrelated file changed, then `git reset --keep` to the last kept commit.

Do not keep a change whose added lines exceed its gain; keep a change that deletes code at an equal or better number.

## Stop when

- the time or try budget ends;
- the baseline fails, so there is nothing to compare against;
- every idea left needs a change outside the may-change list or the judge: log it and skip it;
- a judge file changed.

Do not pause to ask whether to continue. Re-read the may-change files, combine two near misses, or try a bolder change within scope.

## After the loop

1. Run the repo's checks on the best kept commit: the loop scored one number. Report each clause of `Done when` met or not met, and end with one line naming what the checks did not cover.
2. Review the loop branch once, with the roles `{{RIG_HOME}}/playbooks/review.md` step 1 names, launched with the `Agent` tool or as shell subprocesses with `rig role <name> --brief <file> --task-id <TASK-id> --out <file.json>`.
3. Report the baseline and best numbers with the best commit, the counts of kept, discarded, and crashed tries, the changes that helped most with their numbers, and `git diff --stat <start> <branch>`. The trail and the diff are the record.
4. Merge nothing and push nothing: the user reviews and merges.
