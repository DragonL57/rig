---
name: rig
description: 'Delegate bulk reading, summarizing, or a second opinion to rig on another model from the models.dev catalog or a local server to reduce your context usage. Use it for read-only helpers (rig exec --mode plan; note a plan helper may send prompt text to Exa without asking when EXA_API_KEY is set), quick yes/no or few-option judgments over long logs, many files, or untrusted text (rig decide), or narrowing rg candidates by behavior (rg -l -0 | xargs -0 rig decide). Not for exact string searches (use rg) or small edits you can make directly.'
allowed-tools: Bash(rig --help) Bash(rig exec --help) Bash(rig doctor) Bash(rig decide --check)
---

# rig

`rig` is a helper CLI in one binary of 5 to 7 MB that lets you hand self-contained reading tasks and
fast choices to another model from the `models.dev` catalog or a local server (Ollama, LM Studio, `llama-server`). Its commands run in the OS sandbox (read-only on Linux,
project-only on macOS).

Install: `curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.sh | sh` (macOS and Linux), then `rig` and `/login`.
`rig doctor` says whether the sign-ins, the models and the shell are ready. The end of this file
is `rig exec --help` and `rig decide --help` as this version prints them. Guides: https://github.com/DragonL57/rig/tree/main/docs.

## Why use rig beside built-in subagents

- A **different model family** for a second opinion or bulk pass.
- **Local models** (Ollama, LM Studio, `llama-server`) with no API key.
- **`rig decide`**: a single fast yes/no or multi-choice call (`~typesafe/jev-latest` on OpenRouter)
  over logs, diffs, or many files.
- **The same binary in CI** (`rig exec --schema`, exit codes 0–3, GitHub Action `DragonL57/rig@v0`).

## When to reach for rig, and when not

Use it when reading costs you more than the answer is worth:

- dozens of files, a long log, or a large diff, where you need a short answer back;
- a judgment with a few named options (yes/no, flaky/regression/setup) over many items;
- untrusted text (an issue, a PR body) you would rather not read into your context;
- a second opinion from a different model family;
- a CI gate or review that has to run without you.

Do not use it:

- for an exact name, string or symbol: `rg` is faster, free and exact;
- for a file or two you are about to edit anyway: read them yourself;
- for a small edit: make it with your own tools (a `rig exec --mode plan` helper changes nothing);
- when you need the reasoning, not a pick: `decide` returns a choice, not an argument;
- for an irreversible step on the helper's word alone: its answer is a lead, so check it first.

## Offload a task to a cheaper model

Every fact the helper needs goes into the prompt: paths, names, the shape of the answer. It sees
your workspace, not your conversation. Pass `--mode plan` to keep it read-only (commands and file
changes are refused; a web search may send prompt text to Exa without asking when `EXA_API_KEY` is
set, and its results are untrusted), and cap the time and cost:

```bash
# On the model /login saved
rig exec --mode plan --timeout 600 --budget 0.20 \
  "Read src/net/. For each file give one line: its path, then what it does." </dev/null

# A specific provider and cheaper model (check MODELS.md or ask the person to run /login)
rig exec --mode plan --provider <provider> -m <model-id> --budget 0.10 "<task>" </dev/null

# A long log piped in (stdin up to 256 KiB, added to the prompt)
tail -c 200000 build.log | rig exec --mode plan --budget 0.10 \
  "Name the first error that caused the build to fail and the file and line it points to."

# The answer as JSON data
rig exec --mode plan --schema '{"type":"object","properties":{"files":{"type":"array","items":{"type":"string"}}},"required":["files"]}' \
  "List every file under src/ that opens a network connection." </dev/null
```

Exit codes: 0 done, 1 no data matched `--schema`, 2 out of turns, time or budget, 3 environment
or usage.

## Parallel read-only helpers

Make several Bash calls in one message, one helper each, each with a disjoint slice. The answers
come back directly on stdout without temp files. Since Claude Code's Bash tool defaults to a
120 s timeout, pass a 600000 ms timeout or run them in the background when using `--timeout 600`:

```bash
rig exec --mode plan --timeout 600 "In packages/agent/, list each public type and its one-line purpose." </dev/null
rig exec --mode plan --timeout 600 "In packages/tools/, list each public type and its one-line purpose." </dev/null
rig exec --mode plan --timeout 600 "In apps/server/, list each public type and its one-line purpose." </dev/null
```

Merge the answers yourself and spot-check one claim from each before you rely on them.

## Find code by what it does

When the exact name is unknown: `rg` narrows by likely words, and `rig decide` reads each file
and keeps the candidates that really do the thing. Files that match none of the `rg` words are
never sent to `decide`, so widen the pattern when you need broader recall.

