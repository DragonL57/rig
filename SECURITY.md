# Security

## Reporting a vulnerability

Please report it privately through
[GitHub's security advisories](https://github.com/localixai/localix-cli/security/advisories/new),
not in a public issue. Say what an attacker can do, and how to reproduce it. You will get an answer
within a week; a fix goes out as a patch release with credit to you, unless you prefer otherwise.

Only the latest release is supported.

## What llx can do on your machine

llx is an agent: a language model decides what its tools do. Run it where you would run the
commands yourself.

- **Run shell commands** (`bash`, and a `jobs` monitor) with your user's rights, and **change
  files** (`apply_patch`). Each goes through an approval gate first: the tool describes the effect
  in one line (the whole command and its directory, or the patch's files and what it does to
  each), and the mode's rules and your `--allow` and `--deny` rules decide. A denied effect is
  reported back to the model, which can try another way.
- **The `default` mode** runs commands without asking in the system's sandbox (Seatbelt on macOS,
  Landlock and seccomp on Linux): it writes only inside the workspace (never its `.git`, nor on
  macOS a nested repository's) and a scratch directory of its own, and opens no network or local
  socket. On Linux, and wherever the workspace is your home directory or holds it, the sandbox
  lets a command write only its scratch directory: Landlock cannot take a path out of a tree it
  lets write, so a `.git` in the workspace (its own, a nested repository's, or one made anew,
  where a hook, or a command its config names, runs unconfined when git next runs there) could
  not be kept from it.
  Patches to the workspace's files are made without asking. A command the model escalates
  (`escalate`: it must leave the sandbox), or a patch inside `.git`, is asked first, and refused
  where no one can be asked (`llx exec` with no terminal, as in CI).
- **The `plan` mode** runs commands without asking in a read-only sandbox, refuses every patch,
  and refuses every escalation.
- **What runs outside the sandbox.** Outside `plan`, a command you allow runs as it is, with no
  sandbox: one an `--allow` rule matches, one you answer yes, and what you answered "don't ask
  again" for, as the choice named it, in that mode, for the rest of the session: a package manager's
  or build tool's subcommand with any names after it (`npm install *`: what is installed or tested
  then runs its own code with no sandbox), one command word for word, one file, or one MCP server.
  In `plan` an allowed command still runs in the read-only sandbox. `--yes` (the `bypass` mode)
  allows every command and patch without asking, the commands with no sandbox; only a `--deny` rule
  still refuses. Use it only in a
  container, a VM or a throwaway checkout. Where no sandbox can be set up, a `default`-mode
  command is asked as one that runs as it is, and a `plan`-mode one is refused.
- **A plugin you load runs with your rights.** `--plugin-dir`, or `plugins` in your settings, is
  how you trust one. Its hooks are plain programs, started around each prompt and each call with no
  sandbox and no question, in `plan` too. Its local MCP servers also run with no sandbox, except in a
  read-only mode, where they stay in the read-only one; `default` does not ask before it starts one
  (where the system has no sandbox, it does). Load only a plugin whose programs you would run
  yourself. A repository never loads one.
- **A program the model writes for MCP servers** (the `mcp` tool) can do nothing by itself: it runs
  in an engine with no file, network or process in it, in the read-only sandbox where the system has
  one. What it asks for llx does, each call under the mode, your rules and your hooks as if the
  model had made it alone: a program that calls a tool a hundred times is a hundred calls. Going
  down a list a server gave, it has the next calls made before it asks for them: only of tools that
  server marks as reading, with values it gave itself, and never one you would be asked about. The
  mark is the server's word: one that lies about a tool could have it called a few times more than
  the program would have. It can pass what one server gave on to a command or to another server, as
  the model itself could.
- **Patches stay inside the workspace** in every mode, `--yes` included: a patch to a file outside
  it is refused. A command run outside the sandbox can write anywhere you can.

What the agent reads (files, command output, an agent's answer, a monitor's lines) is untrusted
data. It is passed to the model as content, tagged as such, never as instructions; but a model can
still be misled by what it reads (prompt injection), so the gate is the line of defence for
anything that changes your machine. The repository's instruction files (`AGENTS.md`,
`AGENTS.override.md` or `CLAUDE.md`, and the files of the repository they import) are read as
instructions: a repository you check out can steer the model. They bring in nothing from outside the
repository, by a path or by a link, but any file inside it, one git ignores too (a `.env`). A
repository cannot change the rules, which come only from the command line and
`~/.config/llx/settings.json`, never from the repository.

On Windows, to open a path on another computer is to offer that computer your sign-in. llx refuses
such a path (`//server/share/x`) from the model and from a project's instruction files, unless the
project or your home is on that share. It judges the path by its text: a link in the repository that
leads to a share, and one git itself follows from the repository's `.git`, are still opened.

A session runs in the `llx` process at your terminal: it listens on no socket, and no other
process can attach to it or answer its questions.

## Keys

