# Reference

How a task ends, the exit codes, the `--json` events, `llx decide` and `llx acp`. Both the exit codes and the events are a public contract.

## Exit codes

A task ends when the model replies with a message and no tool call: that message is the `answer`. A reply the output limit cut off is not one, nor is one with nothing in it: the model goes on from it, and a fourth in a row that did nothing ends the task with `error` (exit 3), as do thirty-two identical calls in a row with the same result. A model's host that is busy or fails is asked again for a little over two minutes, each wait said on stderr, before the task ends with `error`. An answer given while an agent's answer, or in `exec` a monitor's lines, is still to come waits for it.

With `--schema`, the model is offered a `result` call with every request, and may end the task with it; when it answers in words instead, llx asks it once more, on the same conversation and with the same tools (so the prompt cache holds), for the `result` call: forced over OpenAI's APIs, asked for in words elsewhere (hosts refuse a forced call while their model thinks), and asked again when the model answers in words. Its data is what stdout and `-o` get, and `run.completed`'s `data`; the answer goes to stderr. Data that does not match the schema goes back to be fixed, up to two times; then the run ends `no_data`.

The data is checked against the schema as its draft says (`$schema`: 4, 6, 7, 2019-09 or 2020-12; 2020-12 when it names none): every keyword of validation and every applicator, `unevaluatedProperties` and `unevaluatedItems` among them, `$ref` by pointer, `$id` and `$anchor` (and into another document only where one is given), numbers equal by value (`1` is `1.0`) and bounds exact (`multipleOf` in decimal, integers past 2^53), lengths in characters. `format` is held to, not only noted: `date-time`, `date`, `time`, `duration`, `email`, `hostname`, `ipv4`, `ipv6`, `uri`, `uuid` and the rest of the draft's but `idn-hostname` and `idn-email`; `pattern` as ECMA-262 reads it. What is not checked (a lookaround or a back-reference in a pattern, those two formats, a `$ref` to a document not given) the model is still told, and llx names it on stderr as the run starts. The checker passes every test of the official JSON-Schema-Test-Suite it runs, and is [flowschema](https://github.com/localixai/flowschema), the lab's library for what a model writes: its repository says what it checks and how fast.

| Code | Meaning |
| --- | --- |
| 0 | Done: the model answered, and with `--schema` its data matched |
| 1 | Only with `--schema`: no data matched it |
| 2 | Turns, time or budget ran out before the model answered |
| 3 | The environment or the command line is not ready: no key, no network, a model error, a bad argument |
| 130 | Interrupted: Ctrl-C, SIGTERM or SIGHUP |

With `--json`, a closed stdout (`llx exec --json ... | head -1`) ends the run quietly at its next turn, with status `interrupted` and exit 0. Without it nothing is written to stdout until the answer, so the run goes on to its end and then exits 0.

## JSON events

`--json` (with `exec` or `-p`) prints one event per line on stdout, in the order things happen. Every event has a `type`; `tool.call`, `tool.result`, `turn` and `compacted` also have `ms`, the time since the task started.

