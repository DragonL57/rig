# Changelog

## Unreleased

## 0.18.0

- **You see how fast the model goes.** A model on your own machine reads a few hundred tokens a second
  and writes a handful, and the session only said `Working`. Now it says how far the prompt is read
  (`Reading 896 of 1.5k tokens · 290/s`), then how fast the answer is written (`Working (12s · 5.9
  tokens/s · esc stop)`), with `llama-server` and any local server that says it. A
  task's last line has the speed its answers were written at, for hosted models too, and `-v`, the
  log, `llx spend` and `/usage` have the rest. A speed is all the tokens over all their time.
- **A model on your machine is asked the lean way.** A session sent it 24,000 characters of rules and
  tools before your first words, and such a model reads 100 to 400 tokens a second. Now it is sent
  under 6,000: short rules and the tools for files and commands (`bash`, `apply_patch`, `ask`), with
  no agents, no background jobs and none of the forms an answer is drawn with. What runs without
  asking and the sandbox are the same. `--lean` asks any model so and `--lean never` none;
  `"lean": "always"` or `"never"` in `settings.json` does it for every session. A conversation keeps
  the way it began when you switch models in it. A server at `127.0.0.1:7117` is found by itself, as
  Ollama, LM Studio and `llama-server` are (`--provider local`).
- **A new file written without a `+` is written.** A small model often sends `apply_patch` a new file
  as it is, without the `+` its lines start with, and each such patch was refused and written again.
  Where no line of the file has one, what it means is plain, and the file is written as it stands.
  Where some have it, the patch is refused as before, with the line that lacks it.
