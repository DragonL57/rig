# Sandbox and trust

How rig runs commands, what the sandbox keeps from them, and what it does and does not protect.

- [One mode and the sandbox](#modes)
- [No approval prompts](#approvals)
- [Retired rules](#rules)
- [Where there is no sandbox](#where-there-is-no-sandbox)
- [Stopping and quitting](#stopping-and-quitting)
- [Trust boundaries](#trust-boundaries)

## Modes

There is one mode and no mode switching: every effect is allowed, and rig never asks you to
approve a command, a file change, a monitor or an MCP call. `--mode`, `-y`, `--allow`, `--deny`,
`/mode`, Shift+Tab mode cycling and `<mode_change>` notes are gone, and no mode text appears in
the context or `--help`. Plugin hooks still run before and after each tool call, and task limits
(time, budget, turns) still stop a run.

The operating system's sandbox is what keeps a command in bounds: Seatbelt (`sandbox-exec`) on
macOS, and Landlock (ABI 3: Linux 6.2 or later) with a seccomp filter on Linux. `bash` runs in
that sandbox with no network by default, so ordinary runs and tests cannot reach the internet or
change files outside its scope. When a command needs the network (a download, a package install,
an API call), the model sets `network: true` on `bash`; the command then runs outside the sandbox
with your normal file and network access. Nothing asks your permission, so run rig in a container or on a
throwaway machine when a wrong command would cost you ([SECURITY.md](../SECURITY.md)).

In both cases a command reads every file but rig's own (its keys, tokens and sessions: on macOS
only, as Landlock cannot take a path out of what it lets read), and writes only `/dev/null`, a
scratch `$TMPDIR` of its own, and where the sandbox can grant it the workspace but no `.git` in
it (on macOS also no nested repository's, in any case). On Linux Landlock cannot keep a `.git`
out of a tree it lets write, so commands only read. A server on this computer
(`curl localhost:3000`) is network too: one that does not answer there may be running.

`apply_patch` writes files directly inside the workspace; a patch inside `.git` is written as any
other file is. Exa's `web_search`, `web_fetch` and `find_similar` and an editor's Streamable HTTP
MCP servers reach their API through rig's web port ([`web_search`](tools.md#web_search)).

## Approvals

There are no approval prompts. rig does not ask `y`/`n`/`a` at the terminal or in an editor
before a command, a patch, a monitor or an MCP call. An open `ask` question still ends when you
stop the task, and Ctrl-C kills the command that is running.

## Rules

`--allow`, `--deny`, `allow` and `deny` in `settings.json`, and the `modes` and `mode` settings
are retired. Settings still hold the provider, model, reasoning level, lean mode, widgets, skills
and plugins; rig refuses to write over a `settings.json` that is not a JSON object. Rules from a
repository are never read as policy.

## Where there is no sandbox

Windows (in beta) has no sandbox rig could run a command in, nor has a Linux without Landlock.
rig says so to you and to the model, and never runs a command as if a sandbox confined it. On
those systems `bash` runs with your normal file and network access; the separate `network`
parameter has no further effect there. Keep your work committed so `git` can show and undo what
the model changed.

## Stopping and quitting

- **Esc or Ctrl-C stops the task.** The command running is killed with everything it started, a reply being written is given up where it is (what it had said stays in the conversation), an open question ends at once, and the task ends as `interrupted`, with its session saved. In `exec`, Ctrl-C, SIGTERM or SIGHUP stops it the same way (exit 130), and a second one quits at once.
- **Ctrl-C closes what is open first:** a question ends and stops the task that asked; the list under the prompt or the ← list closes, and nothing more happens. While a task works, it stops the task and keeps what you were typing. With text typed and no task, it clears the text into the earlier entries (↑ brings it back). At an empty prompt it says `ctrl-c again to quit`; a second Ctrl-C within 2 s quits, any other key cancels. A second Ctrl-C while a task is stopping quits at once (asked first while another session works).
- **Ctrl-D** at an empty prompt (or `/exit`) quits, asked first while work runs, as below. Esc twice on an empty prompt with nothing running rewinds (`esc again to rewind`).
- **Quitting while work runs** asks first (`Background work is running`, then each thing that would stop: `session · <its title>`, `monitor · <name>`, `schedule · <name>`):
  - "Exit and stop tasks" stops every session, waits at most 2 s for them and exits (a task whose model request is still in flight then is not recorded);
  - "Stay" (or Esc) closes the question.
- A terminal closed (its window closed, SIGTERM or SIGHUP) stops its sessions' work, as "Exit and stop tasks" does, and gives the terminal back.

## Trust boundaries

- **Tool output is data, not instructions.** File contents and command output are untrusted. The system prompt says so, and Exa's results have control and bidi characters stripped, non-http(s) URLs dropped and `EXA_API_KEY` redacted. This lowers the risk of prompt injection without removing it: prefer confined commands, and use `network: true` only when a command needs the internet. `bash` refuses complex inline scripts with a write-a-script-file remedy, and confirms a destructive delete the first time by asking the model to run the exact same command in the same directory again.
- **`bash` guards a command before it runs.** Complex inline scripts are refused with the remedy to write a script file with `apply_patch` and run that file, and a destructive delete is refused once until the model runs the exact same command again to confirm it; neither guard asks you to approve a command.
- **`bash` is a real shell with your permissions.** By default its commands run in the operating system's sandbox: they write only inside its scope and open no network or local socket; `network: true` runs it outside the sandbox with your normal access. On Linux a confined command can still change the permissions, the times and the extended attributes of a file you own (`chmod`, `touch`), as Landlock does not restrict those ([SECURITY.md](../SECURITY.md)). A `workdir` outside the workspace is named as such in the report. A command that names `git` runs with `safe.bareRepository=explicit`: a folder laid out as a bare repository, whose config could name a program to run, is none to a command that is only run in it. This takes git 2.38 or newer: an older one (Ubuntu 22.04 has 2.34) does not know the setting, and a `git status` run in such a folder still starts what its config names. A command that names the folder (`--git-dir`, `--bare`, or as a remote to push to) runs what it names with any git, so be careful with paths to bare repositories. A program that starts `git` itself is not given the setting, as one may keep bare repositories of its own (Swift's package manager does): on one line with a `git` command it is given it too, so run `swift package resolve` on a line of its own.
- **What rig does by itself in a folder:** as a session begins it asks git for the branch, the changes and the last commits (`/diff` and `@` ask it too), and reads the folder's instruction files. A folder may be someone else's, and its `.git/config` can name programs for git to run (a watcher, a filter, a checker of signatures): no watcher, hook, external diff or checker is heeded, nothing is fetched, and a filter runs in the read-only sandbox where the system has one; where it has none (Windows), the filters the repository names are off, and changes inside a submodule are not told. Outside a repository it runs no git. A project's instruction file brings in nothing outside the repository by an `@path` line or by being a link (outside a git repository, nothing outside the workspace), and never rig's own keys and sessions; the session says what was left out. Your own `~/.rig/AGENTS.md` brings in what it names. On Windows a project's file brings in nothing from another computer (a `//server/share` path), but for the share the project is on.
- **Keys and tokens:** `/login` saves an OpenRouter key in `~/.config/rig/credentials`, any other provider's in `~/.config/rig/key-<id>`, an added host's in `~/.config/rig/host-key-<name>`, and a ChatGPT sign-in's tokens (access, refresh, and the account id) in `~/.config/rig/openai.json` (under `XDG_CONFIG_HOME` when set), mode 0600, also when an older file was wider (on Windows the folder's access list lets you alone in); the choice of provider, model and level goes in `settings.json` beside them. Keys and tokens are never printed or logged; a pasted key is read with the echo off and shown only as its masked ends. The ChatGPT access token is refreshed five minutes before it lapses (and once when a request is refused), and the refreshed tokens are saved. `rig logout` removes these files' keys and tokens; the key of a host written in `settings.json` stays, and `logout` names the host. A provider's key variable (`OPENROUTER_API_KEY`, `ANTHROPIC_API_KEY`…) wins over its saved key when set.
- **A command and the key:** commands start without `OPENROUTER_API_KEY` or the key variables of the provider in use (or of one chosen later with `/login`) in their environment, but that is no barrier. A command can read the key from rig's own environment (`ps -E` on macOS; `/proc/<rig pid>/environ` on Linux, which rig closes to other processes of the same user by marking itself non-dumpable, but not to root, and a hosted CI runner gives passwordless `sudo`) or from the saved file.
- **The saved files:** on macOS the sandbox keeps them from a confined command (Linux's Landlock cannot take them out of what it lets read); a command with `network: true` runs outside it, while on Windows there is none. Where `bash` runs on input from strangers, assume the key can leak: use a key made for the job, with a spend limit, and run rig in a container ([CI](ci.md#security)).