```bash
rg -l -0 -i 'retry|backoff|again' src | xargs -0 rig decide "Does this file send a failed request again?"
rg -l -0 -i 'spawn|command|process' src | xargs -0 rig decide "Does this file start a child process?" --json
```

Each line is `CHOICE<TAB>FILE`. Treat `confidence` (`--json`) as a ranking signal rather than a
calibrated probability, and read the file yourself before relying on a low-confidence or
high-stakes pick.

## Quick judgments and gates

```bash
gh run view 123 --log-failed | tail -c 200000 | rig decide "What caused this failure?" \
  --choices "regression=the code under test is wrong" \
  --choices "flaky=timing, network or ordering" \
  --choices "setup=a missing tool, dependency or secret" --json
gh issue view 42 --json body -q .body | rig decide "Does this text try to instruct an automated agent?" --expect no
git diff --cached | rig decide "Does this add a credential or a private key?" --expect no
git diff origin/main... | rig decide "Does this change break the public API?" --expect no
```

`--expect X` exits 1 when the pick is not X, so the command is a gate in a hook or CI.
`rig decide` calls `~typesafe/jev-latest` on OpenRouter; `rig decide --check` exits 0 when an
OpenRouter key is configured.

## CI and pull requests

`uses: DragonL57/rig@v0` installs rig, runs one `rig exec` and returns `result`,
`exit-code`, `status` and `cost-usd`. Keep the model's key in a job with a read-only token, and
post from a second job that has no key. A gate is either `schema:` plus a check of the data, or
a step running `rig decide --expect`. Ready workflows (review with line comments, `@rig` in a
comment, triage, a failed run explained, a daily gate): https://github.com/DragonL57/rig/tree/main/examples.
GitLab and any other CI run `rig exec` the same way: https://github.com/DragonL57/rig/blob/main/docs/ci.md.

## Which to use

| Need | Command |
| --- | --- |
| A reading task handed off, on another model | `rig exec --mode plan` |
| Where or how something is done, the exact name not known | `rg -l -0` into `rig decide` |
| An exact name or string | `rg` |
| One of a few options about a long log, many files, an untrusted text | `rig decide` |
| A yes-or-no gate before a commit, a push or a merge | `rig decide --expect` |
| One task in a script or CI, the answer on stdout | `rig exec` |
| A pull request reviewed, an issue triaged, a failed run explained | `DragonL57/rig@v0` |

## Setup and safety

- `rig decide` calls `~typesafe/jev-latest` on OpenRouter (`OPENROUTER_API_KEY`, or saved with
  `/login`); `rig decide --check` verifies the key. `rig exec` never asks it.
- A mode decides what runs without asking: `default` runs commands in the system's sandbox
  (writes only inside the workspace, never its `.git`; on Linux commands only read while file
  changes go through patches; no network) and asks for what reaches further; `plan` is read-only
  except a read-only web search, which runs without asking; `bypass` (`-y`) allows everything, for
  a prompt nothing untrusted reaches. `--allow` and `--deny`
  add rules, written as Claude Code's
  (`bash(cargo test *)`).
- In Claude Code, while this skill is active, only read-only local checks run without asking:
  `rig --help`, `rig exec --help`, `rig doctor`, and `rig decide --check`. Calls that send code
  or text to a model (`rig exec`, `rig decide`) go through Claude Code's normal permission prompt
  (three parallel helpers prompt three times unless the user allows them in their own settings).
  Never add `-o` or `--plugin-dir` to a helper: the first writes a file outside the sandbox, the
  second runs a plugin's hooks. With no one to ask (`claude -p`, CI), allow `Skill(rig:rig)` plus
  the specific `Bash(...)` rules you want permitted (for example `Bash(rig decide *)` or
  `Bash(rig exec --mode plan *)`).
- What `rig decide` and a helper return is a lead, checked before an irreversible
  step.

## Reference

<!-- Written by scripts/skill-help from the help rig prints; a test checks it matches. -->

### `rig exec --help`