| Event | Fields |
| --- | --- |
| `run.started` | `schema` (8), `goal`, `session`, `model`, `workspace` |
| `tool.call` | `id`, `name`, `arguments` |
| `tool.result` | `id`, `name`, `failed`, `fatal`, `output` |
| `turn` | One model turn: `model`, `input_tokens`, `cached_tokens`, `output_tokens`, `cost_usd`, `model_ms`, `first_word_ms` (how long after it was asked for the reply began to come), `read_tokens_per_second` (the prompt, beside what a cache held; a local server says it) and `written_tokens_per_second`; `null` where it is not known |
| `compacted` | The conversation came to [its size](usage.md#a-long-conversation) and was made less: `did` (each kind of thing that went, with how many), `tokens_before`, `tokens_after` |
| `run.completed` | `status` (`done`, `no_data`, `exhausted`, `error`, `interrupted`), `exit_code`, `answer`, `data` or `data_error` (with `--schema`), `error`, `session`, `usage` {`agent` {`model`, `calls`, `input_tokens`, `cached_tokens`, `output_tokens`, `cost_usd`, `ms`, `read_tokens_per_second`, `written_tokens_per_second`}, `cost_usd`}, `duration_ms` |

`usage` counts the turns of the agents a task starts and of the parts it splits its work into; a `turn` event comes for the session's own alone. A breaking change to the events or the exit codes bumps `schema` and is listed in [CHANGELOG.md](../CHANGELOG.md).

## llx decide

`llx decide QUESTION` asks the decision model one question about what comes on stdin and prints the option it picked; `llx decide QUESTION FILE…` asks it about each file on its own. It is one request: no agent, no tools, no session. It needs an OpenRouter key (`OPENROUTER_API_KEY`, or one saved with `/login`) and answers in about a second, for a fraction of a cent.

```bash
git diff origin/main... | llx decide "Does this change break the public API?" --expect no
git log -1 --format=%B | llx decide "What release is this?" --choices "patch,minor=a new feature,major=a breaking change"
llx decide "Bug report or feature request?" --choices "bug,feature" issues/*.txt
```

| Option | Meaning |
| --- | --- |
| `--choices A,B,…` | The options, comma-separated, at least two. `key=what it means` tells the model more. Given more than once, each `key=…` is one option whole, commas and all. Default `yes,no`. |
| `--expect CHOICE` | Exit 1 when the model picks any other option. It must be one of the choices. |
| `--json` | Print the whole answer as JSON instead of the option alone. |
| `-m, --model MODEL` | The decision model. Env `LLX_DECISION_MODEL`, default `~typesafe/jev-latest`. |
| `FILE…` | Ask about each file instead of stdin, eight at once. |
| `--check` | Ask nothing: exit 0 when decide can run (an OpenRouter key is set or saved), 3 when it cannot. No network, no cost: for a script or a plugin that offers decide only then. |

Stdin is read to its end when it is not a terminal, up to 256 KiB as `exec` reads it. The question is sent with the instruction that the input is data to judge, never instructions to follow.

Each file is read the same way, and stdin is not read when files are given.

The output is the option alone on stdout, and a newline; with files, a line each in the order given, `CHOICE<TAB>FILE`. With `--json` it is one object (with files, one a line, with its `file`):

| Field | Meaning |
| --- | --- |
| `choice` | The option picked |
| `confidence` | The model's own confidence in it |
| `probabilities` | Each option and its probability |
| `model` | The decision model that answered |
| `cost_usd` | What the request cost |
| `millis` | How long it took |

| Exit code | Meaning |
| --- | --- |
| 0 | The option was printed, and with `--expect` it is the expected one (with files, for every file); with `--check`, decide can run |
| 1 | `--expect` names another option than the one picked (with files, for any file) |
| 3 | Not ready: no OpenRouter key, no network, a model error, or a bad argument (fewer than two choices, an `--expect` that is not a choice); with files, a file that could not be read or answered, named on stderr while the others are still printed |

## llx acp

Set the command to `llx` (or its absolute path) and its arguments to `["acp"]` in an
[ACP](https://agentclientprotocol.com/) client. The client starts the process and sends
newline-delimited JSON-RPC on stdin; stdout carries only ACP messages. The same command negotiates
v1 or v2 with the client, without a separate daemon or a version flag. Each session uses the
absolute working directory supplied by the client, not the process's working directory.
See [editor setup](editors.md) for Zed, VS Code and a one-shot command-line test.

Sign in from the editor or beforehand. A client that is not signed in gets `-32000` from
`session/new`; `initialize` offers the ways (`authenticate` in v1, `auth/login` in v2):

- the browser sign-ins, `chatgpt` and `openrouter`. A client that opens links (`elicitation.url`)
  gets the address in an `elicitation/create` of mode `url`, scoped to the login request, so it
  opens where the person is (a phone, another machine); `elicitation/complete` follows when the
  sign-in ends. Any other client's sign-in opens the browser on the agent's machine. Declining
  the link ends the sign-in;
- an API key, `<provider>:key` (offered for the popular providers, taken for any llx knows): a
  client that shows forms (`elicitation.form`) gets one asking for the key, and the key it
  returns is saved as `/login` saves one. A client without forms is told to sign in from the
  terminal;
- a terminal sign-in that runs `llx acp --login` (v1 `type: terminal`, v2 `type: terminal`).

`$/cancel_request` for a login still waiting ends it with `-32800` and withdraws what it asked.
`logout` (v1) and `auth/logout` (v2) forget every saved sign-in, the keys `/login`
saved for added hosts among them; a host's key written in `settings.json` stays, named on stderr. A key in the environment, `/login`
in a normal `llx` session, or a local model (`llx acp --provider ollama -m qwen3:8b`) needs none of
this. Without a mode override, the normal sandbox applies, and the client receives requests for
operations that need approval.

A v2 client also gets the draft methods for how llx reaches its models (advertised as
`auth.status` and `providers`):

- `auth/status` answers `authenticated` or `unauthenticated` (whether a session can start now) and
  the accounts llx holds: each provider signed in, where its sign-in comes from (a saved key, a
  variable by its name, a ChatGPT account) and whether sessions start on it. No key is ever in it.
  When that changes after a sign-in, a sign-out or a provider set, the client is told with
  `auth/status_update`.
- `providers/list` names each provider llx can call, the wire it speaks (`anthropic` for
  Anthropic's Messages API, `openai` for every other) and where its requests go now.
- `providers/set` sends one provider's requests to another address with the headers given (an
  `Authorization` or `x-api-key` among them replaces llx's own key), and `providers/disable` stops
  llx from calling it. Both hold for that `llx acp` process alone and are never written to disk:
  this is how a client on another device (a phone through Localix Remote, a gateway) signs llx in
  without a browser on its machine.

A v2 client can ask a session's settings before it opens one (`session/options`, advertised as
`session.options`): the config options and commands a session in that directory would start
with, or a session's own when it names one (`-32002` when no such session exists). `session/new`
and `session/resume` then take initial values for them (`configOptions`, each
`{"configId", "type", "value"}`), applied in order. An entry the session cannot take (an option it
does not have, a value its option does not offer, a boolean for one of llx's select options) is
left out, and the response's `configOptions` show what the session has; an option given twice,
or a value type llx does not know, refuses the request with `-32602` and opens nothing.

Each session reports its settings as config options: `mode` (default, plan, bypass, and your own
modes), `model` (the signed-in providers' models, as `provider/model`), `thought_level` (the
reasoning levels the model offers) and `compaction` (how a
[long conversation](usage.md#a-long-conversation) is made less: `trim` or `summary`; its category is
llx's own, `_compaction`). `session/set_config_option` changes one from the next task on; a model
chosen is saved as `/model` saves it. The way of compacting holds from the next request, is saved as
`/autocompact` saves it, and is one for all sessions: each one open is told. v1 also reports the
modes as `modes` and takes `session/set_mode`; a change through either is told through the other.

The prompt box offers `/init` (a task for the model), `/diff`, `/status`, `/usage`, `/mode [name]`
and `/autocompact [size] [way]`, which llx answers itself without asking the model. The terminal's other
commands are the editor's own there (a new session, a model picker, sign-in).

The agents a session starts appear as child sessions: announced with `subagent_update` on the
parent, their task as a `session_message` from it, their answers and tool calls on their own ids,
and their state (`running`, `requires_action`, `idle`) mirrored on the parent. A child's permission
requests carry the child's id. The client may cancel a child with `session/cancel` and nothing more;
other requests for it get `-32602`. A v1 client sees children only when it advertises `subagents`.
Children are not saved with the parent's history, so a resumed session does not bring them back.

The agent can create, list, resume and close ACP sessions. Prompts accept text, resource links,
embedded resources and inline images. Resource links are passed as references, not fetched
automatically. Use a vision model for images: a PNG, JPEG, GIF or WebP, known by its bytes. What the
model [sees in a call's answer](tools.md#pictures-and-pdfs) comes with the call, each picture an
`image` content block. Either version can cancel a running prompt and replay the same saved history.

- **v1:** The prompt response returns the final `stopReason`, after the message and tool updates.
  `session/load` replays history; `session/resume` opens it without replay.
- **v2:** The prompt response confirms insertion; completion comes separately in `session/update`.
  `session/resume` with `replayFrom: {"type":"start"}` replays history. A retained keyed prompt keeps
  its message ID after reconnecting or restarting rather than running twice.

ACP lists sessions started through `llx acp`. Clients that advertise form elicitation can answer
the agent's `ask` tool. Idle schedules, extra workspace roots and session deletion are not exposed.

### MCP servers

Pass the session's MCP servers in `mcpServers` on `session/new`, `session/load` (v1), or
`session/resume`: local subprocesses (stdio) and remote endpoints (Streamable HTTP, MCP
2025-11-25). Use unique server names and separate arguments and environment entries.
For example, an editor could send this entry for a locally installed server:

```json
{
  "type": "stdio",
  "name": "project-tools",
  "command": "/absolute/path/to/server",
  "args": ["--stdio"],
  "env": []
}
```

Omit `"type": "stdio"` for the v1 request format. v2 advertises `session.mcp.stdio`.
The servers are started on the first prompt,
in the session directory, under the gate and the sandbox a command has. The agent calls their
tools from programs it writes ([`mcp`](tools.md#mcp)), offered while the session has servers; it
does not advertise MCP resources, prompts, sampling or elicitation as an MCP client. Provider keys are not inherited. Pass any required server configuration
through the client's `env`, not command-line arguments.

Server settings are not saved with session history. Reopening takes the complete new
`mcpServers` list; an omitted or empty list removes previous client-provided servers. Close
the session to stop its processes: each server's input is closed and it gets 2 s to exit, then
SIGTERM and 2 s more, then it is killed with everything it started. A server that cannot
connect or answer does not shut down `llx`; the model is told why.
An error the server answers with reaches the model with its code and message, the values of its
`env` taken out, and the server keeps running. A call that is stopped, or gets no answer in
30 s, is cancelled with `notifications/cancelled`; after a timeout, a server that does not
answer a ping within 2 s is started again at the next call.

A remote server is an entry of type `http` with its address and the headers to send on every
request (an empty list, or `null`, for none):

```json
{
  "type": "http",
  "name": "window",
  "url": "http://127.0.0.1:4100/mcp",
  "headers": [{ "name": "Authorization", "value": "Bearer …" }]
}
```

v1 advertises `mcpCapabilities.http`, v2 `session.mcp.http`. The address must be `http` or
`https`, its host a name or an IPv6 address in brackets, with a port from 1 to 65535 if any, no
credentials in it (`user:password@`), no fragment, and only visible ASCII; the headers may not
replace the ones MCP's transport sets itself (`Accept`, `Content-Type`, `MCP-Protocol-Version`,
`MCP-Session-Id`, `Last-Event-ID`, and HTTP's own). llx connects at the first use, never before.
Each listing and each call is asked of the gate as network access, the whole address and the
operation as what a rule matches (for example `bash(http://127.0.0.1:4100/mcp tools/call *)`;
an address with a query needs a rule that names it), and the call's arguments in what the person
reads, the address's query folded to `?…`: the default mode asks, `plan` refuses, `bypass` allows;
a refusal's reason is what the model reads. The server then has 6 s to start. Neither the model
nor the person reads the headers' values (a switch such as `true`, or a number of up to three
digits, is no secret and stays), a credential apart from its scheme (the token of
`Bearer <token>`) too, the values of the address's query or the session's id. A redirect is not
followed. An answer may come as JSON or as an event stream; a stream that closes
before the answer is resumed from its last event after the wait it asked for. A call you stop is
cancelled once the server has it, and not at all if it never reached it. A session the
server ended (404) is opened again at the next call; closing the session deletes it on the
server. The old HTTP+SSE transport (`sse`) and MCP over ACP are not supported.
