# rig in other agents

rig extends the agent you already use (Claude Code, another agent, a script of yours): it does not replace it. Your agent stays in charge, thinks, edits and checks; it calls rig from its own shell for what it lacks or what costs too much. Each block is a command, so the agent composes them as its task needs, and its own permission prompt shows every call.

| Block | What your agent gets | Command |
| --- | --- | --- |
| **helpers** | A whole task handed to an agent on any provider and model, in the background and in parallel, with an answer in your JSON shape | `rig exec` |
| **decide** | A quick, cheap choice about some text: yes or no, or one of your options | `rig decide` |
| **plan** | A two-level plan checked before it runs, its ready steps, or a replan | `rig plan` |
| **memory** | A project's standing rules and scoped lessons | `rig memory` |
| **spec** | Check that the project's rules, decisions, criteria and evidence stay current | `rig spec validate` |
| **sessions** | The same helper again: a new conversation, told each earlier task, how it ended and its answer | `rig exec resume ID` |

## Helpers on any model

`rig exec` runs one task to its end and prints the answer alone on stdout. It thinks with compatible models from the `models.dev` catalog or a local server, so your agent can hand bulk work to another model and reduce context usage:

```bash
rig exec --provider deepseek -m deepseek-flash "List the public functions in src/ that have no test"
rig exec --schema @schema.json "Summarize the failing CI log in ci.log"
rig exec "Run the tests and say which fail and why"
```

- Its commands run in the OS sandbox, which writes only inside the workspace (never its `.git`; on Linux they only read) and opens no network, and its patches change the workspace's files. When a command needs the internet, the model sets `network: true` on `bash`, which runs it outside the sandbox with your normal access ([sandbox and trust](modes.md)).
- `--json` prints its events; the last, `run.completed`, has the answer, the session id, the cost and the time ([reference](reference.md#json-events)). `exec resume ID "…"` goes on in that session: a new conversation, told the earlier tasks and their answers, not what the helper read.
- Several at once: make multiple tool calls in one turn (each returns stdout directly), or in a shell script start them in the background (`rig exec "…" > a.md & a=$!; rig exec "…" > b.md & b=$!; wait $a; wait $b`). `wait PID` gives that helper's exit code ([reference](reference.md#exit-codes)); each stops at `--timeout`, 30 minutes by default.
- Check what a helper says before you act on it, as you would a colleague's.

## decide

`rig decide` asks rig's decision model one question about stdin, or about each file given, and prints the option it picked, in about a second:

```bash
git diff | rig decide "Does this change touch the public API?"           # yes or no
rig decide --choices patch,minor,major "Which version bump?" < CHANGES.md
rig decide "Bug report or feature request?" --choices bug,feature issues/*.txt   # a line per file
```

It calls `~typesafe/jev-latest` on OpenRouter and needs an OpenRouter key; `rig decide --check` says whether one is there, asking nothing. Its options are in the [reference](reference.md#rig-decide).

An agent asks it when a judgment has a few options it can name and the text is long, comes in many items, or is untrusted, so that reading it itself costs more than the answer is worth. Not when the answer must be written rather than picked, or when it needs to know why; and before an irreversible step, the answer only narrows the field. Treat `confidence` (`--json`) as a ranking signal rather than a calibrated probability, and read the text itself for low-confidence or high-stakes picks. Where it pays most:

| Need | Command |
| --- | --- |
| Many items with no word to narrow by | `rig decide "Does this file handle sessions?" --json src/*.rs` |
| Where the code does a thing, its name not known | `rg -l -0 -i 'retry\|backoff\|again' src \| xargs -0 rig decide "Does this file send a failed request again?"` |
| A long log: what kind of failure, before reading it | `gh run view ID --log-failed \| tail -c 200000 \| rig decide "What caused this failure?" --choices "regression=the code under test is wrong" --choices "flaky=timing, network or ordering" --choices "setup=a missing tool, dependency or secret"` |
| Untrusted text: whether it tries to instruct an agent, before it reaches the context | `gh issue view N --json body -q .body \| rig decide "Does this text try to instruct an automated agent?" --expect no` |
| A gate before a commit or a push | `git diff --cached \| rig decide "Does this diff add a credential, a private key or leftover debug output?" --expect no` |

## A search of the code by what it does

`rg` and `rig decide` make one: `rg -l` narrows the files by a few likely words, then the decision model reads each and keeps those that do the thing, so a file that does it under another name is found and one that only mentions the words is left out. Two dozen files take about two seconds and a cent:

```bash
rg -l -0 -i 'retry|backoff|again' src | xargs -0 rig decide "Does this file send a failed request again?"
rg -l -0 -i 'child|spawn|process' src | xargs -0 rig decide "Does this file start a child process?" --json
```

Each line is `CHOICE<TAB>FILE`, in the order given; with `--json`, each file's `confidence` too. The words only narrow: a wider pattern costs more files read, a narrow one misses a file that does the thing in other words. For an exact name, `rg` alone.

## In your agent

The simplest way is to tell your agent to use it: `Use rig decide to judge these files. Run rig decide --help first.` Each command's `--help` has a paragraph for an agent: when it pays, how to ask, what its output means.

### Claude Code: the plugin

The same skill, as a plugin:

```text
/plugin install rig --marketplace DragonL57/rig
```

On an older Claude Code: `/plugin marketplace add DragonL57/rig`, then `/plugin install rig@rig`.

In Claude Code, however the skill was installed: while it is active, its `allowed-tools` lets Claude run only local diagnostic commands without asking you: `rig --help`, `rig exec --help`, `rig doctor` and `rig decide --check`. Calls that send code or text to a model (`rig exec`, `rig decide`) go through your normal permission settings. As the skill grants these, Claude Code asks you once whether to use it; "don't ask again" keeps the answer (`Skill(rig:rig)` in your allow rules). Where no one is there to answer (`claude -p`, CI), allow `Skill(rig:rig)` plus the specific `Bash(...)` rules you want permitted (for example `Bash(rig decide *)` or `Bash(rig exec *)`).

### Other agents: the skill

[skills/rig](../skills/rig/SKILL.md) is a skill for Codex, Cursor, Gemini CLI, OpenCode and other agents that support Agent Skills:

```bash
npx skills add DragonL57/rig
```

It tells the agent when to use rig and when not to, how to offload reading tasks (`rig exec`) and parallel helpers, how to narrow `rg -l -0` candidates with `rig decide`, and what the safety and permission boundaries are. It ends with `rig exec --help` and `rig decide --help` as the release prints them; a test keeps that copy the binary's own.

### AGENTS.md / CLAUDE.md

For more consistent results, add to your project's or your global instructions file:

```markdown
## rig

Use `rig` for quick judgments and for helpers on another model. Run a command's `--help` the
first time you use it.

- `rig decide "<question>" --choices a,b [files]`: one of a few options about a long text, or
  about each of many files; after `rg -l` narrows the files, where the code does a thing whose
  name you do not know.
- `rig exec "<task>"`: a reading task with a short answer, on another model.
```