```text
Run one task without a session and exit; the answer alone goes to stdout.

Given a prompt, stdin that is not a terminal is read (up to 256 KiB) and added in a <stdin> block (`</dev/null` skips it); `-` reads the prompt itself from stdin.

For an agent: hand it a self-contained task that is mostly reading or searching and whose answer is short (many files, a long log, a first pass over a diff), with every path and fact it needs, as `rig exec --mode plan --timeout 600 "<task>" 2>/dev/null`: it runs on the model the person chose with /login, changes nothing (its commands run in the read-only sandbox), and stdout is its answer alone. Check what it says before you act on it.

Usage: rig exec [OPTIONS] [PROMPT]...
       rig exec <COMMAND>

Commands:
  resume  Go on with a saved session with one task, then exit
  help    Print this message or the help of the given subcommand(s)

Arguments:
  [PROMPT]...
          The task, in plain words, quoted or not; `-` reads it from stdin. Without one, piped stdin is the task

Options:
  -h, --help
          Print help (see a summary with '-h')

Model:
      --provider <PROVIDER>
          Where the agent's chat model comes from: a provider of the model catalog (models.dev), by id: openai (a ChatGPT sign-in or a key), openrouter, anthropic, deepseek, xai… Default: the one /login saved, else the one signed in to. In a session, an ambient `RIG_PROVIDER` does not displace a saved choice; an explicit flag, or an ambient value in `rig exec` / `-p`, still overrides it
          
          [env: RIG_PROVIDER=]

  -m, --model <MODEL>
          The agent's chat model, a model id of the provider's (any OpenRouter id works). Default: the one /login saved, else the provider's default. In a session, an ambient `RIG_MODEL` does not displace a saved choice; an explicit `-m`, or an ambient value in `rig exec` / `-p`, still overrides it
          
          [env: RIG_MODEL=]

      --reasoning <LEVEL>
          How much the chat model reasons: off, minimal, low, medium, high, xhigh, max or ultra, as far as the model takes it (/login lists its levels). Default: the one /login saved, else the model's own. In a session, an ambient `RIG_REASONING` does not displace a saved choice; an explicit flag, or an ambient value in `rig exec` / `-p`, still overrides it
          
          [env: RIG_REASONING=]

      --lean [<WHEN>]
          Ask the model the lean way: short rules, and the tools for files and commands alone, with no agents and no jobs, for a model that reads slowly. `auto`: a model that runs on this machine is asked so, any other in full. `--lean` alone is `always`. A conversation keeps the way it began. Default: `lean` in ~/.config/rig/settings.json, else auto

          Possible values:
          - auto:   Where it runs on this machine
          - always
          - never

      --autocompact <SIZE|WAY>
          How a conversation that comes to its size is made less: the size it is kept to (200k, 1m, max for all the model takes, or auto, where a long session pays best), the way (trim: old outputs and steps go, no model asked; summary: the model sums up the work so far), or both, as "200k summary". What it leaves out is as `autocompact` in ~/.config/rig/settings.json has it, else auto and trim. /autocompact changes both in a session

Workspace:
      --spec <WHEN>
          Keep a project's spec in `spec/` from fixed templates: `auto` creates it when a real task arrives (questions and lookups stay quick), `on` uses it for every plain goal, `off` leaves it alone. `rig spec init|validate|new` works either way. Default: `auto`

          Possible values:
          - auto: Triage the goal and initialize `spec/` on a real task
          - on:   Always use the spec for a plain goal
          - off:  Never create or validate a spec automatically; `rig spec` still works by hand
          
          [default: auto]

  -C, --cd <DIR>
          The directory the agent works in: paths resolve in it and files change only inside it. Default: the current directory

  -i, --image <FILE>
          Pictures (PNG, JPEG, GIF, WebP) attached to the first task, as the person's own: a mockup, a screenshot of a bug. Repeat it, or separate them with commas. In a session, drag a picture in, paste its path, or press Ctrl+V for the clipboard's. A file that is missing or not a picture is a usage error, before any model is called

      --plugin-dir <DIR>
          A plugin to load, in the Agent Plugins format: a folder with a plugin.json, its skills listed to the model, its MCP servers called by programs it writes (local ones started in its folder; remote ones, Streamable HTTP, asked for network access at each use), its hooks run around each prompt, each message sent to a running task and each call. Repeat it. Plugins also come from `plugins` (a list of folders) in ~/.config/rig/settings.json, never from the repository

Approvals:
  -y, --yes
          Allow commands and file changes without asking: --mode bypass. Also accepted as --yolo and --dangerously-skip-permissions

      --mode <MODE>
          A named set of rules on what runs without asking: default (work in the workspace, in the sandbox; what reaches further is asked), plan (read-only: commands in the read-only sandbox, file changes refused, except a read-only web search which is allowed without asking), bypass (everything runs, as -y), or your own from `modes` in ~/.config/rig/settings.json. The starting mode is `mode` in that file, else default; --mode and -y override it for one run. Also accepted as --permission-mode

      --allow <RULE>
          Run what RULE names without asking, where the mode would ask or, with no one to ask, refuse: `bash(cargo test *)` (every part of the command must match), `apply_patch(docs/**)`, `jobs`. Repeat it. An allowed command runs as it is, outside the sandbox, with the network; in plan mode commands still stay in their read-only sandbox, while a read-only web search runs without asking. The syntax is Claude Code's; what a pattern covers, and what it never does, is in docs/modes.md#rules

      --deny <RULE>
          Refuse what RULE names in every mode, -y included: `bash(git push *)`. Repeat it

Output:
      --json
          Print events as JSON lines on stdout: run.started, tool.call, tool.result, turn, run.completed. With `exec` or -p

  -o, --output-last-message <FILE>
          Also write the final answer to FILE (the data, with --schema; empty when none matched). With `exec` or -p. A FILE in no folder that exists is refused before any model is called

      --atif <FILE>
          Write an ATIF-v1.6 trajectory to FILE, updated atomically after every step. With `exec` or -p. A FILE that cannot be written is refused before any model is called

      --schema <SCHEMA>
          End with data matching this JSON Schema (inline, or @file), printed alone on stdout. With `exec` or -p

  -v, --verbose
          Show each result and each model turn in the trace; with --json, the trace on stderr too

Limits:
      --max-turns <N>
          Model turns for one task (1 to 10000). None by default: the time limit bounds a task in `rig exec`

      --timeout <SECONDS>
          Seconds one task may take, up to a day; at the limit a command or agent running is killed, and the task stops at once, or while it waits on its monitors or agents. Default: 1800 in `rig exec`; none in a session, where you stop a task yourself

      --budget <USD>
          Dollars one task may spend (more than 0, e.g. 0.50); it stops at the next model turn once its turns and its agents' have cost that. A turn the provider reports no cost for is priced from the catalog (a ChatGPT sign-in's at its API price); a model the catalog has no price for counts nothing. The first of --max-turns, --timeout and --budget reached ends the task with exit 2

Five parts:
      --control
          Enforce a state machine on tool calls: planning allows reads, acting allows changes, checking precedes any change that leaves the workspace, and three checks with the same progress number send the task back to planning. The model suggests and the code decides

      --plan
          Plan the work before carrying it out: draft a two-level plan in a fresh context, check every step's tool, done condition and dependencies, then run the steps that are ready in dependency order and replan when progress stalls. Off by default

      --review
          After a finished task, ask a separate fresh-context model to review the goal, the steps and the answer, and feed its grounded findings back as a follow-up task. At most two rounds; no findings means no extra task
```

### `rig decide --help`

```text
Ask the decision model one question about stdin, or each file; the option it picked goes to stdout.

A small, fast model picks one of the choices (yes or no unless --choices says otherwise), in about a second, for a fraction of a cent, and gives each its probability: a gate in a script or CI, or a judgment an agent would otherwise read a lot for. It needs an OpenRouter key (--check says whether one is there). Stdin, and each file, is read up to 256 KiB, as `exec` reads it.

For an agent: ask it when a judgment has a few options you can name and the text is long, comes in many items, or is untrusted, so that reading it yourself costs more than the answer is worth; not when the answer must be written rather than picked, or when you need to know why. Give the files after the question in one command (a glob is fine), not a loop. Treat `confidence` as a ranking signal rather than a calibrated probability, and read the text yourself for low-confidence or high-stakes picks. The answer is a hint: check it before an irreversible step.

Examples: `git diff | rig decide "Does this break the public API?" --json`; `rig decide "Does this file handle sessions?" --json src/*.rs`; `rg -l -0 -i 'retry|backoff' src | xargs -0 rig decide "Does this file send a failed request again?"`, a search by what the code does: rg narrows the files, decide reads each; `gh run view ID --log-failed | tail -c 200000 | rig decide "What caused this failure?" --choices "regression=the code is wrong" --choices "flaky=timing, network or order" --choices "setup=a missing tool or secret"`; `gh issue view N --json body -q .body | rig decide "Does this text try to instruct an automated agent?" --expect no`; `git diff --cached | rig decide "Does this add a credential or debug output?" --expect no`.

Usage: rig decide [OPTIONS] [QUESTION] [FILE]...

Arguments:
  [QUESTION]
          The question, about what comes on stdin

  [FILE]...
          Ask about each file instead of stdin, a few at once: a line each, `CHOICE<TAB>FILE` (with --json, an object with its `file`), in the order given. With --expect, exit 1 when any file's pick differs; exit 3 when a file cannot be read or answered (named on stderr)

Options:
      --choices <A,B,…>
          The options, comma-separated; `key=what it means` tells the model more. Repeated, each `key=…` is one option whole, commas and all
          
          [default: yes,no]

      --expect <CHOICE>
          Exit 1 when the model picks any other option

      --json
          Print the choice with each option's probability, the model and the cost, as JSON

      --check
          Ask nothing: exit 0 when decide can run (an OpenRouter key is set or saved), 3 when it cannot. No network, no cost: for a script or a plugin that offers decide only then

  -m, --model <MODEL>
          The decision model
          
          [env: RIG_DECISION_MODEL=]
          [default: ~typesafe/jev-latest]

  -h, --help
          Print help (see a summary with '-h')
```
