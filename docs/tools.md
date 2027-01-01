# Tools

rig has nine tools for a hosted model (`web_search`, `web_fetch`, `find_similar` are the three Exa tools); a model on your own machine is offered `bash`, `apply_patch` and `ask` alone ([the lean way](usage.md#the-lean-way)); where a session has MCP servers (a plugin's, an editor's) also `mcp`, and with `--schema` also `result`, offered with every request and called once the work is done. The
set is deliberately minimal: a new capability goes into one of them (as an `action`), or is left
to the shell; the three Exa tools are a recorded tool decision (ARCHITECTURE.md B1a). The model works as you do at a terminal: it reads with `cat`,
`sed -n` and `rg` and runs the checks in the shell, and changes files with a patch, as free text with
nothing to escape. Its context names the script runtimes found on the session's `PATH` (`python3`, `node`, `bun`, only
those present) in a `Runtimes:` line, whether `rg` is installed in a `Search:` line, and, in a git repository, its branch, what changed in the
working tree (`git status --short`, 20 rows at most) and its last five commits, as the session began.

| Tool | What it is for |
| --- | --- |
| [`bash`](#bash) | Commands: reading, searching, running checks; a long one goes on in the background |
| [`apply_patch`](#apply_patch) | Files added, changed, deleted or moved, with a patch |
| [`ask`](#ask) | A question to you |
| [`agents`](#agents) | Pieces of a job done at the same time; other agents, in parallel |
| [`jobs`](#jobs) | Monitors, schedules, and the commands `bash` runs in the background |
| [`web_search`](#web_search) | Exa web search (`/search`) for ranked results and page excerpts |
| [`web_fetch`](#web_fetch) | Exa page contents (`/contents`) for one or more URLs |
| [`find_similar`](#find_similar) | Exa similar pages (`/find_similar`) for a URL or document id |
| [`mcp`](#mcp) | Only with MCP servers: a program that calls their tools |
| [`result`](#result) | Only with `--schema`, once the work is done: the data in your shape |

A turn's calls run in the order the model wrote them; those whose tool allows it run at once.
Once a call fails, the turn's later calls are answered unrun: they were written expecting it to
succeed. The last call of a reply the output limit cut off is never run as it stands: a cut
command may be missing its end, so it is answered unrun, and a cut patch is applied only up to
the file the cut fell in ([`apply_patch`](#apply_patch)).

## bash

- `sh -c` in the workspace or a `workdir`, with stdin closed. It runs in its own session, with no terminal, so a program that prompts fails at once; git and pagers are told not to prompt or page. It runs with `AGENT=1` (test runners that look for it, such as bun, print only what failed), `NO_COLOR=1` and `TERM=dumb`, and without `FORCE_COLOR` or `CLICOLOR_FORCE`.
- Two guards run before a command reaches the gate or the shell, returning their reason as a failed call to the model. A complex inline script (a multi-line loop or conditional, a long heredoc or embedded interpreter script, or too many lines, bytes or chained commands) is refused: write it as a script file with `apply_patch`, review the file, then run that file as one short command. A destructive delete (`rm -r`, `rm -f`, `find -delete`, `git clean -f`, `git reset --hard`) is refused the first time it appears in a session lane, with a note asking whether the command is necessary and suggesting a backup of the files it would remove; if the deletion is intended, run the exact same command in the same directory again to confirm it. A different command begins a new check.
- The model reads `Exit code: N`, `Wall time: 0.4 seconds`, then `Output:` with stdout and stderr as one stream, in the order written (one pipe for both) (a timeout reads `Timed out after: …`, a signal `Killed by signal: N`, a stop `Stopped: by the person`; a `workdir` adds `Directory: …`, a cut output `Total output lines: N`).
- A command is waited for at most 120 s (or its `timeout_ms`, if less). One still running then is not killed: it goes on in the background as a job of [`jobs`](#jobs), and the model reads `Still running after: …` with what it printed so far and the file its whole output is written to; `run_in_background: true` starts it there at once (a server, a long build), named by `description`, its limit `timeout_ms` (at most 2 hours). Its end comes back to the model once, as a `<background>` message with its report as above, at the task's next step, or as a task of its own when none runs; the history shows `$ name · Exit code: 0`. It runs at most 30 minutes from the move (10 in `exec`, whose task waits for it); `jobs list` lists it, `jobs stop` or `x` on its row ends it with everything it started, and so does the end of the session. A command that starts with `sleep` is killed at its wait instead: waiting is the jobs' to do. Ctrl-C kills a command waited for with everything it started, not one in the background.
- An agent keeps no jobs: its command is killed with everything it started at its `timeout_ms` (120 s by default, at most 600 s).
- A server started in the background (`cmd > log 2>&1 &`) outlives a call that ends on its own; in the sandbox it cannot open a socket, so `bash` needs `network: true`.
- A picture or a PDF among the output (`cat shot.png`) is [shown to the model](#pictures-and-pdfs).
- The output reads as a terminal shows it: colours, titles and links taken out, a line redrawn in place (`\r`, a progress bar) at its last state, a backspace applied; a line repeated is shown once with `... the same line N more times ...`.
- It keeps about 80,000 characters of a command that succeeded (the first 16,000 and the last 64,000, cut at lines), so the files read in one command come whole, and about 40,000 of one that failed (8,000 and 32,000), whose end is what matters, and a line over 2,000 characters is shortened with how many more it had. When anything is left out, the whole output goes to a file (`$TMPDIR/rig-output-<uid>/`, the directory 0700 and each file 0600, kept a day and 512 MiB at most, 64 MiB a file), and the cut is marked ``... lines A-B of N cut (C characters); read them with `sed -n 'A,Bp' <file>` (the whole output is in that file) ...``; when no file could be written, it says to run the command again with its output redirected. A non-zero exit is a normal result.
- Its commands run in an operating system sandbox ([sandbox and trust](modes.md#modes)) that writes only inside the workspace (never its `.git`) and its own scratch `$TMPDIR`, and opens no network; where the workspace is your home directory or holds it, or on Linux, they only read. Set `network: true` when a command needs the internet or to write outside the sandbox; it then runs outside the sandbox with your normal access. A command that fails because the sandbox refuses it is told so, and the model can run it again with `network: true` (on Windows, where there is no sandbox, commands already run with your normal access).
- The key variables of the provider in use (as the catalog names them, such as `DEEPSEEK_API_KEY`) and `OPENROUTER_API_KEY` are left out of a command's environment; other providers' variables stay, so a project's own tests can use them; a provider chosen later with `/login` has its variables left out too, from the next command on. That is no barrier, since a command can still read rig's own environment (`ps -E` on macOS; on Linux rig marks itself non-dumpable, so only root can read `/proc/<rig pid>/environ`, and a hosted CI runner gives passwordless `sudo`) and the saved key file. Where `bash` runs on input from strangers, see [CI security](ci.md#security).

## apply_patch

- A patch as free text, `*** Begin Patch` … `*** End Patch`: `*** Add File`, `*** Delete File`, `*** Update File` (with `*** Move to`), each update's hunks found by their lines and the lines around them. Where the provider takes a tool of free text held to a grammar (the ChatGPT sign-in, for a model the catalog says takes one), it is offered so; elsewhere as a function with the patch in one string. Every file is worked out before any is written; a hunk that does not fit changes nothing. A `*** End Patch` between two files is read as a separator: the whole is still one patch. The one exception is a patch the output limit cut off: the files before the one the cut fell in are applied (a file deleted to be added again in that one is kept), and the model is told to send the rest again. A change through a symlink lands on the file it points at, but `*** Delete File` on a symlink removes the link itself, as `rm` does, never that file, and a file added under its name in the same patch takes the link's place; `*** Move to` on a symlink moves the link: the link goes and the file it pointed at stays as it was, as with `mv`, but the new name is a file of its own, with the content read through the link.
- The model reads a summary: `Success. Updated the following files:` and one line a file, `A path`, `M path` or `D path` (a move is `D old`, `A new`). The diff is shown to you in the terminal, never sent to the model; a failure says why and that no file was changed.
- Writes are atomic (a new temporary file, then a rename) and keep CRLF line endings and permissions; a read-only file is refused, and a file with other hard links is written in place.
- It changes only files inside the workspace, never rig's own, including a file inside `.git`; a file that changed while the patch was being made is refused.

## ask

One to three questions to you, in a session only (not in `exec`). Each is shown with up to four options to pick with the arrows or a number (a question that allows several answers toggles them with Space, then Enter), and a last one to type your own answer; Esc skips it, and Ctrl-C stops the task. It asks no gate: it changes nothing.

- A question's `header` (a word or two) names it in a row of tabs above it: `☒` for those answered, `☐` for the one asked and those to come.
- An option's `preview` (a mockup, a snippet) is drawn in a box beside the options while that option is marked, with its description under it; on a narrow terminal, under the options. A preview cannot move the cursor or clear the screen, and past 20 lines the rest are counted.
- Once answered, the call shows each question with its answer (`Which layout? → Sidebar`).

## agents

Does independent pieces of a job at the same time, and starts other agents and works with them.

### split

A model writes one word after another, so six modules written in one reply take as long as all six together. When what is to be written or mended comes to two or more pieces that need nothing of each other's text (modules, failing test files, pages), the model names them in one call, `split`, and rig has each done by a copy of the conversation, all at the same time. Splitting a task lets its parts work at once.

- A part names the `files` it has to see whole and its `check`, the project's own command that fails now and passes once that part is done. It begins with the text of those files and with what its check says, so its first turn is the work itself; its check is run again each time its files change, and once it passes the part is done, with no turn spent on looking or on saying so. A check that answered at once before the work is ended after a minute, so a part that wrote an endless loop is told. A part with no check (a page of documentation), or with one that proves nothing, as it passed before the work or took more than 2 s to say, says itself when it is done.
- The checks are run before any part begins. Where some fail and others pass, as when the model names a part for every module and not all have a fault, a copy of the conversation is asked in one question which of those that pass ask for more than a check can see. Those are begun too, and the rest not; with no clear answer all are.
- What the conversation has read is not given again, and a copy's first request starts where the provider's prompt cache already holds the conversation's. A long file that several parts name is given to none of them: each reads the lines it needs. Of a long test its check runs, a part is given the start and the places the check failed at.
- Once all are written, a check that had not passed is run again, as one part that does not compile yet fails the checks of all; a part whose check still fails goes on once more. Then `then`, the check of the whole, is run, and the model answers.
- Up to 8 parts work at once and the rest wait; a split has 32 at most. Each is listed under the prompt with what it does now, has a view of its own, stops with `x` on its row, and runs like any agent. The commands a part and `then` name pass [plugin hooks](usage.md#plugins) as any command does.
- It is quicker and it costs more, as each part reads its own files at the full price: a little more input tokens for the extra context. What a part writes should be worth that.
- The model is asked once in a task, after its first calls, how many pieces the work is. In such moments with one piece, or with steps that build on each other, it split none. `"split": false` in `~/.config/rig/settings.json` turns it off.

### Other agents

The model starts one only when you, or the project's instructions (AGENTS.md), ask for agents, delegation or parallel work.

- `spawn` (a task, a short name, and `context`) starts one on a thread of its own and returns at once; `send` tells one more (read at its next step while it works, or a new task once it is done); `wait` (some or all, `timeout_ms`: 30 s by default, 600 s at most) returns the answers that came; `list` shows them; `close` ends one. At most 6 are open and 8 working, a closed one that has not stopped yet among them.
- An agent's answer, its final message, reaches the main agent by itself at its next step as an `<agent_result>` message; a task does not end while its agents work.
- An agent is a session of its own whose parent is the main one: it has the same tools but `agents`, `ask`, `jobs` and `mcp` (one level, and nobody to answer it), offered the same way, with its effects marked `[agent name]`.
- By default an agent is a fork: its conversation is the main one as the last request sent it, then the turn that started it, so it reads nothing again and its first request starts where the provider's prompt cache already holds the main session's. With `context: "fresh"` it opens with the context alone and sees nothing of the main conversation.
- It stops with the task (Ctrl-C, the time limit) or alone (`x` on its row), and what it spends counts in the task's turns and cost (and in `--json`'s `usage`).
- Its tasks are saved as a session that names its parent; `rig sessions` lists the main ones with how many agents each started, and `resume` never picks an agent's.

## jobs

Work that comes back later.

- `monitor` waits for one thing to happen: its `command` is a quick check, run every `every` seconds (10 by default, at least 5; each run killed after that long, 30 s at most) until it exits 0. The main agent is told once, as a `<monitor>` message saying how it ended (`met after 4 checks (32 s)`, `timed out after 30 checks (5 min)`, or `could not run` at once for a check that exits 126 or 127) with the last check's exit code and output (its last 40 lines, each cut at 400 characters): at its next step while a task runs, else as a task of its own. Its time is `timeout_ms` (5 min by default, 30 at most; 10 at most in `exec`, where the task waits for it). Each check is sandboxed as `bash`'s commands are, in a session of its own, without the key variables `bash` leaves out and without its `AGENT`, `NO_COLOR` and `TERM`. A command that runs long and ends by itself is `bash` with `run_in_background` instead; nothing hands the agent a stream of lines.
- A job stopped by the agent (`stop`) says nothing more; one you stop (`x` on its row) is told to the agent with your next task, and opens none of its own.
- `schedule` gives a `prompt` back as a task of its own at a time: `in` (`45m`, `2h`, `1d`), once; or a 5-field `cron` in local time (`*/10 * * * *`, `0 9 * * 1-5`; when both day fields are restricted a day matches either, and a field that starts with `*`, `*/2` too, is not: a day then matches both), once or `recurring` (for 7 days at most). It runs between tasks, behind what you queued, while the session is open (not in `exec`; not restored by `resume`; no jitter).
- At most 8 monitors and 50 jobs. `list`, `stop`.

## mcp

Offered while the session has MCP servers: [a plugin's](usage.md#plugins) or [an editor's](reference.md#mcp-servers). The model writes a JavaScript program, as free text, in which each server is an object and each of its tools a function:

```js
const { orders } = await shop.list_orders({ page: 1 });
const all = await Promise.all(orders.map((id) => shop.get_order({ order_id: id })));
const paid = all.filter((order) => order.status === "paid");
print(paid.length, paid.reduce((sum, order) => sum + order.total, 0));
```

- One program does what would take the model a turn for each call. Calls started together run at the same time, 32 at once and 2,000 in a program. What they give stays in the program: the model reads what it prints, cut as [`bash`](#bash)'s output is, and nothing else.
- The variables at the top of a program are still there in the next one, and the model is told their names, so a second question about the same data asks the servers for nothing. They go when the session ends, when you stop a program or it runs past a limit below, and when their data no longer fits; the model is told that too.
- A program that goes down a list a server gave it, one call after another, does not wait for each: from the second on, rig makes the next calls ahead, and the program finds them answered. Only tools whose server marks them as reading (`readOnlyHint`) are called so, and never again in that program once it does anything else. A program that ends early leaves a few calls made for nothing; you see how many.
- A picture, a PDF or a file a tool gives comes to the program with its bytes, in base64, beside the rest of the answer: it can hand it to a command or to another tool, and [sees it](#pictures-and-pdfs) by printing it. A link (`resource_link`) opens with `await link.read()`.
- A call gives the tool's data: its structured content, or its text, parsed where that is JSON. A whole number JavaScript cannot hold (past 2^53, an id most likely) comes as its text, and goes back to the server as the number it was. A call that fails or is refused throws, and the program may catch it.
- `sh(command, input)` runs a command as `bash` does, with `input` on its stdin and 120 s at most, and gives its stdout. One that fails throws, with its `code`, `stdout` and `stderr` on the error, so a program never goes on as if it had worked; what one that did well says on its stderr, the model is told after the program. The hooks see a command and its input as one, `command <<'INPUT'`, so what a shell is handed to run is seen as one call. `types("shop.get_order")` says all there is on one tool, `types("shop")` a line on each.
- Few servers say what their tools give. rig learns it from the answers: the names of the fields and the kinds of their values, never a value. It is kept [on this machine](../SECURITY.md#what-rig-keeps-on-this-machine) and told to the model from the first turn of the next session, so its first program can be the whole job.
- The program can do nothing else: its engine has no files, network or processes in it, holds 512 MB at most, and stops a program after 10 s of computing without a pause, or 10 minutes in all, your time over a question left out. Every call it makes passes the hooks as one made alone does. A hook that refuses one call stops the program and the rest of its calls get no answer.
- You see the program, what it printed and the calls it made (`Calls: shop.get_order ×40`); the log has each call with its arguments. When a program fails, the model reads why, on which line, which calls were made by then, and which got no answer, so may have been done or not.

## Pictures and PDFs

A model that takes pictures sees them wherever they stand in what comes to it: in what a program of [`mcp`](#mcp) prints or fails with, and in what a command prints, so `cat shot.png` shows the picture. rig knows a PNG, JPEG, GIF, WebP or PDF by its bytes, whatever a server or a file calls it.

- A word stands in its place in the text, and the picture comes beside it: `[picture 3, 1280x900, number 3 of the 16 shop.album gave: below]`.
- Each model sees up to a size of its own, and a larger picture is made as large as that. A page's long screenshot would come out a strip nobody can read, so it is given in two to four parts.
- More than four large pictures go on numbered sheets, each smaller but still large enough for its small print to be read, its number above it. The model prints one alone to see it whole.
- One you [attach](usage.md#attaching-files) is fitted to the model the same way, and never put on a sheet.
- A picture that is broken or cut off is said to be, and never sent: a host refuses the whole request for one. A sound, a video or an archive is named, for a command to read.
- A model that takes no pictures reads the words. Which take what is the [catalog's](../MODELS.md) to say; Ollama, LM Studio and llama.cpp's server say it of their own models.
- A conversation holds at most 48 of them, or 8 MB: past that the older half goes, and the model is told it may take them again. When a host refuses a request with them, rig asks again without.
- An editor shows the pictures with the call; the terminal shows their words.

## web_search

Three tools use Exa's API on `EXA_API_KEY` in the environment (hidden from commands and MCP
programs), through rig's web port. Each call sends its whole request to the Exa endpoint named
below unless a plugin hook refuses it. Results are treated as untrusted data: control and bidi
characters are stripped, non-http(s) URLs dropped, `EXA_API_KEY` redacted from output and errors,
and the report capped at 12,000 characters; each call has a 20 s deadline and a 1 MB answer cap
(ARCHITECTURE.md B1a).

### web_search

`POST https://api.exa.ai/search`, returning ranked results with highlights or page text.
Arguments: `query` (required), `type` (`auto`, `lite`, `deep-lite`, `deep`), `numResults`
(1–100, default 10), `includeDomains`, `excludeDomains`, `userLocation`, `highlights` (default
true), `maxCharacters` (100–10000), `maxAgeHours` (`-1` cached only, `0` live, 1–720 hours).

### web_fetch

`POST https://api.exa.ai/contents`, returning the text, highlights or summary of given pages.
Arguments: `urls` (required, up to 20 HTTP(S) URLs), `text` (default true), `highlights`,
`summary`, `maxCharacters` (100–10000).

### find_similar

`POST https://api.exa.ai/find_similar`, returning pages similar to one URL or Exa document.
Arguments: `url` or `documentId` (one is required), `numResults` (1–100, default 10),
`includeDomains`, `excludeDomains`, `maxCharacters` (100–10000).

## result

Offered only with `--schema`, and then with every request: a `result` call alone, its `data` matching the JSON Schema, ends the task. When the model answers in words instead, rig asks it for the call. OpenAI's APIs are told to force it; on other hosts the model may answer in words again, and is asked again. Data that does not match goes back to be fixed. When neither brings data that matches, after three requests at most, the run ends `no_data` (exit 1). How a task ends, and where the data goes, is in the [reference](reference.md#exit-codes).