- **A long conversation goes on, whatever the window.** llx let old outputs go and nothing else, so on
  a small window, a local model's say, it soon had nothing left to take, and the session ended: on a
  16k window each of 92 long recorded conversations did. Now old steps go after the outputs, then the
  model's own old words, and one output no longer fills the window: all 92 go on to their end. What
  went leaves the files that were changed, the long outputs by their commands, and the names, paths
  and numbers met in it, and its whole text is kept for a day in a file the model can look a line up
  in. ([A long conversation](docs/usage.md#a-long-conversation))
- **Or let the model sum it up.** `/autocompact summary` has the model write a note to itself when the
  conversation comes to its size, and go on from that, with your messages and the latest steps word
  for word. It takes a request and some ten seconds each time; `trim`, which asks no model, stays the
  way unless you choose otherwise.
- **A long conversation is kept to the size that pays best.** llx kept every conversation under
  272,000 tokens, whatever the model, and never said so. Now `auto` is 150k tokens where it is
  trimmed and 250k where it is summed up, never past where the model's price goes up, and all of the
  window with a model on your own machine. Over 81 recorded sessions longer than 200k tokens, a
  session costs about a third less so than at 272,000, and a half to a quarter of what it would left
  to grow.
- **And you can choose another.** `/autocompact` has the size and the way on one screen, or in a line
  (`/autocompact 200k summary`, `max` for all the model takes), for every session and model;
  `--autocompact` does for one run. Editors have the command, and the way in the session's menu.
  `/status` says which holds. ([A long conversation](docs/usage.md#a-long-conversation))
- **Claude over OpenRouter goes on after a compaction.** The newest Claude models refuse a request
  whose earlier messages changed under their reasoning. llx knew that of Anthropic's own API alone;
  over OpenRouter the session ended there. Now the reasoning that no longer fits is left out and the
  request asked again.
- **Gemini works with your Google key.** It failed at the first command it ran: `Function call is
  missing a thought_signature`. Gemini signs its calls and wants each signature back, and llx dropped
  it from a streamed reply. Through OpenRouter it was sent back already.
- **OpenRouter's errors say why.** `Provider returned error` was all that was shown of a provider's
  refusal. Now its own words follow, and a conversation it finds too long is shortened and asked
  again, as with every other host.
- **`--json` schema 8:** `turn` has `first_word_ms`, `read_tokens_per_second` and
  `written_tokens_per_second`, and `usage.agent` the two speeds of the task; `null` where they are not
  known. `compacted` is new: the conversation came to its size, with its tokens before and after.
  Nothing was renamed or removed.

## 0.17.0

- **The model sees the pictures and PDFs its tools give.** A screenshot from an MCP server reached a
  program as base64 and the model not at all. Now a picture or a PDF is shown to a model that takes
  it, wherever it stands: in what a program prints, in why it failed, in what a command prints
  (`cat shot.png`). llx knows them by their bytes, whatever the server calls them.
  ([Pictures and PDFs](docs/tools.md#pictures-and-pdfs))
  - Each model gets a picture in the size it reads best. A page's long screenshot comes in two to
    four parts: given whole, as agents give it, one of 1,440 by 9,000 pixels was a strip in which
    Claude Haiku 5.5, DeepSeek V4.1 Flash and Qwen 3.8 Flash read none of 16 values, and DeepSeek
    made nine up. In parts all six models we tried read all 16.
  - More than four large pictures go on numbered sheets, none made too small for its print to be
    read, and any one printed alone comes whole.
  - One you attach yourself is fitted to the model too, a long page in parts.
  - An editor shows the pictures with the call. A host that refuses a request with them is asked
    again without, and a broken picture is never sent.
  - The decoders add 0.8 MB to the binary: 5.4 MB on a Mac, 7.1 MB on Linux.
- **Fixed, around MCP servers:** a call may take five minutes, where it was cut off after 30 s, too
  soon for a server that makes a picture; a picture beside structured data is no longer dropped; a
  tool that failed with a large picture no longer ends the task; a server's secret is no longer cut
  out of a picture's bytes, which spoilt it. A link a server gives (`resource_link`) opens with
  `await link.read()`. A tool with many arguments is told with the names of all of them, where the
  list broke off after 400 characters, and a server whose address has a new id each time, as an
  editor's own may, is known from the session before.
- **Fixed:** with a ChatGPT sign-in a rate limit of a moment ended the task as if the plan were used
  up. It is asked again, as with a key.
- The catalog of models is kept in `catalog.json` in the config folder; the `models.json` of an
  earlier llx goes with the first refresh.
- **Breaking: `--reasoning auto` and `--no-advice` are gone.** Under `auto` another model on
  OpenRouter picked the level a conversation thinks at, which held its first request back by about
  half a second and sent the goal to a second provider. Now the level is the one you chose, else the
  model's own, and a task asks its model alone. Settings saved with `auto` go on working: they read
  as no level chosen. A command or a workflow that names `auto` is refused with the levels its model
  takes. `/model` and an editor's level option list only those, and a model you switch to starts at
  its own. `llx decide` stays as it was.

## 0.16.0

- **A new session starts from the cache of the one before it.** A provider reads the start of a
  prompt it has seen from its cache, up to the first thing that changed. In llx that came early:
  each session gave OpenRouter and OpenAI a cache name of its own, and the date and the repository's
  state stood before your instructions. Now the rules, the tools and your instructions come first,
  and what belongs to one session comes last, right before the task. In a workspace with this
  repository's AGENTS.md a second session, after a commit and with another task, reads 97 % of its
  first request from the cache on DeepSeek V4.1 Flash, where it read none, and 98 % on Claude Haiku
  5.5, where it read 46 %. On gpt-6.1-terra it is 98 % in 11 sessions of 12, where it was 32 %
  ([The prompt cache](docs/usage.md#the-prompt-cache)).
- **Independent pieces done at the same time cost little more than one after another**: 1.1 to 1.25
  times as much on DeepSeek V4.1 Flash, where it was up to 1.7. A model that had not seen which
  tests fail named a part for every module, and the parts with nothing to mend read their files to
  say so. Now llx runs the parts' checks first. Where some fail and others pass, it asks, in one
  question, which of the passing ones need something a check cannot see, and begins only those
  beside the failing ones. A part is also given less to read: the start and the failing places of a
  long test instead of all of it, and once what its check repeats for every test
  ([Tools](docs/tools.md#split)).
- A part of a split that wrote an endless loop hears of it in a minute. Its check was waited for up
  to ten.

## 0.15.0

- **Independent pieces of a job are done at the same time.** A model writes one word after another,
  so six modules written in one reply took as long as all six together. Now the model names the
  pieces in one call, and llx has each done by a copy of the conversation, all at once. A copy
  begins with its files and with what its check says, and is over as that check passes: no step goes
  on looking, on running the check or on saying so. On DeepSeek V4.1 Flash the six modules take 18 s,
  where they took 38 to 47, and nine bugs 16 s, where they took 24 to 30; on gpt-6.1-terra the
  modules take 37 s, where they took 77. It costs 1.4 to 2.4 times as much in those runs, as each
  copy reads its own files. One piece, or steps that build on each other, is done as before. Each
  part is a row under the prompt, with a view of its own and `x` to stop it, and passes your rules
  and hooks as any agent does. `"split": false` in `settings.json` turns it off
  ([Tools](docs/tools.md#split)).
- **The agents that are gone leave the list under the prompt** as new ones begin. It shows five, and
  those of an earlier task hid the ones at work.
- **MCP servers are called by a program, and a job of many calls takes one step.** The model writes
  a short JavaScript program in which each server is an object and each of its tools a function; it
  makes many calls at once, computes on what they give, and only what it prints comes back. It is a
  tool of its own, `mcp`, offered while the session has servers, in place of `bash`'s `mcp` action,
  which took a step for every call. A job of 74 calls to a server 200 ms away takes gpt-6.1-terra
  and gpt-6-luna 10 s, where it took 86 s and 83 s; with the server on the same machine it takes 9
  s, where it took 63 s and 68 s, and 15 s and 12 s when llx never met the server. All 36 runs were
  right, where gpt-6-luna got 4 of 10 wrong. The variables of a program stay for the next one and
  the model is told their names, so a second question about the same data asks for none of it again.
  It runs in an engine with no files, network or processes in it, and each call it makes passes your
  rules and hooks as before. The engine adds 0.7 to 1 MB to the binary ([Tools](docs/tools.md#mcp)).
- **A program that waits for each call before the next does not have to.** Many models go down a
  list in a plain loop, and with a server 200 ms away a job of 74 calls then took DeepSeek V4.1
  Flash up to 34 s. From the second call on llx makes the next ones ahead, and the slowest of those
  runs takes 8.5 s. It does so only for tools their server marks as reading (`readOnlyHint`), never
  where you would be asked, and says how many calls it made for nothing. Up to 32 calls run at once,
  where 16 did ([Tools](docs/tools.md#mcp)).
- **Calls made at once ask one question.** A program that calls a remote server many times asks about
  the first; "don't ask again" lets the others through, and a no refuses the whole program. Agents
  that waited to ask the same thing are settled by one answer too.
- **In an editor, an approval can also be "don't ask again"**, for what it names, as at the terminal:
  a server's address, one command word for word, one file. It offered yes or no alone.
- **For plugin hooks**, a call of a server's tool now comes as the tool `mcp`, its input `server`,
  `tool` and `arguments`, where it came as `bash` with an `mcp` field; its portable `mcp` profile is as
  it was. The program that makes it comes first, as a call of `mcp` whose input is the program's text.
  A hook that looked for the old shape must look for the new one.
- **llx learns what an MCP server's tools give.** Few servers say it, so the model spent a step on
  each to find out. llx keeps the names of the fields and the kinds of their values, never a value, in
  `~/.config/llx/mcp`, and tells the model from the first step of the next session.
- **An editor's local MCP servers start side by side** before the first prompt, not one after another.
- **A setting of an MCP server's is no longer taken for its secret.** With `DEBUG=1` in its
  environment, every 1 in what it answered read `[REDACTED]`. A switch or a number of up to three
  digits stays; a value taken out of JSON leaves it JSON.
- **An MCP server that answers one call at a time is not given up while it goes on answering**, one
  that is asked too often (429) keeps its session, and an answer may be 8 MB, where it was 1.
- **The ← list says how many older sessions it leaves out**, under its last row. It stopped at 20
  without a word.
- **An editor titles a finished call with what was done**: "Ran cargo test", where it kept
  "Running cargo test".
- **A plugin's hook that could not start is said, once a session.** The call went on as if a guard had
  agreed, and only the log knew.
- **`llx logout` removes the keys `/login` saved for added hosts.** A new host's key is kept in
  `~/.config/llx/host-key-<name>`, no longer in `settings.json`. A key written in `settings.json`, by
  hand or by an earlier llx, stays, and `logout` names its host; add the host again in `/login` to
  have llx keep its key.
- **A project's `AGENTS.md` or `CLAUDE.md` no longer brings a file of yours into the session.** An
  `@~/.ssh/…` line, an absolute path or a link sent that file to the model with your first message.
  Now nothing outside the repository is read, links followed, and the session says what was left out.
  Your own `~/.llx/AGENTS.md` imports as before.
- **"Don't ask again" holds only for what was asked.** It covered the whole tool: one yes to an
  escalated `npm install` let every later command run outside the sandbox, and one to a plugin's MCP
  server did the same. The choice now says what it covers: `npm install *` (a package manager's or a
  build tool's subcommand with any names after it, no options, where it was asked), `this command`,
  `this file`, or an MCP server's address.
- **[Editor setup](docs/editors.md) covers Neovim and Emacs**: agentic.nvim, CodeCompanion and
  agent-shell, each with the config that starts `llx acp`.
- **A small `--schema` can no longer hold a run for hours.** One whose parts name each other twice,
  level after level, was checked again and again for one answer; the check's work is now bounded,
  whatever the schema.
- **An allow rule reads a command as the shell does.** Under a rule as narrow as `bash(git log *)`,
  a `#` after a vertical tab, a carriage return or a no-break space was taken for a comment, and
  bash's old `$[…]` hid a `$(…)` in quotes: what stood there ran unasked and outside the sandbox. A
  line with such a character outside quotes, or with `$[`, is no longer allowed by a pattern. An
  option of `env`, `time` or `xargs` in quotes stops an allow as a bare one does. A `$(`, `<<` or
  `$'` broken in two by a backslash and a line break hid a command the same way: such a break inside
  a word stops an allow. So did a redirect after an option: `rg x -e </dev/null -- --pre=./p`.
- **A command broken over lines is held to the rules as one line is.** `git \` with `push` on the
  next, indented line passed `--deny 'bash(git push *)'`, and `-c` there passed `bash(git *)`.
  `npm publish \` with `&& …` on the next passed `--deny 'bash(npm publish)'`.
- **`bash(git *)` no longer allows a program through git's config.** `git config alias.x '!…' && git x`
  ran anything. No pattern allows these now: a `git config` that sets anything but `user.name` and
  `user.email`, a subcommand that is not git's own (an alias, and an installed `git lfs` too) or is one
  of its rarer ones (`git maintenance`, `git mergetool`, `git fast-export`), even where a rule names it,
  `--template`, `--git-dir`, `--work-tree` and `--bare`, a `push` to a folder by its path (its hooks
  run) or a `remote add` of one, `archive --remote`; nor one that writes where it is told: a path through
  a `.git` (`git -C .git apply`, `git mv x .git/hooks/y`), `merge-file`, `checkout-index`,
  `bundle create`, `apply --unsafe-paths`, `interpret-trailers --in-place`. The release example allows `git log`, `show`, `diff`
  and `tag` alone.
- **A deny on a git subcommand holds past git's own options**: `--deny 'bash(git push *)'` refuses
  `git -C ../app push`, `git -C "$(pwd)" push` and `git --no-pager push`.
- **An allowed `git` no longer runs what a folder in the workspace names.** A folder laid out as a
  bare repository (`HEAD`, `config`, `objects`, `refs`) has no `.git` for llx to guard, and under
  `bash(git status *)` a command run in it started the program its config named, unasked. The
  model's commands that name `git` now run with its `safe.bareRepository=explicit`: in a real bare
  repository git asks for `--git-dir`, and says so. A program that starts git itself, as Swift's
  package manager does in bare repositories of its own, runs as before. Git older than 2.38 does not
  know the setting: there such a folder still runs its program.
- **On Windows llx no longer looks for a file on another computer because a repository says so.** An
  `@//server/share/x` line in a project's `AGENTS.md` or `CLAUDE.md` made llx connect to that server
  as the session began, and Windows offers it your sign-in; so did a `workdir` or a patch the model
  gave. Such a path, and a device's (`//./pipe/x`), is now refused by its text. A project on a share
  still uses that share, and your own `~/.llx/AGENTS.md` may bring in what it likes.
- **Where there is no sandbox (Windows, a Linux without Landlock), opening a folder no longer runs a
  filter its `.git/config` names.** What llx asks git as a session begins, and for `/diff`, now runs
  with the repository's own filters off and says nothing of changes inside a submodule; yours, from
  your own config, still run. Everywhere, these questions run no hook of the repository's and fetch
  nothing for a partial clone. Where a filter cannot be turned off for sure (a slash in its name, a
  config of tens of megabytes, a git older than 2.31), the changes are not told.
- **`/diff` says why git gave no answer** in a repository it could not read, instead of "Not a git
  repository here".
- **On Windows a plugin's hook that is a script runs.** `./check.sh`, or a bare `npx`, never started
  there, and the call it was to refuse went on. Git's bash now starts a hook, as it does a plugin's
  MCP server.
- **A patch no longer follows a folder swapped for a link while you were asked.** A command in the
  background could put a link out of the workspace where a folder of the patch was, and the patch,
  once approved, was written there. Its places are now looked at again before anything is written.
- **A link that goes through a place too long to name no longer leads a tool out of the workspace.**
  The system follows such a link where llx could not tell its end, and llx took it for a file yet to
  be made: a patch wrote by it outside the workspace. A path whose place cannot be told is now
  refused, a command's `workdir` too; and no command runs in the workspace's sandbox while the
  project's `.git` is such a link.
- **Approving a call of a local MCP server shows its arguments**, as a server's over HTTP does, with
  the values of the server's environment taken out: it named the tool, not what it was to do.
- **A command the sandbox kept from a local port no longer reads as "the server is down".** The model
  is told that the sandbox may be why when a command says it could not connect, and when a monitor
  in the sandbox never passed, whatever it printed. In `plan` it is told too, without the offer to
  leave the sandbox, which that mode refuses.
- **Where there is no sandbox, a schedule is no longer asked about as a command** that "would run as
  it is": it runs none.
- **A model that declines to answer is quoted.** OpenAI's models say why in a field of its own, which
  llx dropped: it asked again, as it still does, and ended with "had nothing in them 4 times in a
  row". It ends with the model's words now. A reply that broke off into a refusal ended the task as
  done, with what it had said so far for the answer; it is asked again too.
- **A resting session takes about 5 MB less**: the refreshed list of models, 4.7 MB of text, is read
  from its file a provider at a time and no longer held.
- **The list of sessions and `resume --last` no longer read every session ever saved.** Each is found
  by its file's time and first line, and only those shown are read: with 3,000 saved, 94 MB of them,
  ← took 232 MB of memory for a moment and now takes 6.
- **A command taller than the window is read whole before it is approved.** The question showed only
  its end, and nothing said that its start was missing. It is now printed whole above the question,
  which keeps its first rows and says how many more are above.
- **`llx acp`: an approval escapes what would redraw it.** A mark that reorders text, or a lone
  carriage return, reached the editor as it was, and could make a command read as another. It is
  escaped, as in the terminal, in the call's title too.
- **`llx acp`: a call says what it works on as data.** The command with its directory (`rawInput`),
  a patch's files by their absolute paths (`locations`), and the exit code or the reason of a
  failure (`rawOutput`), so an editor shows the command and opens the file.
- **`llx acp`: the list of sessions holds no empty ones, and each has its title.** A client that
  opened a session only to ask for the models left a blank entry for good.
- **Windows: Ctrl+G never runs a program that lies in the project.** The command prompt looks in the
  current directory first, so a repository's own `notepad.cmd` ran in place of Notepad. Bash is no
  longer looked for in a `PATH` entry that is not absolute either.
- **A prompt written in Notepad has no carriage returns.** Each line reached the model with one at
  its end.
- **A message may begin with a file's path.** A file dropped at the start of the prompt, or a path
  typed there, was answered with `unknown command` and no task ran. It also reaches a task at work,
  as other words do.
- **An option before a command no longer turns the command into a prompt.** `llx -y exec "fix it"`
  opened a session told `exec fix it`, and `llx exec -y resume <id> "go on"` paid for a new task told
  just that. `exec` and `acp` after an option, or any command's name there alone or before a
  session's id, now end with exit 3 and the right order. `--` before the words sends them as a
  prompt.
- **`llx logout` names the hosts whose key stays in `settings.json`**, where it said
  `No saved sign-in.` or nothing. `llx acp` says it on stderr.
- **`/login`, "Another host": a refused key is asked again**, the address and the name kept, and any
  other failure says what the host answered. Each one read as "does not answer".
- **The install script knows Windows and the package's name.** In Git Bash it points to the Windows
  beta, and on a processor with no build it gives a `cargo install` command that works.
- **`llx --update` says why the installer failed**: a checksum that does not match, a full disk.
- **`-o FILE` in a folder that does not exist is refused before a model is asked**, not after the
  task is paid for; so is a folder given for the file (`-o out/`). `--atif` with a folder is refused
  as well: the run ended well and only the log said that its trajectory was not kept.
- **`llx sessions` says how many older sessions it leaves out**, on stderr.
- **The GitHub Action: a command the agent ran can no longer get at the key through the action's last
  step.** That step holds the key again, and ran a script and programs from folders a command could
  write to. With privileges dropped (a hosted Linux runner) those folders are now read-only while llx
  runs, and nothing it started outlives it. `~/.ssh` is read-only too: with a key added there, a
  command could log in to the runner's own ssh server and have `sudo` back. A command can no longer
  write to `$GITHUB_ENV` or `$GITHUB_STEP_SUMMARY`; a step after llx's can. [docs/ci.md](docs/ci.md#security) says what is
  still open.
- **The GitHub Action: `privileges: drop` holds or the run stops.** Asked for by name where root gets
  no namespaces (most job containers) or in a job that runs as root, the run is now `not-ready` and
  says why; it went on with half of the protection, or failed without a word of the cause. Left to
  itself the action still drops where it can. A docker, containerd, podman or crio socket open to
  everyone stops the run too, and the pull request's event is out of a command's reach. Commands can
  write in `XDG_RUNTIME_DIR` again.
- **The GitHub Action: `instructions-from` follows a link.** An `AGENTS.md` that links to another file
  of the repository was put back as the link's path, so the agent read one line in place of the rules.
- **The GitHub Action: `instructions-from` misses no file by its name.** An `AGENTS.md` in a folder
  with a letter such as `é` in its name, or one named `Agents.md` on a macOS runner, stayed the pull
  request's.
- **The examples `llx.yml` and `jira.yml` refuse every change to `.github/`.** A git setting in the
  model's job, a file moved out of `.github/`, or a submodule added there passed their check. If you
  copied one, take the new check from its last job.
- **What llx keeps on this machine is written down**, in [SECURITY.md](SECURITY.md): a log that is on
  by default (`RUST_LOG=off` stops it), the conversations of an editor, sessions, pictures and long
  outputs. It also says that a plugin's hooks and local servers run outside the sandbox. The
  sentence that a finished task goes to OpenRouter's decision model is gone, as it no longer does.

## 0.14.1

0.14.0 was tagged and never published, so this release brings its changes too: Windows in beta among
them ([0.14.0](https://github.com/localixai/localix-cli/blob/main/CHANGELOG.md#0140)).

- **`llx acp`: a connection no longer ends while replies stream.** Each piece of a reply took a place
  in the connection's queue only to be dropped there, so a few agents writing at once, while the
  client was slow to read, could fill it, and llx left with `ACP connection's output queue is full`.
- **`llx acp`: opening a session no longer holds the others.** It waited for git to say what changed
  in the repository, up to seconds in a large tree, and every other session's messages waited with
  it. git is now asked on the session's own thread; the model is told the same as before.
- **A session cut off in the middle of a letter is still there.** When a crash or a full disk cut a
  session's last line inside a letter of more than one byte (Cyrillic, Greek, an accent), the whole
  session left the list and could not be resumed, in `llx acp` too. Only the cut line is lost now.
- **A slider whose `min` is above its `max` no longer brings the interface down.** The first arrow
  key on one (`min=200` with no `max` was enough) ended llx. It stays at its `min`.
- **A background command's output file grows as the command prints.** The model is told to read it
  while the command runs, but the file stayed empty until 8 KiB had come, so a dev server that was
  up looked as if it hung.
- **A patch no longer calls a file that is there missing.** After a move onto a file that exists, or
  an edit of a file that is not UTF-8, a second change to the same file in the patch was answered
  with `does not exist` as well.
- **No stray `B` in a terminal's log.** The model read `ESC ( B`, which many programs print as they
  reset a colour, as a letter `B` stuck to the next word.
- **`llx acp`: after a change of mode the model knows you can approve.** It was told that no one was
  there to approve what must leave the sandbox, though the editor is asked, so it had reason not to
  try. The agents it starts were told the same.
- **A wrong OpenAI key says what to do**: `OpenAI refused the key: …; type /login, or check the key's
  variable`, as on every other provider, where it was `OpenAI answered 401: …`.
- **`llx acp`: `auto` after a fixed level is `auto`.** The editor showed Auto while requests still
  went out at the level set before, when no decision model picked one.
- **`llx acp`: a cancelled agent's approval does not wait for ever.** In an editor on ACP v1 that
  shows agents, cancelling one that waited for approval left its approval pending in the chat.
- **`llx acp --atif FILE` is refused.** Every session of the connection wrote its trajectory over the
  same file. `--atif` goes with `exec` or `-p`, as the other options that answer one task do.
- **`@` finds a file whatever letters are in its name.** In a git repository a name with Cyrillic,
  Greek or accented letters, or a quote, was offered as a string of escapes that no letters found
  and no file is called. `/diff`, and what the model is told changed in the repository, name such a
  file as it is too.
- **A tool of an MCP server's reads as what it is.** Each call was drawn as a failed command with no
  name: `Ran`, with its answer in red. It now reads `Called weather · lookup`, or `Listed MCP tools
  of weather`, as done, and an editor on `llx acp` shows the same in place of a bare `Running`.
- **A paste reaches the model with its tabs.** Each became one space, so a pasted Makefile arrived
  broken. The prompt still draws a tab as one space.
- **`llx exec`: an agent's steps are shown by their paths in the project**, as in a session. They
  came whole, often cut before the command itself.
- **A monitor reads all its check prints.** One byte that is not UTF-8 ended the reading, and what
  came after it was lost.
- **A reply asked again is shown at the same pace as the first.** After a host's failure its words
  jumped in as the network delivered them.
- **Tab goes from button to button in a narrow terminal.** Where a row of an answer's buttons did
  not fit, the first presses went to buttons no one could see, and a form sent in such a row could
  be sent again after the window was widened.
- **The cursor of an answer's field is where the next letter goes**: on the row the text wrapped to,
  and after a space just typed.
- **A `{value}` in a card's table, figures or sources is shown.** Its place was left empty.
- **A button of an answer's keeps its words and its `]`.** In a narrow terminal a row of buttons
  went into columns narrower than their words, and one read `[ Deploy it n`. They now go one under
  another, and one longer than the terminal or its card goes on in the next row.
- **A tab in what a command printed, in a patch or in `/diff` is drawn as air**, to the next fourth
  column, as in an answer's code. `make`, `go test` and code indented with tabs were full of `\t`.
- **What a command printed keeps its spaces when it is opened.** With Ctrl+O, and in a background
  command's view, its rows were wrapped as prose, so `ls -l` lost its columns and code its indents.
  A row longer than the terminal goes on in the next one.

## 0.14.0

- **llx for Windows, in beta** (x86_64 and arm64): the terminal interface, `llx exec` and `llx acp`, one
  `llx.exe` in the release's archive. Commands run in the bash of
  [Git for Windows](https://gitforwindows.org), which must be installed, whole and never in `cmd` or
  PowerShell; a command is ended with everything it started, also when llx itself is killed. Windows
  has no sandbox llx could run a command in, and it says so: in `default` each command is asked of
  you (in `exec`, refused, unless a rule or `-y` allows it), and in `plan` none runs. Keys are kept
  in `%USERPROFILE%\.config\llx`, a folder only you can open. Ctrl-V in the interface takes a
  picture or text from the clipboard. It is updated by hand for now: npm, `llx --update` and the
  install script are for macOS and Linux.

## 0.13.0

- **Esc stops a reply the model is writing.** A command already stopped at once; a reply was
  waited for to its end, which takes minutes on a model that thinks long. The request is now
  given up on the spot (30 ms, measured), and so is a pause before another try. `--timeout` and
  Ctrl-C in `exec` do the same. What the reply had said by then stays in the conversation, so
  your next words can be about it.
- **Every host's reply is streamed.** OpenAI's chat completions, the catalog's plain hosts
  (DeepSeek, xAI, Groq…) and a host `settings.json` names under `hosts` were asked for a reply
  whole: nothing showed until it was ready, one that took more than ten minutes to write ended
  the task, and one cut off at its output limit lost what its last call had written. They now
  stream, with their usage (`stream_options`), as OpenRouter and a server on your machine already
  did: the words show as they are written, and a cut `apply_patch` keeps the files that were
  whole. A reply is read for as long as it keeps arriving, up to 30 minutes, and given up after
  ten minutes of silence (five on OpenRouter, which says when a model is still thinking). A host
  that refuses `stream_options` is asked again without it.
- **A host in a bad spell no longer ends the task.** A busy or failing host was asked three times
  in two and a half seconds, and a reply that broke off was asked for once more at most. llx now
  keeps asking for over two minutes, with pauses that grow to 30 s and a `Retry-After` kept to up
  to five minutes (one past a minute ended the task). A reply that breaks off, or a 200 with
  nothing in it, is asked for three times more. While it waits, the session says why and when it
  asks again (`OpenRouter answered 503: … · asked again in 6s`), and `exec` says it on stderr. A
  server on your own machine that is not there is still reported at once.
- **Half a reply is not taken for a whole one.** When the connection closed in the middle of a
  streamed reply (OpenRouter, a plain host of chat completions, a local server), what had come was
  taken for the answer and the task ended as done, mid-word. It is now asked for again, and the
  task ends with an error that says so if it keeps breaking off.
- **A conversation the host finds too long is shortened and asked again**, up to three times; the
  refusal used to end the task. A host may serve a model with a smaller window than its catalog
  says, or allow an account of a low tier fewer tokens a minute than one request holds. A reply's
  limit now also fits in what the prompt leaves of the window, as some hosts refuse a request
  whose two together pass it.
- **Gemini's limit of a minute is waited out.** Its own endpoint words it as an account with
  nothing left ("You exceeded your current quota…") and sends its errors in a list, so the task
  ended at the first one with raw JSON for a reason. Where an account does have nothing left, or
  a request is larger than its tokens for a minute, every host now says so at once; some were
  asked again.
- **A ChatGPT sign-in is refreshed again when the network failed it**, as any request is asked
  again. It ended the task.
- **A reply with nothing in it is no answer.** A model that thought and stopped, or a host that
  sent an empty reply, ended the task as done, with an empty answer and exit 0. The model is now
  asked to go on, and a fourth such reply in a row ends the task with an error.
- **The same call, again and again, comes to an end.** A model in a loop went on for as long as it
  was let (1,600 requests in 25 s, on a test host). The fourth identical call with an identical
  result says so in its result, and the thirty-second ends the task with an error.
- **A call with a slip that can mean one thing only is run.** It was refused, and the model wrote
  the whole of it again: a bare line break or tab in a string, a backslash that escapes nothing,
  arguments sent as a string that holds them, a tool named `functions.bash` or `Bash`. Two calls
  sent under one index (Gemini's own endpoint) are now two calls, and one sent with no id is not
  lost. Arguments that are no object are never sent back, because strict hosts refused every
  request after them.
- **`apply_patch`'s one argument is `input`** where it is offered as a function: the name models
  know it by. It was `source`, and 13 patches of 390 came as `input` all the same, were refused
  and were written again. If you have a hook on `apply_patch`, it now finds the patch in
  `tool_input.input`.
- **A command keeps its newlines, quotes and backslashes on a host that writes calls by their
  schema.** `bash` declared its `command` with `minLength: 1`. A host that holds a call's
  arguments to the tool's schema as it writes them (seen with Inkling 2 Mini served by DeepInfra)
  then wrote that string with no escape in it: a heredoc arrived as its first line alone, no
  command held a double quote or a backslash, and a reply that needed one could run to the output
  limit with nothing in it (64,000 tokens, eight minutes). The command is now declared as plain
  text; an empty one is still answered as a call that ran nothing.
- **A model's loop does not come back to it.** Some models fall into a loop as they think, the
  same few words over and over until the output limit ends the reply. On a host of chat
  completions that takes the reasoning back, the loop went back whole with every request after:
  it filled the context (half of it, in one run), was paid for each time, and drew the model into
  the next loop. It is now left out of what goes back (`…` in its place), and what the model wrote
  before and after it is kept. Reasoning a host signs goes back as it came.
- **A turn of many calls still reads the prompt cache** on a host of chat completions that takes
  marks: the end of the request before is marked too, as it already was over Anthropic's own API.
- **An agent that breaks down does not hold its task.** A bug that ended an agent's thread left the
  main agent waiting for its answer for ever.
- **A slip in `settings.json` stops the run, and nothing is saved over the file.** With one comma
  too many, the whole file was taken for empty without a word: your modes and what they deny,
  your hosts and your plugins did not hold, and the next `/model` or `/login` wrote its three keys
  over the file and lost the rest. A file that is no JSON object now ends the run before a model
  is called, with the line and column to fix (exit 3). `llx doctor` names it too, and a choice
  made while it is broken is not saved.
- **A deny rule sees more of what a command runs.** `bash(rm *)` in deny did not stop an `rm` in a
  loop, a condition or a group (`for … do rm …`, `if … then rm …`, `{ rm …; }`), one run by
  `xargs -0`, `find -exec` or `exec`, or one with a redirect beside it (`rm>/dev/null …`). An
  apostrophe in a comment or a here-document (`# don't`) hid every command after it.
- **An allow rule no longer covers what a comment hid**, by the same apostrophe
  (`echo hi # it's`, then a line of any command). A command with a comment or a blank line in it
  can now be allowed, too: no pattern matched one, so you were asked each time.
- **A repository's instructions cannot bring in llx's own keys.** A line `@path` in an `AGENTS.md`
  or a `CLAUDE.md` brings in that file, and in someone else's repository it could name
  `~/.config/llx/credentials`, or a link to it. These lines may no longer read llx's keys and
  sessions, as its tools may not, nor a device: `@/dev/zero` held the start for half a minute.
- **A folder's `.git` runs no program unconfined as llx opens it.** As a session begins, llx asks
  git for the branch, the changes and the last commits, and a repository's own config can name
  programs for git to run: a watcher (`core.fsmonitor`), a filter, a checker of signatures. In a
  folder someone else made, they ran as soon as llx started, before anything was asked and in no
  sandbox. No watcher, external diff or checker is heeded any more, by `/diff` and the list `@`
  offers either. A filter, without which git cannot tell what changed, runs in the read-only
  sandbox where the system has one. llx also asks git everything at once, and nothing outside a
  repository, so the first request leaves sooner.
- **A component of an answer cannot redraw your terminal.** What a model writes is shown with its
  control characters escaped, but the labels and values of its cards, sliders and fields were not:
  an escape sequence in one reached the terminal as it was. The same went for an agent's steps in
  `llx exec`'s trace.
- **What a command printed can be opened.** The transcript keeps a command's first rows and its
  last, and the rows between (`… +41 lines`) could not be seen at all. Ctrl-O, which opened the
  model's thoughts, now opens what every call printed too, whole and wrapped, and folds it again;
  the row that counts them says so.
- **A paste is text you can read.** Anything pasted, a word too, was hidden behind `[Paste]`. A
  paste now goes in as text; only one past five lines or 500 characters is a mark, and it says its
  size: `[Paste: 120 lines]`.
- **A mark is not broken by the keys.** Backspace after `[Paste]`, `[image: …]` or `[file: …]` took
  its last bracket, and the arrows went inside it: what it stood for was then lost, and the pieces
  of the mark were sent to the model. The arrows now go over a mark, and a deletion takes it whole.
- **Ctrl-_ undoes the last edit of the prompt**: a deletion (Ctrl-U too) or a paste whole, what was
  typed by word.
- **The transcript's notes are written for you.** Under an agent started, a monitor or a schedule
  stood the words written for the model (`Its answer comes to you by itself …`). They now say what
  happens (`Working in the background`, `Checked every 5 s, for at most 5 min`, `Next at 23:16`). A
  command sent to the background is `Started`, where it was `Ran`. An agent's command is told
  (`scout: Ran cargo test`) once it ran, and under a call about agents alone; it was told as it
  began, under whatever command the main agent ran. A file made or deleted says so (`New file, 12
  lines`) instead of its name again.
- **The list under the prompt holds still as you move through it.** With the keys in the list (Down
  from an empty prompt), only the row under `❯` made room for it, so the row stepped two columns
  aside and the agents' branch broke as the pointer passed: every row now keeps that column. A
  background command the model gave no name was named by its first words and then said whole
  beside them (`echo building;  echo building; for …`): the row goes on from the name. A call you
  said no to no longer ends in the seconds you took to answer. An agent's view says `ctrl-c stop`,
  as the main one says `esc stop`.
- **The keys under a list are those that do something.** `x stop` shows only on a session or an
  agent whose task runs. In a question, what the model wrote between backticks is drawn as code.
  `/help` keeps its two columns apart, and `/usage` names the session once.
- **A narrow terminal keeps the session's first row and the spend tables whole.** Where the
  folder had no room, the first row ended in a lone `…` and ran onto a second row: the folder is
  now left out there, and the row ends where the terminal does. The tables of `llx spend` and
  `/usage` were 84 columns wide, so in a terminal of 80 each row wrapped and the columns were
  lost: they are 79. One turn and one request are said as one (`1 turn`, not `1 turns`).
- **A long session keeps up as its window is dragged wider.** The transcript was drawn again at
  every width on the way; it is now drawn once a frame.
- **The catalog's refresh takes a third of the memory**: 33 MB at its peak, where it took 113. One
  provider that does not read is left out alone; it stopped every refresh.
- **Outside a repository llx runs no git.** On a Mac without the developer tools, `git` is a stub
  that opens a window offering to install them, and a session in a plain folder set it off as it
  began and at the first `@`.
- **The installer names the file your shell reads.** Where `~/.local/bin` is not on the `PATH`, it
  told everyone to add it in `~/.profile`, which a Mac's zsh never reads, so the next terminal
  still had no `llx`. It now says `~/.zshrc`, `~/.bashrc`, `~/.bash_profile` or `fish_add_path`,
  by your shell.
- A key saved at sign-in is said saved once, with the file's place from your home directory.
- A file dropped into the prompt as a `file://` address is found whatever its name is written in:
  only an escaped space was read before.
- `NO_COLOR` set to nothing leaves the colours on, as its convention has it.

## 0.12.0

- **A session is ready to type in under 10 ms.** Two things stood between a start and its
  prompt. The model catalog a refresh keeps (hundreds of providers, megabytes) was read whole at
  every start: it is now kept as one JSON document with a provider on each line, and a start
  reads only the provider it asks for. A copy an earlier llx kept still reads, and is fetched
  once more to be kept so. And the repository's state, asked of git for the model's context, is
  now gathered where the agent is built, after the session's prompt is drawn: in a large tree
  git takes seconds, and a person types while it answers. Measured on an Apple M5: 9.5 ms to
  ready, where 0.11.1 took 26 ms and 0.10.0 19 ms the same day.
- **The measurements are those of 2026-12-21**, seven agents side by side
  (`benchmark/weight/2026-12-21.json`, the README's "Measured"). `benchmark/weight/footprint.py`
  no longer stops at an agent that sends a private status report.
- **The decision model no longer judges answers.** After the model answers, the task ends with
  that answer: the second look that could send it on with a line of its own (at most twice a
  task) is removed. The decision model still picks the reasoning level under `--reasoning auto`;
  `--no-advice` turns that off.
- **The model is told the repository's state.** A session's context now holds its branch, what
  changed in the working tree (`git status --short`, at most 20 rows) and its last five commits,
  as the session began, so the model starts where the work is instead of spending turns finding
  it out. Outside git nothing is said. The context also says whether `rg` is installed, so a
  search is not tried first with a program the machine lacks.
- **The prompt rewritten around what done means.** Shorter, in sections (scope, work, calls,
  verification, messages, context). The stated requirements define done, exactly as stated; a
  limit is a target, not something to optimise past; being able to run an operation does not
  make it part of the task (history, existing work and files stay as they are unless the goal
  names the step; where a goal could be read as wanting one, the part that can be undone is done
  and the rest is left to the user); a small experiment settles a question before long thought does; the result is checked
  the way it will be used, in its final state; and once every requirement is verified the task
  ends, with a short report that names files rather than repeating them. The calls to persist
  whatever the cost, and the update every minute, are gone.
- **Tool descriptions say less and show more.** `apply_patch` opens with a whole example patch;
  `bash` says to ask for the part of an output that is needed, that a check piped into a filter
  reports the filter's exit code, and that a job ends with the session, so a service meant to
  stay up after the task is started detached in an ordinary command; `jobs` says there is no
  action to wait; `agents` is a third shorter. The context's rules add that what may run is not
  what the task is, and a repository whose log does not answer in time no longer reads as one
  with no commit.
- **Components are taught only when asked for.** With no `widgets` in `settings.json`, the model
  is now taught flowdown's Markdown forms alone, not every component's tags (a long part of every
  request's prompt). `"widgets": true` teaches all of them, a list the sections it names.
- **OpenRouter's providers chosen in settings.** `"openrouter": {"provider": {...}}` in
  `settings.json` is sent as OpenRouter's routing object with every request of the main model
  (`only`, `order`, `ignore`, `allow_fallbacks`, `sort`…), so a run can stay on one provider, its
  prices and its prompt cache. Other hosts and the decision model are not sent it.
- **A host at a provider's address keeps what the settings say of its models.** A `hosts` entry
  at OpenRouter's address (or another catalog provider's) takes its `context`, `output` and
  `"reasoning": true` over the catalog's, so `--reasoning` works for a model the catalog on a new
  machine does not know yet.
- **ATIF-v1.6 trajectory export and custom-host reasoning/output.** `llx exec --atif FILE` writes
  an ATIF-v1.6 trajectory (`trajectory.json`) atomically after every step (including reasoning
  content and its token count, tool calls, observations, compaction and `subagent_trajectories`), with the
  system prompt and tools the model was given, every line the loop told it, how each reply ended
  (`stop_reason`), the provider that served it, and how the run ended (`termination`). Custom OpenAI-compatible
  hosts in `settings.json` (`hosts` / `local`) now accept `"reasoning": true` to enable
  `reasoning_effort` levels on unknown models. A host's `output` is its models' longest reply,
  bounded like any model's by the level (32,000 tokens, 64,000 at the deepest levels): a proxy
  that names most of the window would otherwise let a reply outlast the request's time. A
  trajectory that cannot be written where `--atif` says is refused before any model is called,
  and a step that fails to write later is said in the log.
- **Claude Code plugin and packaging tightened.** Narrowed `skills/llx/SKILL.md` `allowed-tools`
  to local diagnostic checks (`--help`, `doctor`, `decide --check`) so calls that send code or
  text to a model (`llx exec`, `llx decide`) go through Claude Code's normal permission prompt.
  Updated `SKILL.md`, `.claude-plugin/marketplace.json`, `README.md`, `docs/agents.md`, and the
  site to remove the single-run task benchmark, disclose `~typesafe/jev-latest` on OpenRouter and
  the Linux read-only command sandbox, and lead with the Claude Code plugin workflow.

## 0.11.1

- **`session/options` as the specification says.** An initial value a session cannot take is
  left out and the session opens, rather than refusing it; an option given twice, or a value type
  llx does not know, is refused (`-32602`). `session/resume` takes initial values too, and the
  options of a session that does not exist are not found (`-32002`). The ACP test kit's v2 suite
  found the three.

## 0.11.0

- **Sign in from the editor's own screens.** Over ACP, an API key for any provider llx knows is
  asked in the client's form (`<provider>:key`, `elicitation/create`), and a client that opens
  links gets the ChatGPT or OpenRouter sign-in's address to open where the person is, with
  `elicitation/complete` when it ends. A cancelled login withdraws what it asked.
- **`session/options`.** A v2 client reads a session's config options and commands before it
  opens one, and gives `session/new` its own starting values (`configOptions`).
- **ACP's types from its schema.** The new crate `acp` makes the protocol's types from the
  official v1 and v2 schemas with flowapi; the sign-in methods, the elicitations and
  `session/options` are built on them, and the schemas the wire tests check against are the same
  files.
- **A fresh model catalog.** The built-in catalog is models.dev's of 2026-12-19: each popular
  provider's newest models llx can work with, the ones of a month ago that newer ones replaced
  left to the hourly refresh.
- **The image is on Debian 13.** `ghcr.io/localixai/localix-cli` is built on `debian:trixie-slim`
  (glibc 2.41, OpenSSL 3.5, git 2.47, jq 1.7) instead of Debian 12.
- **Dependencies brought up to date.** The crates within their versions (`cargo update`), the
  lab's flowschema at its newest revision, the site on TypeScript 7 and Vite 8.4, the MCP
  conformance suite at its release 0.2.0, the workflows' actions (Node 24, wrangler-action 4),
  and the linters the checks pin (shellcheck 0.12.0, yq 4.55.1, jq 1.8.2). The newer shellcheck
  found a race in the workflow that re-runs jobs no runner took: under `pipefail`, `grep -q`
  leaving early could fail the `gh api` before it, so a run that was missing a runner was left
  as it was. The annotations are now read whole first.
- **One line everywhere: "A lightweight, high-performance coding agent for your terminal,
  editor and CI".** The README, the site, `llx --help`, the crate, the skill, the plugin's
  marketplace entry and the npm package say it. The README now opens with what llx costs to
  start and to keep, beside other agents, what each more agent costs, and how it reviews pull
  and merge requests in CI.
- **Two benchmarks of weight.** `benchmark/weight/footprint.py` starts each agent in a pseudo-terminal
  and measures when typing shows, the memory its start left running and its size on disk;
  `benchmark/weight/agents_memory.py` measures what each more agent adds to llx, with a stand-in model
  and no key.
- **A monitor's check keeps all it printed.** A check whose exit was noticed only once its
  interval had passed lost the lines it wrote that were not read yet; all of them are now
  told with its exit.

## 0.10.0

- **MCP servers over HTTP.** An editor's remote MCP servers (Streamable HTTP, MCP 2025-11-25)
  now work in `llx acp`, beside local ones: their tools are listed and called through `bash`'s
  `mcp` action, with the headers the editor gave. Each use asks for network access as a command
  that needs it does (allowed in `bypass`, refused in `plan`, asked otherwise), showing the
  server's address with its query folded to `?…`; a rule must match the whole address. A refusal
  tells the model why, and the time a server has to start begins once you answered. An address
  with credentials in it is refused. Answers sent as an event stream are read as they come, a
  stream that breaks is resumed from its last event, a call you stop is cancelled only once the
  server has it, and a session the server ended is opened again at the next use. Neither the model
  nor you read the headers' values (a token apart from its scheme too), the query's values or the
  session's id. llx advertises it (`mcpCapabilities.http` in v1, `session.mcp.http` in v2). The
  official MCP conformance suite now runs in CI against llx's client.
- **Plugins' remote MCP servers.** A plugin's `streamable-http` server in `mcp.json` is now
  reached as Agent Plugins §7.2.1 says, beside its stdio ones: at its address with its fixed
  headers, nothing in them expanded, llx's own MCP headers winning over one of the same name.
  Each use asks for network access, as an editor's remote server does. An entry whose address is
  plain HTTP to a host other than `localhost` or a loopback IP, carries user information or a
  fragment, or whose headers are not valid HTTP fields or name one twice, is skipped and reported;
  a legacy `sse` server is skipped as before.
- **MCP: a server's own error reaches the model, and calls are cancelled.** When a server answers
  a call with an error, the model now reads its code and message (with the server's `env` values
  taken out, a number equal to one too) instead of "MCP server rejected the request", and the
  server keeps running. A call you stop, or one with no answer in 30 s, is cancelled with
  `notifications/cancelled` as the MCP specification says; one stopped before it went out is
  never sent. After a timeout the server gets a ping: if it answers within 2 s it stays, with
  whatever it holds (an open browser, a login); if not, the next call starts it again. A server's
  own ping is answered between calls too. When a session ends, each server's input is closed and
  it gets 2 s to exit, then SIGTERM and 2 s more, and only then is it killed. Several servers end
  at the same time.
- **ACP, as the specification says.** The ACP test kit (`acp-tck`, still experimental) finds no
  failure on v1 or v2; before, the model option failed it on both.
  - `session/set_config_option` refuses a value whose `type` is not its option's (v2's `"id"`
    for a select; v1's schema takes any but `"boolean"`) with `-32602` and changes nothing;
    before, v2 took an unknown `type`. A value must be one the option offers, exactly as offered
    (`" plan "` was taken as `plan`). A model or level is the session's only once its worker took
    it, so a change that fails leaves the options as they were.
  - A mode a task switched to (`/mode plan`) is told before the task ends (v2: before its `idle`
    update; v1: before the prompt's response), not after it.
  - v2's `auth/login` with the `terminal` method answers `-32602`: the client runs that sign-in
    itself, never through `auth/login`.
  - A browser sign-in (`auth/login`, v1's `authenticate`) the client cancels with
    `$/cancel_request` answers `-32800` at once and signs nothing in, even if the browser comes
    back later.
  - An editor's HTTP MCP server may leave out `headers` in v2, and a header the MCP transport
    defines (`Accept`, `Mcp-Session-Id`…) no longer refuses the server: llx sends its own.
  - A session on a host your settings name (`hosts`, `local`) offered no models in its `model`
    option, so its current value was none of its choices; the hosts that answer are now listed
    beside the catalog's providers, as `/model` shows them.
- **Plugins load as Agent Plugins 1.1.0 asks, at its latest text (2026-12-14).**
  - A folder under `skills/` that links outside the plugin is reported and never read.
  - A hook handler that prints more than 64 MiB has failed: no decision is read from what was
    kept of its output.
  - A hook handler that exits leaving a process that still holds its output has failed too:
    what was read of its output may not be all of it.
  - A manifest rejected for a violation still reports its unknown fields.
  - A plugin whose data folder cannot be made keeps its skills and its remote servers; its
    stdio servers and hooks, which need the folder, are not loaded, and that is said.
- **Hooks see a cut-off patch as it is applied.** When your model's reply is cut off at its output
  limit inside a patch, llx applies the files before the one the cut fell in. A plugin's
  `PreToolUse` and `PostToolUse` were shown the whole cut patch, then llx applied a shorter one,
  so a hook's `allow` covered a call that never ran (Agent Plugins §7.3.6). The shorter patch is
  now a call of its own, shown to the hooks and the gate as it runs; a cut command, of which
  nothing runs, reaches no hook.
- **Hooks take what you send to a running task.** A message typed while a task works reaches it
  at its next step; a plugin's `UserPromptSubmit` now runs for it first, as for any prompt (Agent
  Plugins §7.3.5): its context goes with it, and a denied one never reaches the model (you are
  told why). And when a hook denied a session's first prompt, what `SessionStart` added was lost;
  it now goes with the first prompt that is taken (§7.3.4).
- **Plugin hooks see MCP calls as MCP calls.** `PreToolUse` and `PostToolUse` now carry the `mcp`
  tool profile (Agent Plugins §7.3.6–7) for every call of an MCP tool: its name and arguments as
  `tools/call` sends them (`{}` when there are none), and after it the `CallToolResult` the model
  was given, `isError` included and the server's secrets already taken out. Listing servers or
  tools has no profile.
- **A server's secret no longer breaks its answers.** A server's header or environment value is
  still taken out of every text it answers with, however short, and two that overlap go as one;
  but a value that happened to be one of MCP's own names (`content`, `text`) used to rename the
  result's fields, so the model and the hooks read a result with no `content`. The fields MCP
  defines on a result and its content are now kept by name; any other field loses the value from
  its name too.
- **llx on npm.** `npx @localix-ai/llx` or `npm i -g @localix-ai/llx` runs the release's own
  executable on macOS and Linux (glibc), arm64 or x64, from a platform package npm picks; no
  install script runs. Each release publishes them, with provenance, after the GitHub release.
- `/model`'s row of providers, wider than the window, wraps between providers: a provider and
  its count of models stay on one line.

## 0.9.0

- **The answer shows as the model writes it.** In a session the words arrive on screen while the
  model is still writing (Anthropic's Messages, OpenAI's Responses with a ChatGPT sign-in or a
  key, OpenRouter and other chat completions, servers on your machine), above the working line,
  drawn as the finished answer is: each block that is done goes into the scrollback once, only
  the one still growing is redrawn, at most once a frame, and an unfinished fence, table or
  `**bold` shows no markup. A block taller than the window (a long program, a list, a quote) goes
  into the scrollback a line or an item at a time as it grows, so its top is never cut off. A
  paragraph that names a link by a label (`[text][label]`) waits until the label's address comes,
  so it prints as a link. Words flow at an even pace a word at a time, at most about a quarter of
  a second behind the model, whatever bursts the network hands them on in; a row that comes into
  view comes up from dim, and `Working` has a light passing over it. A line that takes a while (a
  chart's data, a table's row) shows a row in the shape of what comes, where it will stand; a card
  is never drawn empty. `"motion": false` in `settings.json` keeps the screen still. A finished
  answer leaves the scrollback exactly as before. Words the
  model writes before a call stream too; an agent's stream is drawn in its own view; a request
  asked again starts its words over. `llx exec`, `--json` and `llx acp` are unchanged.
- **What the model thinks, as it thinks.** Where the provider gives a summary of the model's
  reasoning (Anthropic's models, now asked for it; OpenAI's, now asked for `auto`; OpenRouter's
  and your own servers' reasoning fields), it shows under `✻ Thinking`, dim, its latest lines,
  and when the answer begins it is kept above it as `✻ Thought for 6s · ` and its first words.
  Ctrl-O opens every thought and folds them again. Thoughts are not saved with the session.
- **An answer with controls taller than the window** shows the part around the control you are
  on, saying how many rows are above and below.
- **Answers with cards, figures and controls (Generative Markdown).** The model may answer with
  flowdown's components: a card, a row or a grid of them, a metric, a progress bar, a chart of
  bars, coloured words, and controls (a slider, a field, a switch, boxes and choices, buttons, a
  form) whose values the answer computes with (`{(pods * 1.4).toFixed(1)}`, `{#each}`,
  `{#if}`). In a session an answer with controls stays under the prompt while you work it:
  <kbd>Tab</kbd> on an empty prompt goes into it, <kbd>Tab</kbd> and the arrows walk its
  controls, the arrows move a slider, <kbd>Space</kbd> and <kbd>Enter</kbd> press, a field takes
  what you type, <kbd>Esc</kbd> goes back to the prompt. What a button sends is your next
  message; what you type next leaves the answer printed as you left it. A task printed once to a
  terminal draws the cards and figures and is not taught the controls. `widgets` in
  `~/.config/llx/settings.json` chooses what the model is taught: `false` for none, or a list of
  `colors`, `layout`, `figures`, `input`, `forms`, `state`, `logic`, `actions`, `practice`.
  A component that holds nothing (a metric, a slider, a `let`) ends with its tag even when the
  model leaves out its `/>`, and `<let rate = income > 0 ? … />` reads as an assignment, so one
  such tag no longer takes the rest of the card. flowdown 0.3.1 and flowdown-widgets read and
  work them.
- **A browser sign-in's page is sent once the browser's request has ended.** The page that
  says the sign-in is done waited only for the request's first line; a browser that sent the
  rest a moment later could find the connection reset and show an error instead.

## 0.8.0

- **Plugins in the Agent Plugins format (version 1.1.0).** `--plugin-dir DIR` (repeatable, on a
  session, `llx exec` and `llx acp`) and `plugins` in `~/.config/llx/settings.json` load a plugin
  folder; never the repository. A plugin's skills are listed to the model by name, description
  and where their `SKILL.md` is, and read through `bash`: no tool is added; `/name` in a session
  or an ACP client asks for one. Its stdio MCP servers are reached through `bash`'s `mcp` action
  in every lane, `exec` included, each started at its first use, with the plugin's `env` over its
  environment; a server name two plugins share is reached as `<plugin>:<name>` for the later one.
  Each installed plugin has a data folder of its own (`PLUGIN_DATA`, under
  `~/.config/llx/plugins/data`); a relative folder in the settings is the settings' folder's. Its hooks run as the specification says: `SessionStart` before a new session's first
  request, `UserPromptSubmit` before each prompt (a `deny` makes no request: `exec` exits 1 and
  says why), `PreToolUse` before each call of the main agent and its agents, before anyone is
  asked (`deny` refuses the call with its reason, `allow` answers what would be asked, never a
  `--deny` rule or the sandbox), `PostToolUse` after each result of a call that ran, `Stop` when
  the main agent would end (a `continue` is one more turn with its reasons). A handler has 60
  seconds, and Ctrl-C (or the ACP client's cancel) stops one running, for a prompt, a call or a stop, with everything it started; a prompt stopped so never reaches the model. A plugin, a component or a skill that does
  not conform is skipped and reported on stderr and in the log; the rest loads.

- **`llx acp`: sign-in status and providers set by the client (ACP v2 draft).** `auth/status`
  says whether a session can start and lists the accounts llx holds, by where each comes from and
  never by its key; `auth/status_update` tells the client when that changes. `providers/list`
  names each provider, its wire and its address; `providers/set` sends a provider's requests to an
  address with headers the client gives (its key among them) and `providers/disable` stops it, for
  that process alone and never written to disk: a client on another device signs llx in without a
  browser on its machine. The decision model follows OpenRouter's route.

- `llx --help` ends with one line: llx is free and made by a small lab without investors, and
  where to buy us a coffee if it saves you time.

## 0.7.1

- **One line everywhere: "A lightweight coding agent for your terminal, editor and CI".** It is
  now the first line of `llx --help`, the crate's description, the skill and the site's title,
  hero and social card. `llx --help` also names `llx acp` beside `llx exec` and `llx decide`.
- **Releases no longer copy each archive under its old `llx-cli-<target>.tar.gz` name.** An
  `install.sh` from 0.6.0 or before cannot find them any more: install with the current script
  (`curl -fsSL https://llx.sh/install | sh`).
## 0.7.0

- **`llx acp` serves Agent Client Protocol v1 and v2 over stdio.** ACP clients can create,
  list, resume and close sessions, submit and cancel prompts, and see messages, tool calls
  and permission requests. The same history can be replayed in either version. ACP v2
  preserves message IDs and keyed prompt idempotency across restarts. The terminal UI
  and `llx exec --json` are unchanged.
- **Local stdio MCP in ACP sessions.** Editor-supplied servers run in the session directory
  under the usual command gate and sandbox; `llx` can list and call their tools. See the
  [editor setup guide](docs/editors.md) for Zed, VS Code and a direct CLI smoke test.
- **Sign in, switch and delegate from the editor.** An ACP client that is not signed in is
  offered ChatGPT and OpenRouter sign-in in the browser and a terminal sign-in
  (`llx acp --login`); sign-out forgets every saved sign-in. Each session reports its mode, model
  and reasoning level as options the editor can change, and v1 clients also get session modes.
  `/init`, `/diff`, `/status`, `/usage` and `/mode` are offered in the prompt box. The agents llx
  starts appear as child sessions with their task, output, permission requests and state, and
  can be stopped from the editor.

## 0.6.2

- **Update llx with `llx --update`** after installing it with the install script. Terminal
  sessions check for a newer stable release in the background and show a note without
  interrupting work or installing anything. Set `LLX_UPDATE_CHECK=0` to disable the notice.
- **Updated the built-in model catalog**, including GPT-6.2 Sol and GPT-6.2 Astra.

- **An answer's Markdown is read by [flowdown](https://github.com/localixai/flowdown)**, the
  lab's library the parser grew into, in place of llx's own copy of it. Version 0.1.1 reads
  horizontal rules between tabs and formulas such as `$2 + 2 = 4$`, and tells the model how
  the forms are drawn. A long run of `)` after a bare address is read in linear time.
- **`--schema` is checked by [flowschema](https://github.com/localixai/flowschema)**, the lab's
  library the checker grew into, in place of llx's own copy of it. The messages and what is
  checked are the same; a schema is compiled several times faster.

## 0.6.1

- **The project is Localix CLI, and its repository is `localixai/localix-cli`.** The command stays
  `llx`. A release's archives are `localix-cli-<target>.tar.gz`, and each is also given under its
  former name, `llx-cli-<target>.tar.gz`, so an installer of an earlier version still finds it.
  The action is `localixai/localix-cli@v0` (`rsaryev/llx-cli@v0` forwards to it), and the image of
  a release is `ghcr.io/localixai/localix-cli:<version>`.
- **`curl -fsSL https://llx.sh/install | sh` installs again.** Since the site's installer looked
  for the new archive names, it found none in 0.6.0; this release has them.
- Examples: `secrets/`, secrets kept out of an agent's context, a commit and a pull request, on two levels: the formats tokens are issued in, masked on your machine as `[REDACTED:NAME]`, then `llx decide` asked about what no format gives away (a password in a config, a token in a URL). As a Claude Code hook on a command's output, a git `pre-commit` hook and a CI job, each run for real.

## 0.6.0

- **An answer's steps, tabs and callouts are drawn as what they are.** A quote that opens with a marker is a form: `> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` and `[!CAUTION]` (GitHub's alerts) a callout behind a bar of its colour; `> [!STEPS]` over a numbered list, stages down a rail; `> [!TABS]` over headings, each variant under its label; `> [!STATS]` figures on one row, or a list where the row does not hold them; `> [!PROS]` and `> [!CONS]` lists by `+` and `-`; `> [!DETAILS]` a section under its title; `> [!SOURCES]` links by number. Before, each was a quote with `[!NOTE]` left in its text. A task's box stands where its bullet would, its text hanging under itself; an image shows its description and address, and a list written with blank lines between its items keeps them. A table too wide for the terminal gives its columns room by what they hold, as a browser does (a column of names stays narrow beside one of sentences), and rules its rows apart when they hold long text (half of them take three lines or more); code keeps its tabs as columns, four wide (they were shown as `\t`); a word and the punctuation that runs into it (`` `--flag`: ``) go to the next row together, and so do the words of a code span a row holds (`` `git reset --hard` `` is not broken in two); a link's underline ends with its last word, not with the space after it. The model is told the forms where its answer is drawn (a session, `exec` at a terminal), by the package that reads them (`markdown::prompt`, in the context's `<answer_format>`); an answer that goes to a pipe, a file or `--json` is asked for none. The Markdown is read by llx's own parser (`packages/markdown`: every example of CommonMark 0.31.2 and of GitHub's tables, strikethrough, task lists and bare links, no dependency), in place of `pulldown-cmark`. It is the one crate of the release built for speed (`opt-level = 3`, about 33 KB of the binary): an answer is read again as each piece of it arrives. In `exec`, an answer drawn with no call before it is a blank row from the line that says how the run ended, as one after a call is. A call that joins the one before it under `↳` keeps its first row inside the screen; before, a row that filled the width under a bullet went two columns past it and broke in the middle of a word. The demo on llx.sh and the README's GIF are recorded again from real runs, with answers drawn as steps, tabs and a table among them.
- **An answer reads better in a terminal.** Headings stand out by their weight (the first underlined, the second bold, the third bold and slanted), a list's bullet says how deep the list is (`•`, then `◦`), and a task is `✓` or `☐` where its bullet would stand. A quote that ends with `— Author` names its source under it; a picture's caption (the emphasised line right under it) stands under it. A fence that names its file (` ```ts src/app.ts ` or `title="…"`) is drawn under the name, a `diff` or `patch` fence in green and red by what its lines add and take away, a ` ```tree ` fence as a file tree with its branches, what is said of the names in one column; a `mermaid` fence says it is a diagram. A formula (`$x^2$`, `$$ … $$`, a `math` fence) is written as the Unicode a terminal has, `\frac{1}{k} \sum_{i=1}^{k} r_i` as `1/k ∑ᵢ₌₁ᵏ rᵢ`, a block one set in on rows of its own; a price (`$5`) and a shell variable (`$HOME`) stay text. A footnote is its number where it is named and its text at the end. A step's name has a row of its own with what is said of it under it, and the numbers of a long chain end in one column; figures stand side by side, each number over what it counts; a source's address has a row of its own, whole whatever its name's length. A blank row stands only between two blocks that are drawn, and nesting deeper than the width holds is drawn flat rather than past the edge. The parser reads the formulas and the footnotes itself (`Kind::Math`, `Kind::MathBlock`, `Kind::FootnoteRef`, `Kind::Footnotes`). The model is told of the tree and diff fences, the file's name, the quote's source and how a formula is written, with the other forms.
- **Models on your own machine, and any host of chat completions.** llx finds the servers that run local models and calls each for the models it says it runs: Ollama (`OLLAMA_HOST`, else port 11434), LM Studio (1234), llama.cpp's `llama-server` (8080), and any you name under `local` in `~/.config/llx/settings.json` (`{"name": "box", "url": "http://box.lan:8080"}`). `/model` lists those that answer under `Local:`, beside the catalog's providers under `Cloud:` (`Local: none running` when none does); `--provider ollama -m qwen3:8b` names one for a run; `llx doctor` says which answer. No list of local models is built in: a server is asked each time, with the context each model is loaded with where it tells it (llama.cpp's `/props`, LM Studio's `/api/v0/models`, Ollama's `/api/ps`). A local model is asked to stream, so a reply its limit cut keeps its last call, with its usage and what it read from its cache; a reply is 8,192 tokens at most, a quarter of the context when that is less; no title is asked of it, as it answers one request at a time. `LLX_LOCAL=0` looks only for what the settings name. Any other OpenAI-compatible host, wherever it is, goes under `hosts` (`{"name": "work", "url": "https://llm.example/v1", "key": "…"}`, with `models`, `context` and `output` for what it does not say itself): a `Hosts:` tab of `/model` and `--provider work`, called as any plain host with none of a local server's limits. `/login` adds a host too: its last row, `Another host`, asks the address, a name and the key, checks that it answers and saves it in `settings.json`. A name that is a provider's own is asked again at once, and never offered. A host at the address of a provider the catalog knows (OpenRouter's, Anthropic's) is called as that provider, with its models, prices, levels and prompt cache. A model such a host serves that the catalog knows under any provider (`anthropic/claude-…` behind a proxy, a vendor's model under its bare id) is called with what the catalog says of it: its levels, its limits, and the prompt-cache marks the models that need them take (a host that refuses the marks is asked again without); the context and reply the settings give still win. A field a host refuses by name (`Unsupported parameter: …`) is left out, or the reply's limit sent as `max_completion_tokens` where it asks for that, and the request asked again; later requests to it go out so. A host the catalog does not know that says no cost for a request is priced from the catalog's entry of the model, where it has one: its vendor's price, which the host's own may differ from; a server on this machine costs nothing. A 429 that says the account has nothing left (`Insufficient balance`, `insufficient_quota`) is said at once, not asked three times. The cache counts are read as DeepSeek (`prompt_cache_hit_tokens`) and Anthropic-style proxies (`cache_read_input_tokens`, `cache_creation_input_tokens`) say them too.
- **A long session's request never goes a token past the limit.** The size a conversation is held to was rounded down twice, the conversation's and the tools' descriptions', so a request could be one token larger than the limit it was fitted to; both are now rounded up.

## 0.5.1

- **The GitHub Action drops privileges on Ubuntu 26.04**, today's `ubuntu-latest`. Its sudo is sudo-rs, which ignores `-E`: the lockdown lost the run's directory and every run with `privileges: drop` (the default on a hosted runner) ended not ready. The directory now goes to it as an argument, and the step's variables come back as they always did for those sudo resets.
- **The session redraws only what changed.** A frame with nothing finished to print writes just the live rows that differ, and none when nothing does; before, every tick of the spinner erased and drew the whole live area again. The same session writes about a third of the bytes to the terminal.
- **A mode switch says one short line**, `Mode: plan. Read-only.`; before, Shift+Tab printed the whole text the model is given, three rows for `plan`. `/mode` and the modes `/mode ` offers read the same way.
- **A question's long descriptions go under their options**, every option alike; before, a row that did not fit was wrapped on its own and the descriptions started at a different column on each row. The answer given is shown whole under `Asked`, wrapped, no longer cut at the row's end.
- **A patch of one file does not name it twice**: `Patched stats.py`, then the diff, without `M stats.py` between them.
- **The `exec` trace reads a call from the project**, as the session does: a command's own `cd` into the project and the project's path in its arguments are left out; before, each call began with rows of an absolute path.
- **A spawn's block says who was started and what for**, in two rows at most; before, it printed the whole brief, a dozen rows for each agent. The agent's own view has the brief in full.
- **An agent's step under the call running reads from the project too**: no `cd` into the project, no absolute path; before, the row was cut before the command itself.
- **A model switch names the settings file from `~`**, as `/status` does.
- **`/status` writes the workspace and the key's file from `~`**, and **`/usage` shows a cost under a cent with four digits** (`$0.0003`, not `$0.000`).
- **On Anthropic's API, a reply the output limit cut off no longer loses its last call.** A tool's input is now streamed as the model writes it (`eager_input_streaming`); before, the API held a long string back until it was whole, so a cut `apply_patch` arrived empty and the files it had written whole were never applied.
- **Anthropic's models write up to 64,000 tokens a reply at every level** (or the model's own limit when smaller); before, 32,000 below `xhigh`, where a reply that thought long was cut before its first call and lost whole.
- **`apply_patch` reads a patch ended after each file as one patch**: a `*** End Patch` between two files' sections, with or without a new `*** Begin Patch`, is a separator. Text after the end that starts no file is still refused, with its line.
- **`apply_patch` takes its text whatever else the model wrote beside it** where it is offered as a function: a call with a `description` next to the patch was refused as "not JSON arguments", and the model wrote the patch again.
- **A patch cut off while it rewrote a file keeps that file.** A `*** Delete File` followed by an `*** Add File` of the same path, the cut falling in the new text, deleted the file and wrote nothing; the pair is now left out together. A cut patch whose earlier files each ended with `*** End Patch` no longer applies the file the cut fell in.

## 0.5.0

- **`LLX_RECORD=<dir>`** keeps each session's run whole as JSON lines: every call and its whole output as the model read it, before any elision, the model's words, each turn's usage, each elision and the answer, an agent's events named by it. Off by default; for reading a session again (what an elision took, what the agent read again after one).

- **The prompt cache breaks less often in a long task**: a pass of the history now elides down to 40% of llx's ceiling instead of 60%, so one cache miss buys about twice as many turns. Each pass rewrites what follows it in the cache (about $0.41 on `claude-sonnet-5-5` at 170k tokens), and paid itself back only after some 55 requests; modelled on a task that grows 1k to 3k tokens a request, the deeper pass makes 40% fewer breaks and costs 20% to 26% less, its requests being smaller too (22 breaks instead of 26 in the 300-turn simulation of the tests, whose turns are large for its ceiling). What goes is old outputs, each with a pointer to get it back.

- **`llx spend [ID]`: what a session spent, without reading its file.** By task, by agent and by model: requests, input, the share read from the prompt cache, what was written to it, output and money; then the prompt cache's misses, each with its likely cause (the context elided, a change of model, a pause past the cache's five minutes, a new conversation) and what they cost together, and the dearest requests. `/usage` in a session ends with the same report of its earlier tasks. A session's file now keeps, for each model turn, the agent whose turn it is and the model that answered, the tokens written to the cache, and each elision as a step: before, an agent's turns were the main session's steps with no name (its own file had none), so a session's total held its agents' but no one could tell them apart.
- **A miss of the prompt cache is noted as it happens**: `✻ The prompt cache missed (policy): 182k tokens sent uncached, $0.492, after the context was elided`, in the lane of the agent it is. An agent's elisions are noted in its lane too; before, they were not shown at all.

- **The history no longer elides an output at every request** ("The context neared the model's limit; elided to save it: 1 outputs" at each turn), which rewrote the conversation from there and missed the prompt cache each time. Two causes, seen in a session of 380 turns:
  - What no stage elides grows in a long task: the model's reasoning, carried back with each turn and counted by the provider (on `gpt-6.1-sol` about 0.7 token for each it wrote). Once it passed 60% of the ceiling, a pass could not get there, the gate stayed open, and each request elided the output just past the protected tail. Now a pass that could not reach its target opens again only once the conversation has grown 30% of the ceiling past where it left it, and then elides all that grew at once.
  - Past llx's ceiling (272k on a window of a million), the tail itself gave way: the model kept its last two outputs and lost the instruction files, at every request ($1.07 and $1.35 requests with nothing read from the cache). The tail now gives way only past the model's own limit.
  - After a switch of model (`gpt-6.1-sol` to `claude-sonnet-5-5`), the estimate counted the sealed reasoning of the other model's turns, which no provider sends to another: a conversation of 200k tokens was taken for more than the ceiling, and every request elided (up to $0.48 a request instead of about $0.04). A conversation now lets go of another model's reasoning as the model changes (it costs no cache: a provider's is its model's).
- **Old turns' reasoning goes first** when a long task nears the limit, before any output it read: OpenAI's sealed reasoning items and Anthropic's thinking blocks, which grow with every turn of a task and no stage could elide (on `gpt-6.1-sol` a task of 218 turns carried about 0.7 token of it for each one written). The newest turns keep theirs, as the APIs need; the words and calls of a turn stay in their order. Hosts over chat completions keep theirs (DeepSeek and Kimi ask for their reasoning back within a task, Gemini for its signatures), as AI SDK's `pruneMessages` leaves a call's own data.

- Examples: `deps.yml`, a dependency update read: when a pull request changes a manifest or a lockfile (Dependabot's, Renovate's or yours), llx works out which packages move, reads what their new versions changed, searches the code for what that touches and runs the tests, then one comment it updates says `safe`, `review` or `breaking` with the lines that need a change. For Dependabot's pull requests the key must also be a Dependabot secret.

- `--schema`: a `result` made just as an agent answers (or a background command or a monitor ends) waits for that answer, which reaches the model first; before, the data could be taken without it, the answer left unread.

- `--schema`'s `format: "regex"` holds a pattern to the whole of ECMA-262's syntax even where it has what is not checked here: a back-reference to a group the pattern does not have (`(?=a)\1`, `\k<n>` with no group `n`), or what is invalid after a lookaround, a back-reference or a property (`(?=a)(`), is invalid; before, the first unchecked part hid it. A long pattern is judged in one pass however many back-references and lookarounds it has, and a lone surrogate at a class range's end (`[z-\uD800]`) or a group name spelled with an escape or a combining mark stays valid.
- A reply from OpenRouter or another OpenAI-compatible host that carries `"error": null` beside its completion is the completion; before, it was taken for a failure and asked again.
- A duration from 9,950 to 9,999 ms reads `10s`, not `10.0s`.
- A token count from 999,950 to 999,999 reads `1.0M`, in `llx spend`, `/usage` and the footer; before, it read `1000k` or `1000.0k`.
- `--schema`'s `format: "regex"` checks a valid pattern with no allocation when it holds a lookaround, a back-reference or a `\p{...}` too, as the schema package promises for valid data (`\p{L}` 155 ns to 65 ns).
- With an OpenAI API key, a reply that fails, is withheld by the content filter or runs past the window names OpenAI; so does a 5xx or a 429 that outlasts its retries (`OpenAI answered 503: …`); before, they named ChatGPT, as with a sign-in, or no host at all.
- An agent that calls `agents`, `ask` or `jobs` is told it works with `bash` and `apply_patch`; before, the refusal named `grep` too, a tool llx no longer has.

- The interface has no indent where text is read or copied: an answer starts at the left edge with no bullet and no hanging indent (a long line wraps flush), a quiet line from llx (a note, a table, the footer under the prompt, a list's `↑ 3 more`) too, and the list of sessions, agents and commands under the prompt has no pointer column: only the row the keys are on has its `❯`. What you typed keeps its `❯`, and a call keeps its bullet and its `└` steps.

## 0.4.0

- **`--schema` checks the whole of JSON Schema**, drafts 4 to 2020-12 as the schema's `$schema` says: bounds (`multipleOf` exact in decimal, integers exact past 2^53), lengths in characters, `uniqueItems`, `contains`, `additionalProperties`, `patternProperties`, `propertyNames`, `const`, `anyOf`/`oneOf`/`allOf`/`not`, `if`/`then`/`else`, `dependentRequired` and `dependentSchemas`, `unevaluatedProperties` and `unevaluatedItems`, `$ref` with `$id` and `$anchor`; `format` held to (dates and times, `email`, `uri`, `uuid`, addresses and the rest but `idn-*`), and `pattern` as ECMA-262 reads it. Before, only `type`, `required`, `properties`, `items` and `enum` were, and data that broke a bound, added a field or had a wrong date was taken. Each message names the field, the rule and what the data has (`data.issues[0].line must be >= 1 (is 0)`). What is not checked (a lookaround in a pattern, `idn-*`, a `$ref` to a document not given) is named on stderr. The checker is its own package (`packages/schema`, about 230 KB of the binary where the `jsonschema` crate would add 1.9 MB): it passes every test it runs of the official JSON-Schema-Test-Suite, agrees with the labels of 36,990 LLM answers to real schemas (MaskBench) on 99.98% (`jsonschema` 99.95%), and is faster than `jsonschema` on every case of its README. A `$ref` followed into deep data (a tree a hundred levels down) is no longer cut at 32 levels.
- **Anthropic's models are called over its own Messages API**, with the prompt cache marked: a session on `claude-sonnet-5-5` paid its whole conversation again at every turn (0 tokens read from the cache, about $0.33 a turn at 150k tokens of context, $2.94 in two minutes), as Anthropic's OpenAI-compatible endpoint caches no prompt and ignores the reasoning level. Now the system prompt and the tools, the context, and the conversation up to the last turn are read from the cache, the level goes out as the model's effort (a budget of thinking tokens for the older models), and the model's signed thinking goes back with its turn. Any provider of the catalog whose model is served over `messages` is called so; a reply is streamed, so a patch the output limit cut off keeps its whole files (B7).
- What a request writes to a prompt cache is priced at the catalog's cache-write price (Anthropic's is 1.25 times the input's): `--budget` and the spend no longer count it as plain input.
- **A session has no time limit by default**: a task you watch is stopped by you, not cut off after 30 minutes. `llx exec` keeps 1800 seconds; `--timeout` sets one for either. A request the time limit cuts off now ends the task as out of time (exit 2, the limit named) instead of an error of the provider's with no answer (exit 3).
- A follow-up task no longer rewrites the start of the conversation at its first request: the history's gate measured it as if nothing were known of how the model counts tokens, and an estimate that ran high (a model's sealed reasoning) elided older outputs the prompt cache held, so the task began with a full cache miss. The measure is kept from task to task.
- `apply_patch` names every file whose lines it did not find, not only the first, so a patch of many files is mended in one retry; and a long file's nearest lines come with six lines on each side, numbered as a read shows them.
- The context says when the project has no `AGENTS.md` or `CLAUDE.md`, so the model does not search the disk for one (a `find ..` over a home folder took a minute).
- **OpenAI with an API key is called over its Responses API**, as with a ChatGPT sign-in: over chat completions `gpt-6.1-sol` and `gpt-6-astra` refused every request with tools at a level (400), and no model's reasoning was kept between turns.
- **`--schema` keeps the prompt cache to its last request**: `result` is offered with every request, so the tools at the start of every prompt never change. Its data's request offered `result` alone, and so paid the whole conversation again at every provider. The model may now end the task with `result` itself, which saves that request; an answer in words is still followed by it, with the same tools. A `result` beside other calls is not taken (the work goes on), one made while an agent's answer or a job is still to come waits for it, and a `result` that keeps breaking the schema ends the task without data after two fixes. Over chat completions the call is no longer forced (DeepSeek and Qwen refuse a forced call while they think, Z.ai takes only `auto`, current Claude models refuse one): it is asked for in words, and asked again after an answer in words.
- Checked against each provider's documentation:
  - Anthropic: the model's thinking goes back in the order it came, a block cut before its signature is dropped, and thinking the API refused as bound to an earlier history is never sent again (it was stripped and resent at every turn after one elision); a refusal (`stop_reason: refusal`) or a reply past the window is an error, not an answer; `xhigh` and `max` may write 64,000 tokens; the older models think between their tool calls (the interleaved-thinking beta); only Anthropic's own models take the Messages API.
  - A rate limit is waited out as long as the API's `Retry-After` asks, never past the deadline, at Anthropic, OpenRouter and every chat-completions host; a wait past a minute is said at once, and no pause between attempts grows past a minute. OpenRouter's 402 with a wait (its in-flight budget) is waited out.
  - Z.ai, Kimi K2.x and DeepSeek are turned off with `thinking.type`, Qwen at DashScope with `enable_thinking`, as their docs say, where a model names no `none` level: `reasoning_effort: "none"` was ignored or refused there.
  - OpenRouter: Gemini is no longer marked for the cache (it caches on its own, and OpenRouter bills each mark as a write); signed reasoning parts with no index are kept apart, not joined into one corrupt value; a reply on the person's own provider key (BYOK) costs what that provider charged too; `xhigh` and `max` may write 64,000 tokens, as OpenRouter gives a budgeted model's thinking 95% of the limit there.
  - ChatGPT: a reply that failed for load before any word of it (`server_is_overloaded`, a rate limit of a moment) is asked again, as Codex does; one past the window says so.
  - Chat completions: a Gemini call's thought signature goes back on the call (Gemini refuses the next request without it), an answer given in chunks (Mistral's reasoning models) is read and goes back whole, a reply the host's filter withheld is an error, and a host that counts cached tokens at the top of its usage (Together) is read; a 403 (a permission or a moderation flag) no longer says the key was refused; OpenRouter's `~vendor/…-latest` aliases are marked for the cache as their vendor's models are.
- A command moved to the background tells the model not to change or check the files it writes until it ends: a formatter still running rewrote files the model was patching.

## 0.3.0

- The project is now `localix-cli`: the repository is `localixai/localix-cli` (the action `uses: localixai/localix-cli@v0`, the skill `npx skills add localixai/localix-cli`, the image `ghcr.io/localixai/localix-cli`), and the binary's package is `localix-cli` (`cargo install --locked --git https://github.com/localixai/localix-cli localix-cli`). The command is still `llx`, inside the release's archives too, now `localix-cli-<target>.tar.gz`. GitHub redirects the old name.

- A monitor waits for one thing, as Localix's does: its command is a check run every `every` seconds (10 by default, at least 5) until it exits 0 or its time is up, and the agent is told once how it ended (`met after 4 checks (32 s)`, `timed out after …`, `could not run: Exit code: 127`) with what the last check printed. It no longer hands the agent each line a command prints: a monitor printing every second kept a task going for 22 turns in 32 s. In the list a monitor shows its checks (`≋ ready … 3 checks · 4m 28s left`), opens with Enter to what its last check printed, and stays listed with how it ended, as a command in the background does.
- A job the agent stops says nothing more of it; one the person stops (`x`) opens no task of its own, and the agent reads it with the person's next task.
- The list under the composer ends each row's time and tokens, or how a command in the background runs or ended, at the right edge, where the footer's spend ends: the rows read as one table, what a row does cut first when the room runs out.

- A resized window draws the session again at its new width: the terminal reflows what it shows, so the live area was erased short and its copies (the composer's rules) stayed on the screen. Each block of the transcript is drawn again at the width, not cut.
- A command in the background reads as running, not failed: `Running in the background`, or `Moved to the background after 120.0 s` under what it printed so far, never the red lines meant for the model.
- Enter on a command in the background shows what it prints, as it prints (asked of the server each second while open, `Command::JobOutput`), with how it runs; `x` stops it, Esc goes back. One that ended stays listed with how it ended, red when it failed or was stopped (✗), until `x` removes it; the footer counts only those that run. A monitor's and a schedule's rows offer `x stop` alone.

- A task that something from the background opened (a command's end, a monitor's lines, a schedule) starts in the session's history as where it came from (`$ tests · Exit code: 1`, `≋ ticks · tick 1`, `◷ nightly · …`), as a saved session shows it, not as the tagged message the model reads.

- The advice that reviews an answer reads what came in during the task (a background command's end, a monitor's lines, an agent's answer, the person's words) in its place among the calls: an answer that reported a command's exit code from its `<background>` message was sent back twice as unfinished, the review seeing only that the command was started.

- **A long command goes on in the background**, as Claude Code's do: `bash` waits for a command 120 s at most (or its `timeout_ms`, if less), and one still running then becomes a job of `jobs` instead of being killed: the model reads what it printed so far and the file its whole output goes to, and its end comes back once as a `<background>` message (a task of its own when none runs). `run_in_background: true` starts one there at once, named by `description`. It is listed and stopped as a job (`jobs list`, `jobs stop`, `x` on its row; the footer counts `2 shells, 1 monitor`), runs at most 30 minutes (10 in `exec`, whose task waits for it), and ends with the session; a `sleep` is killed at its wait. Before, a test run that hung held the task until its `timeout_ms` (a benchmark lost 12 minutes to two), and the timeout's message asked the model to raise it. An agent's commands are still killed at their `timeout_ms`.

- What the session could not do with something sent from the terminal (words typed for a session that had just ended, closing one already gone) is shown as an error: it was dropped without a word.
- **A session is open in one `llx` at a time**: another `llx` that resumes it while it is open (`llx resume <id>`, `-c`, the list's row) is refused, `session <id> is open in another llx: quit it there first`, and its file is left as it was. Before, two terminals on one session each rewrote its file whole, so the tasks of the one that saved first were lost, and two saves at once could leave the file cut short. The lock is the operating system's: a process that crashes or is killed lets it go.
- **Sessions are JSON Lines** (`~/.llx/sessions/<id>.jsonl`): the session's header, then each task as it ends and its title, appended, never rewritten whole; a line a crash cut short is left out when read. Sessions saved as `.json` by an earlier llx are no longer read.
- Building llx from source needs Rust 1.89 or later (the standard library's file locks).
- **The daemon is gone** (`llx serve`, `--no-daemon`, `LLX_NO_DAEMON`): a session at the terminal runs in the `llx` that shows it, with its agents and jobs, and ends with it; `llx resume` and `llx -c` go on with it from its file. "Move to background and exit" is no longer offered, `llx serve status` and `stop` are gone, and no socket is left in `$TMPDIR/llx-<uid>/`. A session ran no faster in the daemon (0.2 ms more to start, nothing per event), and it cost code and bugs. `exec`, `decide` and the GitHub Action never used it.
- SIGTERM or SIGHUP at the prompt gives the terminal back as it ends the process: a session run in process (`--no-daemon`, and now every session) left the terminal raw.
- The binary no longer carries Mozilla's root certificates, which it never read: TLS verifies with the system's trust store, as before (`RootCerts::PlatformVerifier`). 132 KB less (2.76 MB on macOS).
- The skill describes llx instead of sending the agent to its help first: what each part is for, with examples to run as they are (a pull-request review workflow for the action, a gate, helpers in parallel, `llx decide`, and a search of the code by what it does as `rg` and `llx decide` make it), and at its end `llx exec --help` and `llx decide --help` as the release prints them (`scripts/skill-help` writes them, a test checks them). In Claude Code the skill asks once before it is used, as it grants commands; `Skill(llx:llx)` allows it where no one can answer.
- An answer given while background agents still worked, then stopped while it waited for them, read twice in the session: once as the words said as the wait began, once more as the task's answer. It is shown once; stdout, `-o` and `--json` have it as before.
- In a read-only mode (`plan`) the context says when to ask the person with `ask`, as the other modes do at a terminal: it was left out, so a plan's open questions were guessed.
- `scripts/ci-docker` runs CI's jobs as `runner`, a user with passwordless sudo, as GitHub's runners do: as root, the action's lockdown tested for real could never drop its privileges, and the `action` job failed. Its volumes are new (`llx-ci-runner-*`); the old `llx-ci-*` ones can be removed.
- A session's end reaches the interface after the last word of its monitors: a monitor still running as the session closed told its jobs after the end, and a client attaching later was handed them as the state of a session gone.
- **The skill, for any agent**: `skills/llx/SKILL.md`, a discovery stub as agent-browser's is, installed with `npx skills add rsaryev/llx` (Claude Code, Codex, Cursor, Gemini CLI, OpenCode and others) or in Claude Code as the plugin (`/plugin install llx --marketplace rsaryev/llx`). It describes all of llx and when each part pays (the coding agent, one task in a script or CI and the GitHub Action, helpers on another model, `llx decide`, the modes and the sandbox), lets Claude Code run without asking, while the skill is active, `llx decide` and `llx exec --mode plan` with any arguments after them, `llx doctor`, `llx --help` and `llx exec --help` (its `allowed-tools`: nothing else; every other command goes by the person's permission settings), and points at each command's `--help`, which is the guide now (a paragraph for an agent in `llx exec` and `llx decide --help`), so it never goes stale. The Claude Code plugin's subagent, its session hook and its settings, and the Codex lines, are gone: the skill replaces them, and llx reads its key and model from `/login` as anywhere.
- `llx decide QUESTION FILE…` asks about each file on its own, eight at once, and prints a line each (`CHOICE<TAB>FILE`, or with `--json` an object with its `file`) in the order given: one command for a directory, where a shell loop would not fit an agent's allow rule. With `--expect`, it exits 1 when any file's pick differs; a file that cannot be read or answered is named on stderr and ends the run with 3.
- `llx decide --check` exits 0 when decide can run (an OpenRouter key is set or saved) and 3 when it cannot, asking no model.
- An `--allow` rule no longer lets a command write a file through `>&` followed by a word that is not a descriptor (`echo hi >&2x` writes the file `2x`): such a line is asked, as any other redirect to a file.
- A question withdrawn as it was asked (the lane closed, the person left) is no longer shown again to every interface that attaches later.
- An entry the session took as it was sent no longer stays shown as waiting under the composer: the queue reaches the interface in the order it changed.
- The cursor no longer lands a row too low when rows wider than the terminal sit both above and below it in the live area.
- A task stopped by `--timeout` or `--budget` no longer reads "out of turns" in the session list, the tree under the composer and the line a lane is told: it reads "limit reached", as one out of turns does, the error line under it saying which.
- In a choice shown in tabs (`/model`'s providers), a number picks only a row of the tab shown, never one of a tab out of sight.
- The list under the composer gives the keys back to the prompt when the rows it chose among go: the last job ending, another session shown (one just opened) or a gap in what the server kept, while the list had the keys, left it on a row no longer drawn, so the next ←, Esc, Enter or `x` did nothing, or on a row of the other session's that the person had not chosen.
- The list under the composer keeps the row chosen when rows come or go around it. Before, a session's first agent starting (its row and the session's come above the jobs) or a job above the one chosen ending moved the marker to another row, and `x` then stopped that one: the session's task, or the next job. Another session ending, one not shown, took the keys back to the prompt though the row chosen was still there. When the row chosen goes (its job ends, its agents are cleared), the prompt has the keys back; no other row is chosen in its place.
- A session closed to make room for a new one (at the most sessions open) takes its jobs with it. Before, their rows stayed under the composer until a gap, and `x` on one asked to stop a job of a session already closed.
- Ctrl+G's draft for `$EDITOR` is made as a new file only the person can read: a link planted at its name in a shared `/tmp` is no longer written through.
- A streamed reply that fails after its first words (an error OpenRouter reports inside the stream) is no longer sent again at once: those words were billed. It is sent again only as a request that went out unanswered is, and an error before any word is still retried.
- A daemon that did not start in time, or lost the lock to another, is waited for once it ends: a client that goes on keeps no zombie process of it.
- A `bash` deny rule refuses a monitor that runs the command too: `--deny 'bash(rm *)'` no longer lets `jobs` run `rm` under a mode or a rule that allows `jobs`.
- A patch to a file inside a nested repository's `.git` (`sub/.git/hooks/pre-commit`) is asked as one that must leave the sandbox, as one inside the workspace's own `.git` is: a hook written there would run at the next commit there.
- A browser sign-in (`/login`) no longer waits for the browser to close where `xdg-open` keeps it in the foreground (Linux with no desktop it knows): the opener is left in the background, and its output never reaches the terminal.
- An invalid patch's error names the line as the model wrote it: a heredoc around the patch and blank lines before it are counted (`apply_patch` said `line 4` for the fifth).
- `llx decide QUESTION FILE…` names a file it could not read or answer once on stderr (`llx decide: FILE: could not read the file: …`), no longer `llx decide: FILE: llx: …`.
- A line sent to the daemon's socket that is not UTF-8 no longer ends the connection: it is dropped and said as any line that is not a frame, and a call in it is answered failed under its id.
- `apply_patch`'s `*** Delete File` on a symlink removes the link itself, as `rm` and Codex do: the file it pointed at was deleted and the link left dangling. A link to a directory, to nothing, or to a file outside the workspace (refused before) is removed too; a link in llx's own directories, or to one of its files, is still refused. The gate is asked `delete the symlink X (to T)`, with the link's path as the subject an `apply_patch` rule matches. A file added under the same name in the same patch takes the link's place, so `Delete File` then `Add File` on a link no longer rewrites what it pointed at.
- `apply_patch`'s `*** Update File` with `*** Move to` on a symlink moves the link itself, as Codex does. Before, it moved the file the link pointed at (deleted it and wrote its updated content under the new name) and left the link dangling. Now the link goes and the file it pointed at stays as it was, as after `mv`, but the new name is a file of its own, holding the content read through the link. A link to a file outside the workspace is moved too (refused before); a link to one of llx's own files is still refused. The gate is asked `move the symlink X (to T) to Y`, with the link's path as the subject an `apply_patch` rule matches. An update without a move, or a move to the link's own name or to the file it points at, still changes that file, as an editor does.
- On macOS a command in the workspace's sandbox no longer writes a nested repository's `.git` (`sub/.git/hooks/pre-commit`), in any case, nor makes a new `.git`: a hook written there would run outside any sandbox at the next commit there. Only the workspace's own `.git` was kept. A project's tests that make a git repository inside the workspace now need `escalate` (the scratch `$TMPDIR` still takes them), and a workspace that sits inside a `.git` directory is not written at all. On Linux a command in the workspace's sandbox now only reads, as it already did in a workspace with a `.git` of its own: Landlock cannot keep a nested repository's `.git`, or a new one, out of a tree it lets write, so a plain directory's builds and tests that write into it are escalated there too (patches still change its files without asking).
- A command's spilled output ends `... 1 more line was not kept ...` for one line, no longer `1 more lines were`.
- A reply to one of llx's own lists (`/login`, `/model`, `/rewind`) that names a row past the list, or a level past its row's, is read as a cancel: a client that sent one panicked its lane, and every lane at that desk ended with it.
- A ninth monitor, or a schedule past the 50 jobs kept, is refused before its approval is asked: where the mode asks the person (a monitor with `escalate`, or a mode that asks for every command), they were asked, and the job was refused anyway.
- An entry typed for a session as it ended is let go with the session. Before, it was answered as taken, kept in a queue made again for the session that had gone, and that queue was told to the interfaces after the session's end. A monitor's last lines after the end are let go too.
- A session's title is asked with a 15 s deadline (before, it had none, and a host's own timeout is minutes), and a session's end waits for a title still being asked, so the request never outlives its session. A title slower than that is asked again at the next task.
- An approval or a question from a session not shown that has no name yet names it as the session list does, `session New session (in the background)`, no longer `session  (in the background)`.
- With `--schema`, a field the schema's `required` names is checked where it lists no `properties` beside it: `{"type": "object", "required": ["price"]}` no longer takes `{}` as matching data.
- A sign-in's callback, or the address pasted in its place, reads a percent escape only as `%` and two hex digits: `%+1` is no longer the byte 1, but `%`, a space and `1`.
- Agents started in the same second are no longer given the same session id (a chance in 65,536 for each two of them), which mixed up their saved sessions, their stops, their answers and their views: a process counts its ids up from one random draw.
- A schedule's cron with a day field that starts with `*` (`0 0 */2 * 1`) runs only on the days both fields allow, as vixie-cron reads it: it ran on every odd day and every Monday.
- A schedule's delay too long to count (`in: 999999999999999999d`) is refused, and one past what the clock counts is never due: the number wrapped around, so such a schedule came due at once, or at a time no one asked for.
- An `apply_patch` rule that ends in `/` names every file under that directory, as `.gitignore` reads it (`--deny 'apply_patch(docs/)'`: any directory `docs`; `src/gen/` from the root): it matched no file, so such a deny refused nothing.
- A picture attached (`--image`, a dropped file) is read no further than the 8 MB limit: a file of gigabytes, or a pipe that does not end, is refused without being read whole.

## 0.2.0

The first public release.

- **`llx exec`**: one task, then exit, with an exit code a pipeline branches on (`0` done, `1` no data, `2` exhausted, `3` error, `130` interrupted), `--json` events ending with `run.completed`, and with `--schema` the answer as data matching a JSON Schema. A task is bounded by `--max-turns`, `--timeout` and `--budget`.
- **`llx`**: a minimal agent at the terminal, over five tools (`bash`, `apply_patch`, `ask`, `agents`, `jobs`). Every run is a session (`llx -c`, `llx sessions`, `llx resume`), several at once beside each other, kept by a daemon when the terminal leaves.
- **Modes**: `default` runs commands in the system's sandbox (Seatbelt on macOS, Landlock and seccomp on Linux), which writes only inside the workspace and opens no network, and asks before anything that reaches further; `plan` is read-only; `bypass` (`-y`) allows everything; `--allow` and `--deny` rules, and modes of your own in `settings.json`.
- **Models**: 1,000+ models from 200+ providers, from models.dev's catalog: a ChatGPT sign-in, OpenRouter, or a provider's key. With an OpenRouter key, a decision model picks each conversation's reasoning level and takes a second look at an answer that may leave work undone (`--no-advice` turns it off). `llx decide` asks it about stdin and prints the option it picked.
- **The GitHub Action** `rsaryev/llx@v0` (`llx agent`): installs the release, runs `llx exec` once and hands back the answer, the exit code and the spend. On a hosted Linux runner it drops `sudo` and the runner's groups for llx and its commands, redacts the step's secrets from what it hands back, and can read the instruction files of a trusted revision (`instructions-from`). Ready-made workflows in `examples/`: pull request review, `@llx` in a comment, triage, a failed run explained, a described pull request, a draft release, a daily gate, a weekly audit, a Jira work item made a draft pull request, and breaking changes to an HTTP API.
- **Install**: `curl -fsSL https://llx.sh/install | sh` on macOS (Apple silicon and Intel) and Linux (x86_64 and arm64), checked against the release's `SHA256SUMS`, each archive attested; also `mise use -g github:rsaryev/llx`, `cargo binstall --git https://github.com/rsaryev/llx llx`, `cargo install`, and the image `ghcr.io/rsaryev/llx:0.2.0`.
