# Benchmark

A check of llx as an agent, with Codex beside it to compare: the agent implements a small
TypeScript project for Bun, mends one, or answers from an MCP server, against acceptance tests
written in advance, which it may not change.
The tests score the work, so a run is judged by what passes, not by a model or by what the agent
says.
Run it often, after a change to the loop, the prompt, the tools or a provider and in between, and
read the rows of [HISTORY.md](HISTORY.md).

## The tasks

- `tasks/evalkit` (238 tests, the default): four libraries specified exactly in its README: an
  expression language, a SQL-like query over arrays, unified diffs and patches, and cron
  schedules. Hard enough that runs differ.
- `tasks/shopkit` (69 tests): six small modules (money, a cart, an LRU cache, CSV, semver, a
  router). Both agents solve it; a quick check that nothing broke.
- `tasks/debugkit` (307 tests, 38 of them failing): the two references above as one project with nine
  one-line faults in it. Reading, running and mending, with little to write.
- `tasks/mcpkit` (4 tests, never shown to the agent): a question over a shop's orders, answered
  through an MCP server that takes 74 calls, each made from what another returned. The server comes
  as a plugin: llx loads it, and Codex is given its server as its settings name one. By default each
  run meets the server for the first time; `--warm` is a server the agent has worked with, which llx
  knows more of, and `--far 200` one across the network.

Each task has `project/`, what the agent is given (the README, the tests, stubs that throw), and
`ref/`, a reference implementation that passes every test. `ref/` is never given to the agent.
`bun benchmark/run.ts --task <task> --check` checks a task after an edit: the two have the same
tests, `package.json` and `tsconfig.json`, the reference passes everything, and the stubs next to
nothing (fewer than a tenth of the tests), or the project fails as many as `task.json` says.

A task may also have `task.json` (its prompt, and how many tests fail before any work), `check/` (tests
the agent is not given, put beside its work for the score) and `plugin/` (what it is run with, copied
away from the answers).

## A run

```bash
cargo build --release
bun benchmark/run.ts --note "after the prompt change"      # evalkit, llx, one run, Jev on
bun benchmark/run.ts --task shopkit
bun benchmark/run.ts --agent codex                          # Codex on the same task
bun benchmark/run.ts --agent llx --agent codex              # both, at the same time
bun benchmark/run.ts --task shopkit --provider anthropic --model claude-sonnet-5-5 --agent llx --agent claude
bun benchmark/run.ts --agent base=llx:/path/to/old/llx --agent llx   # two builds of llx
```

