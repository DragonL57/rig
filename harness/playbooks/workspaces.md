---
version: 1
---

# Workspaces

Use this playbook for a unit that runs a server, database, containers, or service-backed tests, or for a task that changes worktrees. In rig v1 a workspace is a plain git worktree with its own branch and the project's documented setup and check commands. `{{RIG_HOME}}/playbooks/workflow.md` routes this playbook at plan step 1 and handoff step 5. `{{RIG_HOME}}/playbooks/parallel.md` sets how a runtime unit is briefed.

Rig v1 runs roles in the shared checkout (`isolation=shared`). Plain `git worktree` with the owner's go-ahead covers isolated worktrees; a role runs in a worktree with `--cwd <path>` or from inside the worktree directory.

The workspace manager is out of scope in rig v1; worktrees use plain git.

## Commands

Run these from inside the target project's checkout or with `git -C <main-root>`. Outside a git repository the commands fail and name the directory.

```bash
git worktree add <path> -b <branch> [<base>]
git worktree list
git -C <path> status
git worktree remove <path>
git worktree prune
```

For example:

```bash
git worktree add ../rig-worktrees/upl-123 -b task/upl-123 main
git worktree list
git -C ../rig-worktrees/upl-123 status -sb
git worktree remove ../rig-worktrees/upl-123
```

`--branch` is required on create (`-b <branch>`); `--base` defaults to the main checkout's `HEAD`. `git worktree add` fails when the path exists, the branch already exists, or the branch is already checked out. `git worktree list` shows the main worktree and every linked worktree. `git worktree remove` refuses a dirty worktree and keeps the branch by default. `git worktree prune` drops stale administrative entries for worktrees whose directories are gone.

## Approval rule

Persistent `git worktree add` and `git worktree remove` need the owner's explicit go-ahead in the current turn, per the Git hygiene rules in `{{RIG_HOME}}/contract.md`. Name every worktree the batch needs in one go-ahead request in the current turn; removal keeps its own go-ahead. Get that go-ahead before creating or removing a worktree. `git worktree list`, `git -C <path> status`, and `git worktree prune` after a removal or a missing path are read-only or cleanup steps.

## Project, paths, and settings

The main root is the main worktree that `git worktree list` names first; resolve a subdirectory or linked worktree to its main root before running worktree commands. Choose a path outside the main checkout, for example `<main-root parent>/<repo-name>-worktrees/<slug>`, so the worktree does not nest inside the project. The main checkout is read for setup and review; the worktree holds the unit's edits.

Project setup and check commands come from the project's own documented files in the base commit.

## Slugs and branches

A slug matches `^[a-z0-9][a-z0-9-]{0,31}$`. A branch may equal the slug; with `-b <branch>` it must be non-empty, must not start with `-`, and must pass `git check-ref-format --branch`. A `--base` ref resolves with `git rev-parse --verify <base>^{commit}`. An invalid slug, branch, or base fails before any worktree is created.

Use one branch per task and carry the task code in it, for example `task/<task-code>`. Each worktree entry binds one branch. Create fails when the path exists or the branch exists or is checked out.

## Base config and runtime resources

Read project setup and check instructions from the base commit tree, not the working tree, before creating the worktree. The project owns its runtime resources: databases, containers, volumes, data dirs, routes, ports, hosts, and health checks. The rig owns no runtime resource and allocates no port or host; Git owns the worktree and branch ref.

Isolation boundary: the worktree separates files and branch commits. It does not confine arbitrary process writes; process isolation is left to the project's own runtime when a project chooses it.

When a unit needs services and the project has no executable setup in its base commit, report the missing setup and stop; do not improvise host services or a shared tunnel. Add the project's setup to the base commit, then create the worktree.

## Procedure

1. **Name the worktree in the plan.** In workflow step 1, give each runtime unit a slug, a worktree path, a branch carrying the task code, and the project setup and check commands. When a unit needs services and the project has no executable setup in its base commit, report the missing setup and stop; do not improvise host services.
2. **Get the worktree go-ahead.** Name every worktree the batch needs in one go-ahead request in the current turn; removal keeps its own go-ahead. Get that go-ahead before creating or removing a worktree.
3. **Create the worktree.** Run `git worktree add <path> -b <branch> <base>` from the main checkout or with `git -C <main-root>`. Run `git worktree list` and `git -C <path> status` and require exit 0 before launching the implementer. On failure, use the recovery in Failure branches.
4. **Commit the failing tests on the worktree branch.** After create and before launching the implementer for a runtime unit, commit workflow step 4's failing tests on the worktree branch in the worktree path. No user approval is needed for that local commit.
5. **Brief the implementer.** Put the worktree path, branch, URL when it serves one, and the check command in the brief. Run the role with `rig role <name> --brief <file> --task-id <TASK-id> --cwd <path> --out <file.json>` or from inside the worktree path. The implementer edits and runs commands only inside the worktree path.
6. **Check and review the unit.** Run the workspace check inside the worktree and confirm it passes. Review the branch with `git diff <base>..<branch> -- <files>`, following `{{RIG_HOME}}/playbooks/review.md`. A failing check follows `{{RIG_HOME}}/playbooks/debugging.md`.
7. **Remove the worktree after merge or abandonment.** Get removal's own go-ahead, then run `git worktree remove <path>`. Removal checks for a dirty tree first; when the path is already missing, run `git worktree prune`. The branch is kept by default. Delete it only when it is merged into the main checkout's `HEAD` with `git branch -d <branch>`, or when its tip equals the base commit SHA recorded at create; use `git branch -D <branch>` only in that equal-tip case, and never delete an unmerged branch without the owner's agreement. Commit or merge first; use `git worktree remove --force` only for work the user agrees to lose.

## Failure branches

- **Path or branch exists**: `git worktree add` fails naming the path or branch. Choose another path or branch, or remove the existing worktree or branch first. Retrying without cleanup fails.
- **Setup failure**: fix the project's setup, then remove the failed worktree with `git worktree remove <path>` and create it again. Retrying create without removal fails because the path and branch exist.
- **Dirty remove**: `git worktree remove` refuses before touching files and names the dirty or untracked paths. Commit or move the changes first; `git worktree remove --force` discards work and is used only when the user agrees to lose it.
- **Missing worktree**: when the directory is gone, `git worktree prune` removes the stale administrative entry, then remove the branch if needed.
- **Locked worktree**: `git worktree unlock <path>` releases a lock after confirming no process uses the worktree.
- **Unmerged branch**: `git branch -d` refuses to delete an unmerged branch. Merge or cherry-pick first; do not use `git branch -D` on unmerged work unless the user agrees to lose it. `git worktree remove --force` never deletes a branch.
- **No setup, services needed**: report the missing executable project setup and stop; do not improvise host services or a shared tunnel. Add the setup to the base commit, then create the worktree. Project setup and check instructions are read from the base commit.
- **Cap**: the active role-run cap in `{{RIG_HOME}}/playbooks/parallel.md` still applies.