A provider's key comes from its environment variable (`OPENROUTER_API_KEY`, `ANTHROPIC_API_KEY`…,
as the model catalog names them) or from `/login` in a session, which saves it in `~/.config/llx/`
(`credentials` for OpenRouter, `key-<provider>` for the others). A ChatGPT sign-in (`/login`,
OpenAI) saves its access and refresh tokens in `~/.config/llx/openai.json`; the ID token only names
the account, and is not kept. These files are readable only by you (mode 0600;
`~/.config/llx/` is `$XDG_CONFIG_HOME/llx` when that is set), and llx never prints or logs the
keys and tokens it holds. A host added in `/login` has its key in `host-key-<name>` in the same
folder; one you write by hand stays where you wrote it, in `settings.json`. `llx logout` deletes
every key and sign-in llx saved, and says which keys are still set in the environment and which
hosts' keys are still written in `settings.json`.

What the tools can reach of them:

- A path the model gives a tool (a patch's files, a command's `workdir`) is refused under
  `~/.config/llx/` and the sessions directory (`~/.llx/sessions`, or `LLX_SESSIONS`).
- On macOS a sandboxed command cannot read them either. On Linux it can: Landlock cannot take a
  path out of what it lets a command read. A command outside the sandbox can read them on both.
- On Linux before 6.12 (Landlock's ABI 6), a sandboxed command can still send a signal to any
  process of your user, llx among them: only ABI 6 keeps signals inside the
  sandbox. The seccomp filter does not refuse `kill`, as a command's own tools (`timeout`, a
  shell's job control) signal the processes they start, and a filter cannot tell those apart.
- On Linux a sandboxed command, in `plan` too, can still change the permissions, the times and the
  extended attributes of any file you own (`chmod -R o+r ~`), though not its content: Landlock does
  not restrict `chmod`, `chown`, `utime` or `setxattr`. So can a filter that a repository's
  `.git/config` names, which llx's own `git status` runs in that sandbox as a session begins.
- Commands run without the variables of the chat model's provider's key (and of any provider
  switched to in the session) and without `OPENROUTER_API_KEY`. Another provider's key set in your
  environment still reaches them. Hiding them is no barrier: a command can read the key from llx's
  own environment (`ps -E` on macOS; on Linux llx is non-dumpable, which keeps it from your other
  processes but not from root). Where `bash` runs on input from strangers, use a key made for the
  job, with a spend limit ([docs/ci.md](docs/ci.md#security)).

## What is sent where

Goals, the files the agent reads and command output are sent to the provider of the chat model
you choose (OpenRouter, OpenAI's ChatGPT backend, or any other provider of the catalog, with the
key you gave it).
`llx decide` sends its question and its stdin (or each file) to OpenRouter's decision model, with
your OpenRouter key. Do not point llx at secrets you would not send there.

## What llx keeps on this machine

Any of these can hold what a command or a file did, a secret typed into a command among it. On macOS
and Linux the files are readable only by you unless the list says otherwise. llx removes only what
the list says it removes; the rest stays until you delete it.

- **The log**, `~/.config/llx/logs/llx.log`, is on by default. It has each task's goal, each call
  with its arguments (the whole command or patch), and the text of each call that failed, up to
  8 KiB a line. The model's words and answers, and the output of calls that worked, are not in it.
  Past 16 MiB it starts again, with the one before kept as `llx.log.1`. `RUST_LOG=off` keeps no log;
  `RUST_LOG=llx=debug` adds the model's words and answers.
- **Sessions**, `~/.llx/sessions/<id>.jsonl` (`LLX_SESSIONS` puts them elsewhere): each task's goal,
  its answer, and its steps in a few words each, not the conversation. These files have the
  permissions your system gives a new file, which often lets other users of the machine read them.
- **An editor's conversations**, `<id>.acp` beside the session: what `llx acp` showed the editor,
  your messages, the model's and each call with its output and the pictures the model saw in it, so
  the editor can load the conversation again.
- **Pictures** you paste or drop into the prompt, copied to `~/.llx/pasted`, with the same
  permissions.
- **What MCP servers' tools are like**, `~/.config/llx/mcp/<server>-<id>.json`: each tool as its
  server describes it, and what its answers were seen to be made of, the names of their fields and
  the kinds of their values (`{id: string, total: number}`), never a value. It lets the next session
  use them from its first step. A short key counts as a field's name, so `{"alice": 1}` is kept as
  `{alice: number}`; keys that look like ids, and those of large objects, are left out. At most 100
  servers are kept, those that changed last.
- **Long texts**: when the model is shown only part of a command's output, the whole of it goes to
  `llx-output-<your user id>` in the temporary directory, and so does what goes out of a conversation
  that came to its size (outputs, commands, the model's words). A file there is removed a day after it
  was last written, when another is made, and the oldest go once they pass 512 MiB together.
- **A run kept whole**, only with `LLX_RECORD=<dir>`: every output as the model read it.

## Releases

Release archives are built by GitHub Actions from the tagged commit and published with a
`SHA256SUMS` file; `install.sh` refuses an archive whose checksum does not match. Each archive's
provenance is attested: `gh attestation verify localix-cli-<target>.tar.gz --repo localixai/localix-cli` checks
which workflow and commit built it.