`--agent [label=]kind[:path]` names an agent: `llx` (this repository's `target/release/llx`) or
`codex` (the `codex` on the `PATH`, signed in to ChatGPT) or `claude` (Claude Code on the `PATH`), with a label where two of a kind run
together. Each run copies `project/` into a fresh git repository in a temporary directory (outside
this one) and starts the agent there, every effect allowed:

- llx: `llx exec -y`, with `apply_patch` denied on the tests, `package.json` and `tsconfig.json`;
- Codex: `codex exec --dangerously-bypass-approvals-and-sandbox --ignore-user-config` (the
  person's `config.toml` left out, the sign-in kept). It has no deny rule; the prompt says the
  same to both.
- Claude Code: `claude -p --bare --dangerously-skip-permissions` in the task's directory, with
  `--model` and `--effort` the run's (`--reasoning`); `--bare` leaves out the person's hooks,
  plugins, memory and CLAUDE.md files, and reads the key from `ANTHROPIC_API_KEY` alone, which is
  given llx's own Anthropic key (`<config>/key-anthropic`) where unset, so both are billed alike.
  It has no deny rule either. Its stream counts a reply's output tokens as the reply began: the
  run's total is taken from its last event.

What the agents think with, and how a run is bounded:

- `--provider`, `--model` and `--reasoning`: default `openai`, `gpt-6-luna`, `low`; Codex takes
  the model and the level alone;
- `--timeout S`: each run's limit, 1200 s by default (llx's `--timeout`; both agents are killed
  60 s past it, which is Codex's only bound);
- `--parallel N`: at most N runs at once (4);
- `--repeat N`: N runs of each agent (1);
- `--warm`: each agent does the task once first, uncounted, so its runs start with what llx keeps of
  an MCP server between sessions. What the runs leave of the task's server in `~/.config/llx/mcp` is
  taken out at the end;
- `--far MS`: each call of the task's MCP server takes MS milliseconds, as one across the network
  does. A server on this machine answers at once and hides whether calls are made together.

After a run, the fixed files are put back from the pristine copy, so an edit through the shell
cannot help, and a change to them is noted as tampered; then `bun test` is the score. It needs
`bun` and `git` on the `PATH`, and `codex` for Codex.

## Popular agents, one model

```bash
OPENROUTER_API_KEY=... bun benchmark/compare.ts                         # every agent on the PATH, three jobs, five runs each
OPENROUTER_API_KEY=... bun benchmark/compare.ts --agent llx=target/release/llx --keep benchmark/compare/<date>.json
```

llx, Codex CLI, Claude Code, OpenCode, pi, Copilot CLI, Freehand and jcode on the MCP job (`--far 200`), `debugkit` and
`shopkit`, all with one model of OpenRouter's on one host at one level of thought. Their calls go
through a meter on this machine (`lib/meter.ts`), which puts the same model, host and level into
each, counts the tokens by the host's own word, and keeps the key: no agent is given it. Each agent
has a clean home of its own with the settings it comes with (`lib/setups.ts`), so nobody's sign-in,
instructions or plugins take part, and does the MCP job once, uncounted, before the runs that count.
Every run is written to `compare/<date>.json` as it ends. `--record FILE` keeps every call of the
model's too: what was sent, and what of it the host read from its cache. `--keep` takes an earlier file's rows for the
agents that are not run now. A host is not as fast at every hour, so the build of llx that ran beside
those agents is run again beside the new one, and what it took at both hours is kept too
(`compare/<date>-before-split-<hour>.json`, in UTC) and told under the table.

The server of the MCP job says that its tools only read, as they do, which some agents wait for
before they call any together. It counts its calls: an answer found with fewer than the 74 it takes
went round it, and is not solved.

### What it came to

Eight agents did three jobs on DeepSeek V4.1 Flash (the December 14 release), on DeepSeek's own host and at low effort. The median time of a run, 2026-12-25 (Freehand and jcode 2026-12-29):

| Agent | 74 calls to an MCP server | Nine bugs to mend | Six modules to write | Price of the three |
| :-- | --: | --: | --: | --: |
| **llx 0.16.0** | **8.0 s** | **18 s** | **14 s** | **2.2¢** |
| OpenCode 2.6.7 | 10 s · 1.3× | 33 s · 1.8× | 48 s · 3.4× | 2.8¢ · 1.3× |
| Claude Code 2.1.358 | 23 s · 2.8× | 39 s · 2.1× | 45 s · 3.1× | 3.3¢ · 1.5× |
| jcode 1.12.0 | 21 s · 2.6× | 44 s · 2.4× | 42 s · 2.9× | 2.9¢ · 1.3× |
| pi 1.11.0 | 30 s · 3.7× | 29 s · 1.6× | 51 s · 3.6× | 2.3¢ · 1.0× |
| Freehand 0.2.1 | 46 s · 5.8× | 37 s · 2.0× | 38 s · 2.6× | **2.2¢** · 1.0× |
| Copilot CLI 1.0.129 | 24 s · 3.0× | 64 s · 3.5× | 55 s · 3.8× | 3.9¢ · 1.8× |
| Codex CLI 0.180.0 | 20 s · 2.5× | 48 s · 2.6× | 122 s · 8.5× | 4.7¢ · 2.1× |

Every run was solved. A model writes one word after another, so six modules written in one reply take as long as all six together. llx has the model name the parts that need nothing of each other and does them [at the same time](../docs/tools.md#split). Each part reads its own files at the full price, but a session starts [from the cache](../docs/usage.md#the-prompt-cache) of the one before it, so llx did the three jobs for what Freehand did, the cheapest of the others. `"split": false` in `settings.json` turns the parts off.

llx ran nine hours after the others, and Freehand and jcode four days after llx, with no llx beside them to tell how fast the host was then. An older build of llx, which had run beside the first five, was run again beside 0.16.0 and took 82 s for the three jobs, where it had taken 78 s: the six modules went faster (42 s after 47 s), the other two jobs slower (8.1 s after 6.7 s, 31 s after 24 s).

<sub>Ten runs of each job for llx, three for the others, but two of the MCP job for OpenCode and five for pi, which took 9 to 38 s. Every agent had a clean home with the settings it comes with. The MCP server took 200 ms a call, as one across the network does. The price is the host's. Freehand has one tool, bash: there the model wrote a script that made the calls one after another, each starting the server anew ([its runs](compare/2026-12-29-freehand.json), and [jcode's](compare/2026-12-29-jcode.json)). On its own GPT models Codex calls MCP servers from a program, as llx, OpenCode and pi do here; on this one it does not. Every run: [benchmark/compare](compare/2026-12-25.json), and the older llx's [beside the others](compare/2026-12-25-before-split-0530.json) and [beside 0.16.0](compare/2026-12-25-before-split-1448.json).</sub>

## A long session, its conversation kept to a size

What `--autocompact` is worth ([a long conversation](../docs/usage.md#a-long-conversation)), in two
sessions driven over ACP, as an editor drives them. `--way label=VALUE` is what the option is given,
and `--way label@/path/to/llx=VALUE` another build; each way is run `--repeat` times.

```bash
bun benchmark/series.ts --way "none=max" --way "trim=60k trim" --way "summary=60k summary" --repeat 3
bun benchmark/memory.ts --way "none=max" --way "trim=50k trim" --way "summary=50k summary" --repeat 3
```

`series.ts` is a day's work in one conversation: 14 jobs one after another in `debugkit`'s project, four
faults mended, eight things added, a list of what was changed and what had failed at the start. Each is
held to tests, those of what was added not given to the agent, as it ends and again at the end of all.

gpt-6.1-terra at low, two whole runs of each way (2026-12-27); left to grow, the conversation comes to
some 75k tokens, so 40k is about half of it:

| Way | Passed | Compactions | Requests | Largest request | Cost | Time |
|---|---|---|---|---|---|---|
| nothing set | 30 of 30 | 0 | 53, 60 | 78k | $0.25, $0.28 | 211, 268 s |
| `60k trim` | 30 of 30 | 2 | 55, 62 | 53k | $0.27, $0.28 | 246, 296 s |
| `40k trim` | 30 of 30 | 2, 3 | 57, 64 | 41k | $0.21, $0.26 | 243, 280 s |
| `60k summary` | 30 of 30 | 1, 2 | 62, 64 | 56k | $0.23, $0.30 | 270, 316 s |

Nothing is lost at half the length. What it saves shows in sessions many times longer than the size.

`memory.ts` asks what is still known of the beginning: what to keep to, a probe that runs once, a
design, a mended fault, then eight long logs, and 12 checks of what came first, by the words of an
answer or the files, none by a model. gpt-6-luna at low, at a size of 50k:

| Way | Runs | Knows | Compactions | Requests | Input tokens | From the cache | Cost | Time |
|---|---|---|---|---|---|---|---|---|
| nothing set | 3 | 36 of 36 | 0 | 37 | 3.9M | 95 % | $0.058 | 126 s |
| `trim` | 3 | 36 of 36 | 5 | 45 | 1.7M | 83 % | $0.044 | 114 s |
| `summary` | 6 | 72 of 72 | 6 | 46 | 1.7M | 78 % | $0.055 | 190 s, 71 of them to sum up |

A summary alone forgot what only an output had said, in five of nine runs, and did not look for it. It
does since its model is told, as it is asked for the note, that the outputs stay in a file, and finds
each by its command and its lines.

## What a run is judged by

The task as a whole, from the prompt to the agent's last word:

- **solved**: every test passed (and how many did, of how many);
- **wall s**: the seconds the task took, split for llx into the model's (`model s`) and the rest
  (`the rest s`: llx and the tools, the commands, `bun test`);
- **turns**: the model's requests;
- **cost $**: what the run would cost at the model's price in the catalog (a ChatGPT sign-in pays
  nothing per run, but the price is how runs compare);
- **cache %**: the share of input tokens read from the prompt cache;
- the tokens in and out, the calls, the commands that failed (any that did not exit 0: a timeout,
  a signal, a call refused), the patches and those that failed, and whether the agent changed the
  fixed files (`tampered`).

## The results

Everything a run leaves is kept, in git, to read again later:

```text
results/<date>_<time>-<task>/
  run.json           what ran (the agents, their versions, the machine, its load) and each run's measures
  summary.md         the same as tables
  <agent>-<n>/       one run's logs, compressed:
    events.jsonl.gz    the agent's own events (llx's --json, Codex's --json)
    session.jsonl.gz   Codex's session file: each model request's tokens
    stderr.txt.gz      what it wrote on stderr
    test.txt.gz        `bun test` after the fixed files were put back
    src.tar.gz         the code it wrote
    answer.md          its last words
```

The cost is worked out the same way for every agent, from each model request's tokens at the
model's price in llx's catalog (`packages/providers/models`).

`HISTORY.md` is made again from every `run.json` after each run (`bun benchmark/run.ts --history`
makes it alone): a table a task, a row per agent per run: the model, whether it solved the task, its
medians and what the run was for (`--note`, so say what changed). A run is one by default (`--repeat N`
for more); compare rows of one task and one model.

Record on the Mac with nothing heavy running beside it (a build, Docker); the load is in each
summary.

## The harness's own tests

`bun test ./benchmark/lib` tests what reads an agent's logs, with no agent and no network. Not `bun test ./benchmark`: the tasks' acceptance
tests fail on their stubs.
