# Using rig

The everyday reference: the command line, a session's keys and slash commands, sign-in and
models, and how sessions are kept. For the short version see the [README](../README.md).

- [Command line](#command-line)
- [In a session](#in-a-session)
- [Signing in and choosing a model](#signing-in-and-choosing-a-model)
- [Sessions](#sessions)
- [Project instructions](#project-instructions)

## Command line

`rig` opens a session at the terminal, and `rig exec` (or `-p`) runs one task and exits. `rig decide` asks one question about stdin and prints the option the decision model picked.

```bash
rig                                                        # a session at the terminal
rig "fix the failing test in src/parse.rs"                 # a session that starts with this task
rig -c                                                     # go on with the newest session here
rig exec "fix the failing test in src/parse.rs"            # one task, then exit (also: rig e, rig -p)
rig exec "run the tests and fix what fails"             # one task, then exit
git diff | rig -p "review this change"                     # piped stdin is added to the prompt
rig exec - < task.md                                       # the prompt from stdin
rig exec "fix the lint" </dev/null                      # from a script whose stdin stays open
rig exec --json "update the changelog" | jq -c 'select(.type == "tool.call")'
rig exec --schema '{"type":"object","properties":{"version":{"type":"string"}},"required":["version"]}' \
    "which version is this crate?"                        # the data alone on stdout
rig exec resume --last now update the README               # one more task in the newest session
git diff | rig decide "Does this break the public API?"    # yes or no, in about a second
```

With `exec`, given a PROMPT, stdin that is not a terminal is read (up to 256 KiB) and added to the
prompt in a `<stdin>` block; when it is a pipe, rig says so on stderr first. A caller whose stdin
stays open (a harness with a pipe, `ssh` without `-n`, a `while read` loop) should pass
`</dev/null`.

Commands run in the OS sandbox with no network by default; the model sets `network: true` on
`bash` when a command needs the internet ([sandbox and trust](modes.md#modes)).

### Options

| Option | Meaning |
| --- | --- |
| `-C, --cd DIR` | The workspace: paths resolve in it and files change only inside it. Default: the current directory. |
| `-i, --image FILE` | Pictures (PNG, JPEG, GIF, WebP) attached to the first task, in a session or in `exec`. Repeat it, or separate them with commas. A file that is missing or not a picture is a usage error, before any model is called. |
| `--plugin-dir DIR` | Load a plugin: its skills, MCP servers and hooks ([Plugins](#plugins)). It [runs with your rights](../SECURITY.md#what-rig-can-do-on-your-machine). Repeat it. |
| `-p, --print` | Run the prompt as one task and exit, as `exec` does. |
| `-c, --continue` | Go on with the newest session of this directory, as `resume --last` does. |
| `--json` | With `exec` or `-p`: one JSON event per line on stdout (see [`--json`](reference.md#json-events)). |
| `--schema SCHEMA` | With `exec` or `-p`: end with data matching this JSON Schema (inline, or `@file`), printed alone on stdout. |
| `-o, --output-last-message FILE` | With `exec` or `-p`: also write the final answer, or the data with `--schema`, to FILE. With `--schema` and no data that matched, the file is left empty. A FILE in no folder that exists is refused before any model is called. |
| `--atif FILE` | With `exec` or `-p`: write the run's trajectory to FILE in ATIF-v1.6 (each step's reasoning, calls, results and tokens, an agent's under `subagent_trajectories`), replaced whole after every step, so a run killed at its time limit still leaves a readable file. A FILE that cannot be written is refused before any model is called. |
| `-v, --verbose` | Show each tool result and model turn in the trace, a turn with how long its first word took and how fast it was written. With `--json`, the trace also goes to stderr. |
| `--provider PROVIDER` | Where the agent's chat model comes from: a provider of the model catalog by id: `openai` (a ChatGPT sign-in or a key), `openrouter`, `anthropic`, `deepseek`, `xai`… Env `RIG_PROVIDER`. Default: the one `/login` saved, else the one signed in to. In a session, the saved choice wins over an ambient `RIG_PROVIDER`; an explicit flag, or an ambient value in `rig exec` / `-p`, still overrides it. |
| `-m, --model MODEL` | The agent's chat model, a model id of the provider's (any OpenRouter id works). Env `RIG_MODEL`. Default: the one `/login` saved, else `gpt-6-luna` on OpenAI and `anthropic/claude-haiku-5.5` on OpenRouter. In a session, the saved choice wins over an ambient `RIG_MODEL`; an explicit `-m`, or an ambient value in `rig exec` / `-p`, still overrides it. |
| `--reasoning LEVEL` | How much the chat model reasons: `off`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max` or `ultra`, as far as the model takes it (a level it does not take is a usage error; `/login` lists its levels). Env `RIG_REASONING`. Default: the one `/login` or `/model` saved for that model, else the model's own. In a session, the saved choice wins over an ambient `RIG_REASONING`; an explicit flag, or an ambient value in `rig exec` / `-p`, still overrides it. |
| `--lean [WHEN]` | Ask the model [the lean way](#the-lean-way): short rules, and no agents or jobs. `auto` (a model on this machine is asked so, any other in full), `always` (`--lean` alone, before another option or at the end) or `never`. Default: `lean` in `settings.json`, else `auto`. |
| `--autocompact SIZE\|WAY` | When a long conversation is [compacted](#a-long-conversation), and how: a size (`200k`, `1m`, `auto`, `max`), a way (`trim`, `summary`), or both (`"200k summary"`). Default: `autocompact` in `settings.json`, else `auto` and `trim`. |
| `--spec auto\|on\|off` | Keep a project's spec in `spec/` from fixed templates: `auto` initializes on a real task, `on` for every plain goal, `off` leaves it alone. `rig spec init|validate|new` works either way. Env `RIG_SPEC`, default `auto`. |
| `--decision-model MODEL` | `rig doctor` only: the decision model it checks (a session or `exec` refuses the flag). Env `RIG_DECISION_MODEL`, default `~typesafe/jev-latest`. |
| `--max-turns N` | Model turns for one task (1 to 10000). None by default: `--timeout` bounds a task in `exec`. |
| `--budget USD` | Dollars one task may spend (more than 0, e.g. `0.50`). It stops at the next model turn once its turns and its agents' have cost that. A cost is the provider's where it reports one (OpenRouter), else the catalog's price for the tokens (a ChatGPT plan's requests at their API-equivalent value); a model the catalog has no price for never reaches it. |
| `--timeout SECONDS` | Seconds one task may take (at most 86400; by default 1800 in `rig exec`, and none in a session, where you stop a task yourself). At the limit a command or agent running is killed, and the task stops at once, as out of time (exit 2), or while it waits on its monitors or agents. Time spent waiting on you (a question) does not count. |
| `--control` | Enforce a `Plan`, `Act`, `Check`, `AwaitPerson` state machine on tool calls; its transitions are appended to the session file so `rig resume` rebuilds the state. |
| `--plan` | Draft a two-level plan in a fresh context, check each step's tool, done condition and dependencies, run ready waves in dependency order and replan when progress stalls. |
| `--review` | After a finished task, ask a separate fresh-context model to review the goal, the steps and the answer, and feed grounded findings back as one follow-up task (at most two rounds). |

### Commands

A command comes before its options: `rig exec "…"`. After an option, `exec`, a command's name
alone, or one before a session's id (`resume 1700000000-ab12`) is refused; `--` before it sends it
as a prompt.

- `exec [PROMPT | -]` (alias `e`): run one task without a session and exit, with the answer alone on stdout. `exec resume [ID | --last] [PROMPT]` runs one more task in a saved session. In CI, the [GitHub Action](ci.md#the-github-action) runs it.
- `decide QUESTION [FILE…]`: ask the decision model one question about stdin, or about each file on its own (`--choices a,b,…` instead of yes or no, `--expect CHOICE` to exit 1 on any other, `--json` for the probabilities and the cost), and print the option it picked. No agent, no tools; it needs an OpenRouter key. The [reference](reference.md#rig-decide) has its options and exit codes.
- `plan validate|ready|detail|replan`: check a plan file (JSON or Markdown) before any step runs, list the steps ready in parallel, show what to rewrite after a trigger, or compute a replan.
- `memory rules|search|write|maintain`: read a project's rules, search scoped lessons with a source, write one lesson at the end of a job, and retire old ones. Entries from outside are never stored as rules.
- `spec init|validate|new decision|research`: initialize `spec/` from five fixed templates, validate it, or write the next numbered decision or research file with no model call. `-C DIR` selects the project directory.
- `resume [ID | --last] [PROMPT]`: go on with a session at the terminal. `--last` is the newest session that ran in this workspace (else the newest of all, with a note).
- `sessions`: list the saved sessions, newest first, with the directory each ran in: the last 30, and on stderr how many older ones there are.
- `logout`: forget every saved sign-in: the ChatGPT tokens, every provider's saved key and every key `/login` saved for a host. A key still set in the environment is named, to unset, and so is a host whose key is written in `settings.json`, which stays as it is. (Signing in is `/login` in a session.)
- `doctor`: check the sign-ins, both models (the agent's and the decision model, `--decision-model`) and the shell.

## In a session

A session needs a terminal on stdin that its interface can draw on; without one (or where the
interface cannot start) it is a usage error pointing to `rig exec`, which prints the same blocks
(each call, the answer, how it ended) without the live part.

### The screen

- The transcript is drawn in the alternate screen, so rig owns scrolling, selecting and copying. When the window's width changes, on Ctrl-O and when another session is shown, rig clears the terminal, its scrollback too (what was there before rig with it), and prints the session again from the top. Only the bottom is redrawn: the call running, `Working (12s · esc stop)`, the messages you queued meanwhile, and the prompt `❯`.

### Selecting and copying

- Drag the mouse over the transcript to select text as you would in a document; double-click selects a word, triple-click a line, and Shift+click extends. A selection must cover at least one cell of transcript text: a lone click (including on a wide character's second cell) or a click on the composer or footer is not a selection. The selection stays highlighted after you release the button. Scroll back with the wheel. Any other key or a new click clears it.
- Ctrl-C copies a real selection (Ctrl-Shift-C and Ctrl-Y do too) without stopping a running task or clearing what you typed. With no selection, Ctrl-C clears what you typed first and a second Ctrl-C quits; ↑ brings the discarded draft back, and any other key disarms the quit. The copy holds the clean text: soft wraps are joined, hard line breaks, indentation and tabs stay, and bullets, quote bars and wrap spaces are left out. Where the clipboard takes rich text, the formatting (headings, emphasis, links, lists and code) goes with it, so pasting into a document keeps the format. Rig uses the system clipboard first and OSC 52 over SSH; under tmux, enable OSC 52 passthrough for the fallback.
- Under the prompt, a list shows the session, the agents it started (as a branch) and its jobs; with no agents and no jobs it is gone. Each row ends its time and tokens, or how a job runs or ended, at the right edge, as the footer ends its spend; the footer's left end says how full the model's context window is. The other sessions take one line, `← 2 other sessions (1 working, 1 waiting for you)`.
- ↓ from an empty prompt gives the list the keys: ↑↓ choose, Enter or → shows an agent's transcript, what a command in the background prints (as it prints) or what a monitor's last check printed, `x` stops an agent or a job, Esc or ← go back. A command or a monitor that ended stays listed with how (`✓`, or red `✗` when it failed or was stopped) until `x` removes it. One you stop opens no task: the model reads it with your next.
- Each session gets a short title from its first task, made in the background by the same model at its lowest reasoning level (the task never waits for it), shown in the list and saved with the session.
- A `bash` call shows its command and the first and last lines of its output, with how many are between them (`… +41 lines (ctrl+o to open)`). Ctrl-O opens what every call printed, whole and with its spaces as they are, and folds it again.
- An answer is drawn from its Markdown, with no markup left to read past: headings by their weight, lists (a bullet that says how deep the list is; a task's mark, `✓` or `☐`, where its bullet would stand), code with its tabs as columns under the file its fence names, a `diff` fence in green and red, a ` ```tree ` fence as a file tree, a formula (`$x^2$`, `$$ … $$`) as the Unicode a terminal has (`x²`), footnotes by number, a quote's source under it, a link's address after its text. A table's columns are aligned and given room by what they hold, its cells wrap, and its rows are ruled apart when they hold long text; on very narrow terminals, cells are shown vertically. A command in backticks stays on one row where a row holds it.
- The model is told the forms an answer may take, and they are drawn as what they are: `> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` and `[!CAUTION]` a callout behind a bar of its colour, `> [!STEPS]` stages down a rail, each name on a row of its own, `> [!TABS]` each variant under its label, `> [!STATS]` figures side by side, each number over what it counts (a list where no row holds them), `> [!PROS]` and `> [!CONS]` by `+` and `-`, `> [!DETAILS]` a section under its title, `> [!SOURCES]` links by number, each address on a row of its own. Where the answer is not drawn (a pipe, `--json`), the model is not told them and the answer is its text as written.
- An answer is drawn as the model writes it: each block that is done goes into the scrollback once, and only the one still growing is redrawn over the working line. Its words flow at an even pace, a word at a time, however the network hands them on (at most about a quarter of a second behind), and a row that comes into view comes up from dim. A block taller than the window goes into the scrollback a line or an item at a time. A line that takes a while to be written, a chart's data or a table's row, shows a row in the shape of what comes with a light passing over it, in the place it will stand; a card is never drawn empty. `"motion": false` in `settings.json` keeps the screen still: no light, no fading, the words shown as they come.
- While the model thinks, what it says of its thinking shows under `✻ Thinking`, dim, its latest lines (where the provider gives a summary: Anthropic's models, OpenAI's, the reasoning models OpenRouter and your own servers stream). When the answer begins it is kept above it as one line, `✻ Thought for 6s · ` and its first words. Ctrl-O opens every thought, the one being written and those kept, with what the commands printed, and folds them again; the transcript is printed again to match. Thoughts are not saved with the session.
- An answer may hold flowdown's components (Generative Markdown): a card in a rounded frame, a row or a grid of them, a metric, a progress bar, a chart of bars, `[words]{.green}` in a colour, and controls whose values the answer computes with. An answer with controls stays under the prompt while you work it: Tab on an empty prompt goes into it, onto its first control (`tab to use the answer's controls` under it says so); Tab, Shift+Tab, ↑ and ↓ walk the controls, ← → move a slider (Page Up and Page Down ten steps, Home and End to its ends) or walk, Space and Enter press a button, tick a box, choose and switch, a field takes what you type, and Esc, or Tab past the last control, goes back to the prompt. What a button or a form sends is your next message. Whatever you say next leaves the answer printed as you left it, with the task's end after it. An answer taller than the window shows the part around the control you are on, with how many rows are above and below. `widgets` in `settings.json` chooses what the model may use: `true` for every one, or a list of `colors`, `layout`, `figures`, `input`, `forms`, `state`, `logic`, `actions` and `practice`; left out (or `false`), none is taught, as their tags would be a long part of every request. A task printed once to a terminal (`rig exec` on a terminal) draws the cards and figures and is taught no control.
- Consecutive successful calls of the same verb (`Ran`, `Patched`) are joined under one bullet with `↳`; a failure, a question or a note between them starts a new group.

### Typing

- Enter sends. Shift+Enter, Alt+Enter, Ctrl-J or a line ending in `\` start a new line; a paste keeps its lines and its tabs (each drawn as one space). Up and Down walk earlier entries.
- While a task works, Enter sends what you type to it, read at its next step (`↳`); Tab keeps it for after the task (`⏎`).
- Ctrl-R finds the last earlier entry with the words already typed (type them first; again for older ones). Ctrl-G writes the entry in `$EDITOR`. Ctrl-A and Ctrl-E go to the line's start and end; Ctrl-U clears the line before the cursor and Ctrl-K after it; Ctrl-W (or Alt+Backspace) deletes the word before it; Ctrl-_ undoes the last edit, a deletion whole and what was typed by word; Alt or Ctrl with ← → moves by word. Shift+Left and Shift+Right select (with Alt or Ctrl, by word; Shift+Home and Shift+End to the line's ends): Backspace or Delete deletes the selection, and typing or a paste replaces it. Ctrl-Z gives the terminal back and stops rig, as vim does; the shell's `fg` continues it with the screen drawn again, and the session's tasks go on meanwhile.
- Leaving (Ctrl-C twice, Ctrl-D, `/exit`) prints, dim under the history, for each session with a task (the one shown first) what it spent, `Session usage: 24.1k in · 87% cached · 1.2k out · $0.042`, and `Resume this session: rig resume <id>`.
- A paste goes in as text, to read and change; one past five lines or 500 characters shows as `[Paste: 120 lines]` and is sent whole. Such a mark, as one of a file or a picture, is one step for the arrows and goes whole with one Backspace.

### Stepping back: Esc and Ctrl-C

Esc and Ctrl-C each undo the innermost thing open, one step at a time; Ctrl-C also stops work when nothing is selected. In order: a real visible selection (Esc clears it, Ctrl-C copies it and leaves the task running); a line typed in a question goes back to its options; a search's query is cleared (Ctrl-U clears it too); a list closes; a question closes (Esc answers no, Ctrl-C answers no and stops the task that asked); a step of `/login` goes back to the one before; in an agent's view Ctrl-C stops that agent alone, then goes back to the main view; a task running stops (while it stops, a second Ctrl-C quits at once, as the footer says); a draft is cleared (↑ brings it back, then a second Ctrl-C quits as on an empty prompt); and on an empty prompt the first Ctrl-C says `ctrl-c again to quit`, the second quits (asked first while work runs). Any other key disarms the quit, and a lone click is not a selection. Ctrl-D on an empty prompt quits too, asked first the same way. [Stopping and quitting](modes.md#stopping-and-quitting) says what a stop does and what quitting asks.

Each list's last line names only the keys that do something there, each with what it does: `tab provider · ←→ reasoning · enter select · esc cancel`.

### Attaching files

- Drag a file into the terminal or paste its path: a picture (PNG, JPEG, GIF, WebP, up to 8 MB) becomes `[image: shot.png]`, sent to the model as one from a copy kept in `~/.rig/pasted`; anything else becomes `[file: notes.md]`, sent as its path for the agent to read. Several at once work.
- `@` followed by a few letters lists the workspace's files; Enter or Tab puts the chosen path in.
- Ctrl+V attaches the clipboard's picture (Linux, macOS, Windows); on Linux it needs `wl-paste` on Wayland or `xclip` on X11. A picture up to 8 MB is saved in `~/.rig/pasted` as `[image: …]` and sent to the model with the message.
- `-i FILE` (`--image`) attaches pictures to the first task, in a session or in `exec`; a file that is missing, broken or not a picture is a usage error before any model is called.
- A picture or a PDF in the project needs no attaching: name it, and a model that takes them [looks at it](tools.md#pictures-and-pdfs) with `cat`.

### Slash commands

Typing `/` lists them. Tab completes the highlighted command; Enter runs the typed command when it is a whole one, else the highlighted one (`/mo` runs `/model`). A session's first message is read the same way: `rig "/status"` carries out `/status`.

| Command | What it does |
| --- | --- |
| `/login` | Signs in, and chooses the provider, the model and its reasoning level (see [below](#signing-in-and-choosing-a-model)). |
| `/model` (also `/models`) | Chooses the model and its reasoning level. |
| `/autocompact [size] [way]` | When a conversation is [compacted](#a-long-conversation), and how: chosen on one screen, or typed (`200k`, `auto`; `trim`, `summary`). |
| `/new` (also `/clear`) | Opens a new session and shows it, even while a task works; the old one goes on in the background. |
| `/status` | The model and how it is signed in, the workspace, when a conversation is compacted and how, the session. |
| `/rewind` (also `/undo` or `/checkpoint`, or Esc Esc on an empty prompt) | Goes back in the conversation to before one of its tasks (one picker, "Rewind the conversation to before"): the task's words come back in the prompt and the session's agents are let go. The files stay as they are: nothing records what a command changed. |
| `/diff` | The changes since the last commit, new files too. |
| `/init` | Writes an `AGENTS.md` for the project. |
| `/copy` | Copies the last answer that says something, with the same clean line breaks and rich formatting as a selection. |
| `/usage` (also `/cost`) | What the session spent. The footer's left end says how full the model's context window is as a whole percent over its compact window size (`2%/1M`, `14%/983k`): the last request's `input_tokens + output_tokens` over the model's `limit.input`, not rig's 150k trim ceiling, updated after every model turn. Its right end says what the session spent all along (`24.1k in · 87% cached · 1.2k out · $0.042`), a resumed session's earlier tasks included. |
| `/help` (also `/?`), `/exit` (also `/quit`, or Ctrl-D) | Help; leave. |

### A long conversation

Every request sends the whole conversation, and a model takes only so much. As a conversation nears its size (90 % of it), rig makes room in it and goes on, however small the model's window is and however long you work.

**The size** is `auto` unless you choose: the one a long session pays best at. Every request sends the whole conversation, so the smaller it is kept, the less a session costs; and the smaller, the more often something goes that is needed again. `auto` comes to:

- 150k tokens with `trim`, and 250k with `summary`, which keeps less of what goes and so pays further on;
- never more than where the model's price goes up (272k with OpenAI's models, 200k with Gemini and Grok, 100k with Claude Haiku 5.5: the catalog says it), nor than the model takes;
- all of the window with a model on your own machine: reading costs no money there, only time, and each time room is made the rest is read anew.

`max` is all the model takes, less room for its answer.

**The way** is one of two, `trim` unless you choose:

| | `trim` | `summary` |
| --- | --- | --- |
| How it works | rig takes out what is needed least, the oldest first, until 30 % of the size is left: the model's reasoning, then outputs and large arguments, each leaving a line that says how to read it again, then whole steps, then the model's own old words | The model writes a note to itself: what you asked and what still holds, what is done and decided, what is not known, what comes next. The note stands in the place of all but the latest steps |
| What it takes | Nothing: no model is asked | One more request each time, some 10 seconds with a hosted model |
| What it is good at | Exact things: a value, a line, a file met long ago | A long talk, where decisions matter more than outputs |

Either way:

- **The latest steps and your own messages stay** word for word. Only where that leaves too little room do your long older messages lose their middle, and, in a very small window, the oldest go. The task at hand always stays.
- **What went is listed**: the files changed, the long outputs by their commands, and the names, paths and numbers met in it.
- **Nothing is lost for a day.** The whole text of what went is in a file only you can read, in the temporary directory. The model is told where, with the lines each output is at, so it can look one up.
- **The prompt cache starts anew once** each time, so rig makes room rarely and much at once: at 150k tokens once in some 160 requests, over 81 recorded sessions longer than 200k.

Where no note comes (the model cannot be reached, or answers something else twice), the conversation is trimmed.

To choose:

- `/autocompact` shows both on one screen: ←/→ move along the sizes, ↑/↓ choose the way, Enter applies them, Esc leaves them as they were. `/autocompact 200k`, `/autocompact max`, `/autocompact summary` or `/autocompact 200k summary` does it in a line. It holds from the next request on, in every session, agent and `exec` run, with any model: one whose window is smaller goes by its window. The least is 20k.
- `"autocompact": "200k summary"` in `~/.config/rig/settings.json` is where it is kept, as you type it: a size, a way or both. Nothing there means `auto` and `trim`.
- `--autocompact summary` sets it for one run, over the settings.
- In an editor, the session's Auto-compact menu ([in the thread](editors.md#in-the-thread)).

`/status` says which holds.

A server on your machine that does not say its model's window is taken to have 128k tokens.

### Several sessions

- Each session is recorded in its own file, and Ctrl-C stops only the one shown.
- ← on an empty prompt lists the sessions in this project: those open (working, then waiting for you, then idle or done), "+ New session", then this directory's saved sessions, newest first: the last 20, and under them how many older ones there are. ↑↓ choose, Enter or → opens one (a saved one is resumed in a session of its own), `x` stops a session's task without switching to it, Esc or ← close the list.
- At most 8 are open: another closes the oldest idle one, and with none idle nothing opens (`8 sessions are working: stop one first`).
- A question from a session not shown names it (`session <name> (in the background)`), ignores keys for 300 ms and is answered as any other; its own choices wait until it is shown.
- When a session not shown finishes, the one shown says `● Session "…" finished · ← to open`.

## Signing in and choosing a model

`/login` goes step by step:

1. A provider: every one of the catalog in one list, the popular first, then the current one and those signed in to, then the rest by name; `✓` marks those signed in to or with a key set; type to search by name or id.
2. For one signed in to already: `Keep it` or `Sign in again`.
3. For one with two ways to sign in (OpenAI, OpenRouter): `Sign in in the browser` or `Paste an API key`. Then the sign-in itself.
4. Its model list: ↑↓ choose the model, ←/→ change its reasoning level, Enter confirms.

Each step is titled by its path (`Login › OpenAI › Model`), and Esc goes back one step, as you left it; at the providers it ends /login. Once a sign-in is saved, Esc at the model goes back to the providers, and ending there says you are signed in and which model is still in use.

- **OpenAI**, with a ChatGPT sign-in: your browser opens OpenAI's sign-in page and comes back to rig on `127.0.0.1:1455` (or 1457), and rig goes on by itself, with nothing to paste; requests are billed to your ChatGPT plan, and `/login` and `/model` offer the models the ChatGPT backend serves, those it serves alone too. On a machine without a browser, open the address shown elsewhere and paste the address the browser ends on.
- **OpenRouter**, with a key: paste it (it is not shown), or sign in in the browser for a new one. `OPENROUTER_API_KEY` works too, and wins over a saved key. Which of OpenRouter's providers serve the model is OpenRouter's choice unless `settings.json` says it under `openrouter.provider`, OpenRouter's own routing object sent as written with every request of the main model: `"openrouter": {"provider": {"only": ["deepinfra/fp8"], "allow_fallbacks": false}}` keeps every call on DeepInfra's fp8 endpoint (its prices, its cache), `"order"` prefers some, `"ignore"` leaves some out, `"sort": "price"` takes the cheapest. The decision model of `rig decide` keeps OpenRouter's choice.
- **Any provider of the model catalog** (Anthropic, Google, xAI, DeepSeek, Mistral, Groq, Moonshot, Z.ai, Together, Fireworks… 200+), with a key: paste it, or set the variable models.dev names for it (`ANTHROPIC_API_KEY`, `DEEPSEEK_API_KEY`…), which wins over a saved key. OpenAI takes an API key too, and is called over its Responses API with it as with a ChatGPT sign-in. Each other is called over OpenAI's chat completions at the address the catalog gives, but a model served over Anthropic's Messages API too (Anthropic's own) is called over it: its prompt cache, its levels and its thinking are only there, and over chat completions each turn would pay for the whole conversation again.

The models, their context windows, reasoning levels and defaults come from one catalog, models.dev's ([MODELS.md](../MODELS.md)): its files for the popular providers are built in, and a session fetches its newest data in the background, at most once an hour (`RIG_MODELS_REFRESH=0` turns that off); what it fetches is listed a minute later. Each request's cost comes from the catalog's prices when the provider reports none (a ChatGPT plan's as its API-equivalent value).

Models on your own machine are not in the catalog: rig asks the servers that run them. It looks for Ollama (`OLLAMA_HOST`, else `127.0.0.1:11434`), LM Studio (`127.0.0.1:1234`) and llama.cpp's `llama-server` (`127.0.0.1:8080`), for any server at `127.0.0.1:7117` (`local`), and for the servers you name in `settings.json`: `"local": [{"name": "box", "url": "http://box.lan:8080"}]` (one named as a known one replaces it: `local`, `ollama`, `lmstudio`, `llama.cpp`). Those that answer are `/model`'s `Local:` tabs, each with the models it runs now; when none answers the line reads `Local: none running`. `--provider local`, `ollama`, `lmstudio`, `llama.cpp` or your server's name picks one for a run, with `-m` a model it runs (its first when left out). The context is the one the model is loaded with, as the server says it; a reply is 8,192 tokens at most, a quarter of a smaller context; the reply is streamed, and no title is asked of the model, as such a server answers one request at a time. It is asked [the lean way](#the-lean-way). The models of `local` are asked to think or not: `--reasoning high` or `off` (the default). Installing a model is the server's own to do (`ollama pull`, `lms get`, `llama-server -hf`): it is listed the next time `/model` opens. While such a server works the session says how far it is, `Reading 896 of 1.5k tokens · 290/s`, then how fast it writes, `Working (12s · 5.9 tokens/s · esc stop)`: rig asks it (`return_progress` and `timings_per_token`, which `llama-server` takes; a server that refuses them is asked without). Every task ends with the speed its answers were written at, a hosted model's by the clock. `RIG_LOCAL=0` looks only for what the settings name.

Any other host that speaks OpenAI's chat completions, wherever it is, is named under `hosts`: `"hosts": [{"name": "work", "url": "https://llm.example/v1", "key": "…"}]`. It is a `Hosts:` tab of `/model` and `--provider work`, called as the catalog's plain hosts are, with none of a local server's limits: its reply is asked as a stream with its usage, read for as long as it keeps arriving (30 minutes at most) and given up after ten minutes of silence. Its models are those its `/v1/models` lists; what it does not say goes beside its address: `"models": ["big", "small"]` for a host that lists none (it is then not asked), `"context": 200000` for its models' window, `"output": 16000` for the most a reply writes (each request's limit is that, or the level's own bound of 32,000 tokens, 64,000 at the deepest levels, when it is smaller; both work under `local` too), and `"reasoning": true` for a host whose models take `reasoning_effort` when the catalog does not know them. `key` is left out when the host asks for none; one you write is kept in `settings.json` as written. A model the catalog knows under some provider (by its id, as a router names it, `anthropic/…`, or bare) takes that entry's reasoning levels, limits and cache marks, and a request the host says no cost for is priced by it: its vendor's price, which the host's own may differ from. Any other model is offered no reasoning level, unless its host says `"reasoning": true`, and its requests are not priced. A host at a catalog provider's own address (OpenRouter's under a name of yours) is called as that provider, with its key; what the settings say of its models (`context`, `output`, `"reasoning": true`) stands over the catalog's, so a model released since the catalog was fetched (on a new machine, the one built in) still takes its levels. `/login` adds one without the file: its last row, `Another host`, asks the address, a name and the key (Enter alone for none), checks that the host answers (a key it refuses is asked again), saves it (under `local` for an address on this machine, else `hosts`; its key in a file of rig's own, `~/.config/rig/host-key-<name>`, which `rig logout` removes) and goes on to its models.

`/model` chooses among the models of every provider signed in to, each provider a tab over the list (`OpenAI 36 · [OpenRouter 288]`, with how many models each lists): Tab and Shift+Tab switch, and the list opens on the current model's. ←/→ change the highlighted model's reasoning level inline, and Enter confirms both. The current model keeps its level, and any other starts at its own. A list longer than 12 is searched by typing (Backspace edits the query, Esc clears it, then cancels; `/model`'s search finds a model by its name or id in every tab, each tab counting its matches, and goes to the tab of the best one when the tab shown has none) and scrolls with ↑↓, PageUp, PageDown, Home and End. Shift+Up and Shift+Down move the level without a menu.

The choice is put in at once, in the same conversation, and saved as the default for later sessions and for `exec`: three keys of `~/.config/rig/settings.json` (under `XDG_CONFIG_HOME` when set), and nothing else (a file with a slip in it, no JSON object, is never written over: the choice is then not saved, and rig says where the slip is):

```json
{ "provider": "openai", "model": "gpt-6-luna", "reasoning": "low" }
```

### The lean way

A model on your own machine reads 100 to 400 tokens a second and answers one request at a time, so what a session tells it before your words takes 15 seconds to a minute, and every extra tool takes some of a small model's attention. It is asked the lean way instead: the rules in a short form, and `bash`, `apply_patch`, `ask` in a session and `mcp` where there are servers, each told in few words. That is under 6,000 characters before your words, where a session is told 24,000 in full. It has no `agents` and no `jobs`, so a command still running at its `timeout_ms` (two minutes by default, ten at most) is killed; it is not told the forms and components an answer can be drawn with; and it is asked for no title. Your instructions, your plugins' skills and the sandbox are as in any session.

`--lean` asks any model so, a small hosted one say, and `--lean never` asks a local one in full. `"lean": "always"`, `"never"` or `"auto"` in `settings.json` says it for every session, and the option comes first. A conversation keeps the way it began, as a change would make the model read it all again: switch models in the middle of one and rig says so in a line.

## Sessions

Every run is saved as a session in `~/.rig/sessions/<id>.jsonl` (JSON Lines: the session's header, then each task as it ends, and its title); set `RIG_SESSIONS` to keep them elsewhere. A session at the terminal or in `exec` records each task and how it ended, but not the conversation itself; `rig acp` also keeps the conversation, for the editor to load again. rig keeps a log as well, on by default: [what rig keeps on this machine](../SECURITY.md#what-rig-keeps-on-this-machine) lists it all, and how to turn it off. `resume` therefore starts a new conversation that is told the earlier tasks, and the directory they ran in; at the terminal, the earlier tasks and their answers are drawn first (the last 20). In a session, each task continues the same conversation.

A session at the terminal runs in the `rig` process that shows it, with its agents and jobs: in its directory, with its environment and the options its command line gave. Quitting ends its work (asked first while something runs); `rig resume` or `rig -c` goes on with it later from its file. A session is open in one `rig` at a time: another that resumes it while it is open is refused (`session <id> is open in another rig: quit it there first`), and the file is left as it was.

`rig spend [ID]` says what a session spent (the newest of this directory without an ID): by task, by agent (an agent's turns are counted in the session that started it) and by model, with the share read from the prompt cache and what was written to it; how fast each model read and wrote, where that is known; then each miss of the cache with its likely cause and the dearest requests. `/usage` in a session ends with the same report. A miss is also noted as it happens (`✻ The prompt cache missed…`), with its cause and cost.

`RIG_RECORD=<dir>` keeps each session's run whole, for reading it again later (how the history was fitted, what an elision cost): `<dir>/<id>.jsonl`, a JSON line per event as it happens, the task's goal, each call and its whole output as the model read it (before any elision changed it), the model's words, each model turn's usage, each elision, the answer, an agent's events named by the agent. It is off by default; the file is yours alone (0600), and holds what the tools read, so keep the directory out of a workspace you share.

## Plugins

rig loads plugins in the [Agent Plugins](https://github.com/agentplugins/agent-plugins-spec) format: a folder with a `plugin.json`, named by `--plugin-dir DIR` for one run, or by `plugins` in `~/.config/rig/settings.json` for all of them (`~/` is your home, and a relative path starts at the settings' folder):

```json
{ "plugins": ["~/plugins/house-rules"] }
```

- Its skills are listed to the model, which reads one when a task calls for it.
- Its MCP servers are called by programs the model writes with the [`mcp`](tools.md#mcp) tool.
- Its hooks run around each prompt, each message sent to a running task, and each call. A hook that cannot start is said once a session, and rig goes on without it.

Hooks and local MCP servers are programs that run with your rights, outside the sandbox ([Security](../SECURITY.md#what-rig-can-do-on-your-machine)). A repository never loads a plugin by itself.

## Project instructions

rig reads instruction files, so a repository that already has them works as it is:

- your own, for every project: `~/.rig/AGENTS.md`;
- the project's: in each directory from the git repository's root down to the workspace, the first of `AGENTS.override.md`, `AGENTS.md` and `CLAUDE.md`, root first, so a deeper file wins over a shallower one;
- a directory below the workspace: its file is not in the context; the prompt tells the agent to read it before working there.

A line that is only `@path` brings that file in (relative to the file, or `~/…`), three levels deep, each file once, as in CLAUDE.md. A project's file brings in nothing outside the repository, links followed; the session says what was left out (in an editor, rig's log does). Your own `~/.rig/AGENTS.md` brings in what it names. The task you give wins over every file. Each file is capped at 16 KiB, and the project's files at 32 KiB together, with a note when something was cut. They reach the agent in the context, before its first task.

`rig spec validate` checks that every rule in `spec/ARCHITECTURE.md` carries Scope, Provenance and Owner in id order, that each task carries intent, numbered acceptance criteria paired with evidence, and decisions with outcomes and sources, and that no unresolved placeholders remain. `scripts/check --only spec` runs it in CI.

### The prompt cache

A provider reads the start of a prompt it has seen before from its cache, at a fraction of the price, up to where the prompt changes. So rig puts what lasts first, and each session goes on from the cache of the one before it:

1. the system prompt and the tools, the same in every session, those only some have (`ask`, `mcp`) last;
2. the instructions and your plugins' skills, the same in every session of a workspace;
3. what is this session's own, a short message: the workspace, the OS, the date, and the repository's state;
4. the task.

A second session of a workspace, after a commit and with another task, read 97 % of its first request from the cache on DeepSeek V4.1 Flash and Claude Haiku 5.5, and as much on gpt-6.1-terra and gpt-6-luna in 21 sessions of 24 (2026-12-25). The cache is the provider's: it lasts minutes to hours, and now and then a request misses it. OpenRouter and OpenAI are given one name for all of rig's sessions, a hash of its system prompt, as they keep apart the cache of requests with other names.

Within a session nothing earlier in the conversation is rewritten turn by turn. Files are read once per session; a subdirectory's file comes in as the result of the call that reads it; a picture you attach stays. `/usage` and `rig spend` say what share was read from the cache.
