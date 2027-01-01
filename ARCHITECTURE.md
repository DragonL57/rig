# ARCHITECTURE.md

The architecture of rig, as binding rules. Every change follows them, strictly; LAYOUT.md says
what each package and module holds, this says where a thing goes and what may know what. When a change does not
fit, the change is wrong, not the rules: fix the design, or change this file first, in its own
commit that says why. An exception is never made in code.

Each rule has an id. Cite it in a review or a commit when a change touches it. A rule marked
_checked_ fails the checks when broken: a test (`apps/cli/tests/suite/repo/`, or the tests of the
behaviour the rule names) or a workspace lint (`Cargo.toml`, `clippy.toml`); a rule is checked as
soon as a test or a lint can state it, and the check comes with the rule.

Sources: matklad's ARCHITECTURE.md and "Large Rust Workspaces", rust-analyzer's architecture and
style guides, the Rust Design Patterns' anti-patterns, corrode.dev, BurntSushi on unwrap,
sans-IO (quinn-proto, Firezone), ports and adapters, the Rust API Guidelines, LSP and JSON-RPC
2.0, the clippy configurations of ruff, uv, zed, tikv and rust-analyzer, an agent server's protocol crates, app-server client, TUI boundary check and workspace lints,
and Rig (rule ids, ratchets, poke-then-pull sync).
Harness design: Tejas Kumar, "Build a Coding Agent Harness From an Empty Loop" (AI Engineer Code
Summit 2026).

## Bird's-eye view

rig is a model in a loop over eight tools: `bash`, through which it reads, searches and runs the checks in a sandbox with no network by default, or with `network: true` when it needs the internet (B1, B3, B6), `apply_patch`, through which it changes files (B5), `ask`, `agents`, `jobs`, and Exa's `web_search`, `web_fetch` and `find_similar` (B1a); where a session has MCP servers it is offered a ninth, `mcp`, whose programs call their tools (B1, B12). Plugins in the Agent Plugins format add skills, MCP servers and hooks without adding a tool of their own (G1-G7). A model on the person's machine is asked with fewer of them (K10). The loop decides; it knows no technology. Tools, stores and providers are technology behind ports. One composition root wires
them for a session. A session runs in a server, and an interface shows it through a protocol,
in the same process: the server on its threads, the interface on its own, frames over channels
between them. Nothing a person sees is known below the interface; nothing a model or a tool
does is known above the server.

## The layers

```text
                         apps/cli        the binary: the process, the terminal
                        ╱        ╲
           apps/tui             apps/server             composition root: the command line,
           keys, drawing,       sessions, lanes, agents, jobs and the person's answers
           its client             │
                │                 │        packages/agent                  the core
                │                 │        packages/tools, session, providers/*   adapters
                │                 │
          packages/protocol                 packages/contracts, queue, providers/kit
          the seam's types only             vocabulary: ports, primitives
          packages/acp
          an editor's seam: ACP's types
```

The server's package is `server`, its library `rig`: the log's targets (`rig::server::serve`) and
`RUST_LOG=rig=debug` are its modules' paths.

| Layer | Crates | Knows |
|---|---|---|
| Vocabulary | `contracts` (ports, no logic), `queue`, `providers/kit` | no workspace crate |
| Seam | `protocol` | no crate at all |
| Seam | `acp` (ACP's wire types, made from the specification's schemas) | no workspace crate |
| Core | `agent` | `contracts` |
| Adapters | `tools`, `session`, `plugins` | `contracts` |
| Adapters | `providers/{models,local,anthropic,openai,openrouter}` | `contracts`, `kit` |
| Server | `apps/server` (library `rig`) | every package |
| Interface | `apps/tui` (its client to the server a module, `client.rs`) | `protocol` |
| Binary | `apps/cli` | `server`, `tui`, `protocol` (the frames and the offer it hands over, P7) |

## Dependency rules

- **L1** _checked_: `contracts` depends on no workspace crate.
- **L2** _checked_: `agent` depends only on `contracts`.
- **L3** _checked_: tools and stores depend only on `contracts`; the primitive an app composes
  (`queue`) and the provider kit on nothing; providers on `contracts` and the kit. What was a
  primitive and grew into a library of the lab is taken from its repository at a pinned
  revision, never kept as a workspace crate: flowschema (P8), flowdown, the Markdown a model
  writes read into a tree (L7), flowdown-widgets, what the components in it come to (L7), and flowapi with its Rust target, which make a protocol's types from its specification's own JSON Schema at build time, a build dependency of `tools` (MCP, owner, 2026-12-15, CLI-020) and of `acp` (ACP, owner, 2026-12-20, CLI-027) alone: the binary holds the types, not their generator. A tool knows nothing of the
  agent, the models or the other tools; a provider nothing of tools or other providers.
- **L4** _checked_: only apps compose packages. Nothing depends on an app, but the binary on the
  server and the interface; the server and the interface depend on no app in any section (the
  binary's tests list the two again, with their `testing` features). A test that needs both a
  screen and a server lives in the binary's crate, the one that knows both.
- **L5** _checked_: `contracts` and `agent` name no tool or provider (no browser, page, URL,
  OpenRouter, OpenAI, model name). The agent learns a tool's world from `ToolSpec::description`,
  the run's place from the app's context.
- **L6** _checked_: `protocol` depends on no crate. Its types are the seam's own, never the
  domain's: the server maps its values onto them (`server/wire.rs`), and the protocol never
  re-exports one.
- **L11** _checked_: `acp` holds the Agent Client Protocol's messages as the specification
  types them, v1 and v2, made by flowapi from the schemas copied unchanged with their hashes
  (`packages/acp/schema/`), with a type written by hand only where flowapi cannot make one yet,
  each held by a test to the same schema. It depends on no workspace crate and only the server
  uses it: what rig sends an editor is built from these types, never from JSON written in place.
  A crate of its own so the server's builds do not compile the schemas' types again.
- **L7** _checked_ on `apps/tui`'s manifest and sources: among the workspace's crates the
  interface depends only on `protocol`; what it draws is read by flowdown, the lab's library
  (the model's words reach it as text; how they read is not the server's to say), and the
  components an answer holds (Generative Markdown: cards, figures, controls) are worked by
  flowdown-widgets, from the same repository and tag: their state, expressions and what a press
  does. The server takes flowdown-widgets only for the prompt that teaches the sections the
  person chose (`widgets` in settings); which sections those are reaches the interface in the
  protocol's `Offer` (W3). It never
  depends on the agent, tools, providers, the session store or the server, nor on the app's
  other modules.
  What it needs to show, the protocol carries.
  The interface owns text selection in an alternate-screen transcript viewport (K2): it captures
  SGR mouse events (1006 with button-motion 1002), holds the transcript as logical lines, renders
  reverse-video highlights over content rows alone, and copies clean plain text plus optional rich
  HTML through the clipboard. Finished blocks are no longer left in the terminal's scrollback.
- **L8**: the server is the only crate that serves the protocol and the only one that knows
  every package; the interface's client (`apps/tui`'s `client.rs`) is the only code that calls
  it.
- **L9**: a new edge between crates is a design change, recorded here first. A new `pub` item is
  an API change: visibility is the tightest that compiles (`pub(super)`, `pub(crate)`), and
  `pub use` across crates is not used to reach past a layer. (The agent's conversation and history
  internals are `pub(crate)`.)
- **L10**: no `utils` or `common` crate, ever; a shared thing is named for what it is (`kit`,
  `queue`) and placed at the layer of what it knows.

## Core rules (the agent)

- **C1** _checked_ on the sources: the core decides, the shell acts. Effects leave the core
  through a port (`Chat`, `Tool`, `Gate`, `Person`, `Inbox`, `History`); the core opens
  no file, socket or process and reads no environment variable.
- **C2**: time and limits come in as values (a budget, a deadline, a strategy); a test sets them.
- **C3**: strategies, not special cases. What may be done another way is a trait with an
  implementation the app chooses: `history::Strategy` and its `Stage`s, the inbox, the gate, the
  person.
- **C4** _checked_: the prompt cache is a constraint, in a session and between sessions. Nothing
  rewrites an earlier message unless a budget forces it, then in one pass with headroom; what was
  elided stays elided. Pictures have a budget of their own, their number and their weight, as every
  request sends all of them again and a host refuses one with too many: past it the older half goes,
  each leaving its word (B13). Settings that change between tasks reach the model as a note at the end. A
  prompt goes from what lasts to what does not: the rules and the tools, the same in every session,
  those only some have (`ask`, `mcp`) last; the instructions, the same in every session of a
  workspace; then where and when this one runs and its repository's state; then the goal. A host that
  keeps its cache apart by a name it is given gets one for all sessions, never one a session: apart,
  each pays for the same start anew.
- **C5**: untrusted content stays data. Tool output, agents' answers, a monitor's output, the files
  and the check a part of a split works from are tagged (`<agent_result>`, `<monitor>`, `<part>`)
  where the agent reads them, never instructions. A picture a call gave is in that call's answer, or
  said to be of it where a wire has no place for one there; only the person's own is theirs (B13).
- **C6**: (retired.)
- **C7**: no task- or site-specific wording in the prompt or the tool descriptions. A rule earns its place by the evals and stays general.

- **C8**: callers decide, functions act: branches go up to the caller, loops down into
  functions that take the batch.
- **C9** _checked_: a message with no call ends the task: nothing judges the answer, and nothing
  pushes the model to go on after it (owner, 2026-12-21); a part of a split can be over before one
  (K9). The level a conversation thinks at is the one the person chose, else the model's own: no
  other model picks it, and it goes out with every request the same (C4). A decision model that
  picked one as a conversation opened (`auto`, the `Advisor` port, `--no-advice`) is retired
  (owner, 2026-12-25).
- **C10** _checked_: a conversation that comes to the size it may hold is made less and goes on,
  however small that size is and however long the work: it never ends for want of room. The size is
  the person's choice, else the one a long session pays best at (owner, 2026-12-27): every request
  sends the whole conversation, and every pass loses something and has the rest read anew. It goes by
  the way, never past where the catalog says the model's price goes up (A4), and is all of the window
  of a model on the person's own machine, where only what is read anew costs. The numbers are
  measured, and say so where they stand (`history::best`). How is their choice too.
  Trimmed, unless they chose otherwise, and no model is asked: what is needed
  least goes first and the oldest of it first, old reasoning, outputs and large arguments, then whole
  steps, then the model's own old words. Or summed up: the model writes a note to itself, in one
  request that begins as its last one did, so the cache holds it (C4), and where no whole note comes
  the conversation is trimmed. Either way the latest steps stay word for word, and what the person
  said goes last: the middle of what is long of it, and their oldest messages only where the model's
  own window has no room without them. The goal it is at always stays, and what its last calls got
  back, which it has not read yet. What went leaves the files changed in it, its long outputs by their
  commands, and the names, paths and numbers met in it, as those are what a model lacks most and a
  summary keeps least; and its whole text is in a file the model may read again and is told of, the
  person's alone, for a day, as a long output's is.

- **C11**: two loops carry a run: the app's outer loop accepts one goal at a time and keeps its
  spec, history and check report, and the core's inner loop calls the model, runs every requested
  tool through the `Hooks` and `Tool` ports, appends one result per call as tagged data (C5), and
  returns on the model's message with no call (C9). A refusal or failure goes back as a result
  saying what happened and how to go on, so the model responds to what actually occurred rather
  than to an unexplained stop. The core never judges the final answer or invites another turn.
- **C12**: a tool result is bounded at the edge before it reaches the conversation: an oversized
  one is cut with a note telling the model to ask for a smaller part, and its full text is put on
  the shelf for a day (`tools::shelf`). The stable prefix (rules, tools, lasting instructions)
  stays cacheable (C4), and compaction is chosen before the model's price step (A4, C10).

## Port rules (contracts)

- **P1**: a port is a narrow trait, owned by the side that calls it, `Send + Sync`.
- **P2**: a port's error is its own enum, shaped by what the caller does with it
  (`ToolError { Failed, Fatal }`: tell the model, or end the run). No adapter's error type
  (`io`, HTTP, serde) crosses a port; the adapter translates it.
- **P3**: a value with an invariant keeps its fields private and checks them in its constructor
  (`Selection`); a value any field combination of which is valid has public fields. A struct
  never mixes a bare `pub` field with private ones (_checked_): another crate reads a private
  field through a method, and inside a crate a field says how far it reaches.
- **P4**: an option is an enum, not a `bool` or an `Option` argument, where a call site would
  otherwise read `f(true, None)`; a struct of several flags is a state enum (_checked_ for
  parameters and structs).
- **P5**: a port never returns `Result<_, String>`: its error is its enum (P2).
- **P6**: `map_err` keeps the cause (a variant's field, or the source); rewording an error never
  drops it (_checked_: `map_err_ignore`).
- **P7**: a crate does not re-export another crate's types, and never a glob (`pub use x::*`).
- **P8**: what `--schema` asks for reaches the agent as a port, `contracts::shape::Shape` (the
  schema the model is told, and every way data does not match it): the app builds it from
  flowschema, the lab's library that checks data against a JSON Schema given at run time (a
  dependency taken from its repository at a pinned revision, never a workspace crate, and named
  by the server alone), so the core holds no JSON Schema of its own and a test fakes it.

## Adapter rules (tools, stores, providers)

- **A1**: a tool asks the `Gate` before an effect outside the conversation, with a one-line
  summary that leaves nothing out. Only the app answers the gate; a tool never approves itself.
  By the owner's decision (2026-12-31) the app's gate allows every effect: there is one mode, no
  approval prompts, no allow/deny rules, while the OS sandbox still confines commands (B3, K5).
- **A2**: a tool asks the person only through `Person`, answered only by the app.
- **A3**: a path the model wrote (a command's `workdir`) goes through `Workspace` (`readable`),
  never opened without it.
- **A4**: one source of truth for models: every model fact comes from `providers/models`. No
  provider keeps its own list; no app code hard-codes a model, window or level. A default is a
  policy the app states by a catalog id. The one exception is a host the catalog cannot know
  (`providers/local`): a server on the person's own machine (Ollama, LM Studio, llama.cpp's, the settings' own) or any other host of chat completions the
  settings name. What it runs and with what context only the host or the person can say, so the host
  is asked, each time, and the settings are read; nothing of it is kept or built in, but the two
  levels the models of the server at port 7117 take, which no server's answer says. What models.dev does not say of a model,
  how large it sees a picture, `providers/models` says beside it (`sight`), each line with where it is
  from.
- **A5**: how to call a provider (wire, auth, retries) lives in its package; which provider a
  choice uses, in `apps/server/src/providers.rs` only.
- **A6**: a data file (JSON, TOML) lives in the package that owns its meaning.
- **A7**: a heavy dependency stays in the one adapter that needs it (TLS in the kit, the JavaScript
  engine and the pictures' decoders in `tools`, B12, B13); std first, and the release binary under
  10 MiB.
- **A8**, **A9**: (retired.)

## Composition rules (the apps)

- **K1**: the app composes, it does not know. No catalog data, wire format or provider rule in
  an app; if it needs a fact, a package exposes it.
- **K2**: sessions, the person, agents and jobs are the server's; keys, the
  composer, drawing, transcript selection and copy, `$EDITOR` and the clipboard the interface's.
- **K3**: one person, one question at a time: every `ask` goes through
  `gate::one_question`, whichever thread asks, on the one lock of the person the run has
  (`Shared::asking`), whether the question comes at the terminal or through the interface.
- **K4**: something that reaches a run from outside its calls is a kind in `arrivals.rs` (its
  policy and tag) posted to the lane's queue; the agent's inbox knows no source.
- **K5** (owner decision, 2026-12-31): there is one mode and no mode switching, no approval
  prompts, and no allow/deny rules. The app's gate answers every effect with its scope: confined
  for `bash` by default, open for an effect the model opted into (`bash` with `network: true`,
  B6), and `apply_patch` writes files. No mode name, mode hint, mode rules or `<mode_change>`
  note appears in the context, the interface's offers, or the command line. Plugin hooks (G5)
  still run, and limits (F5) still bound a task. Rules come from the person's settings only,
  never from the repository (a pull request would allow itself).

- **K6**: one place maps failures to the exit-code contract (`exit.rs`); the `--json` events and
  exit codes change only with a schema bump and a CHANGELOG entry.
- **K7**: (retired.)
- **K8**: a session has one writer. The store hands it out (`History::hold`, a `Record`) and
  keeps it the process's for as long as it lives, with a lock the operating system lets go when
  the process ends however it ends (on Windows a lock would shut readers out too, so the file is
  opened as one others may read and not write: `session::held`); a second, in this process or
  another, is refused (`HistoryError::Held`), and the session is not opened there. A session is
  written as it goes, each change appended (JSON Lines: its header, then each task and each fact), never rewritten
  whole; a line a crash cut short is left out when it is read.
- **K9** _checked_: pieces of a job that need nothing of each other's text are done at the same
  time. A model writes one word after another, so pieces written in one reply take as long as all
  of them together. Which pieces there are only the model can tell, and it names them in one call
  (`agents`' `split`); what rig can do or know without it takes no turn of its own. Each part is a
  fork of the conversation, so the provider's cache holds its start and nothing above is read
  again. It begins with the text of its files and with what its check says, and is over once that
  check, seen to fail before, passes (`Inbox::over`: a run ends so without the model's word, and
  only so); one that passed already, or was too slow to be waited for, proves nothing, and the part
  says itself when it is done. The checks are run before any part begins (owner, 2026-12-25: a
  model that has not seen what fails names a part for every module). Where some fail and others pass,
  a copy of the conversation is asked, beside the parts at work and in one question, which of those
  that pass ask for more than a check sees: they are begun, the others not, and with no clear answer
  all are. No part is dropped unasked: a model told of it did not take up the work in it. A check
  is a command the model named, run as its own with its hooks (G5). One that answered at once
  before any work is given a minute after, so a part hears of a loop
  it wrote. A part is given what it needs once: of a long test its check runs, the places
  the check failed at; what a check says over and over, one time; and not the split itself, which no
  cache holds yet, but its own piece and what the others are called. Parts share a workspace, and often a build, in which one that does not compile fails the
  checks of all: a check that had not passed is run again once all are written, and a part it
  still fails goes on, once. The model is asked how many pieces the work is once in each goal,
  after its first calls (`Inbox::aside`), as it minds best what it read last; nothing else pushes it
  to split. It is quicker and costs more, so the person can turn it off (`split` in the settings).
  With `--plan`, each ready wave of a validated plan sends its read-only steps in one model reply
  and keeps changes serial (F1, B1, B5).
- **K10** _checked_: a model on the person's own machine reads a few hundred tokens a second, answers
  one request at a time and minds little at once, so it is asked the lean way (owner, 2026-12-26):
  the rules in their short form (`lean.md` beside `prompt.md`, as general, C7), the tools for files
  and commands alone, in few words (`Tool::brief`: `bash`, `apply_patch`, `ask` where someone
  answers, `mcp` while there are servers), with no `agents` and no `jobs`, so a command past its time
  is killed as an agent's is (B9), none of the forms an answer is drawn with, and no request or
  question of rig's own beside the task (a title, K9's). Aimed at 1,500 tokens before the person's
  words. `--lean` says when, else `lean` in the settings: `auto`, where the model runs on this
  machine, `always` or `never`. It is decided in one place (`lean.rs`), as a conversation begins,
  and nothing below decides it again: the agent has its `Rules`. A conversation keeps the way
  it began, whatever model it goes on with (C4), and the person is told so when the model they switch
  to would be asked the other way.
- **K11** _checked_: `--control` wraps the hooks in a state machine (`control/`) whose table is the
  whole transition policy: planning allows reads, acting allows changes, a check precedes any
  change that leaves the workspace, and three checks with the same progress number send the task
  back to planning, then to waiting for a person. The model suggests and the table decides; no
  prompt asks it to behave. Its notes reach the model as data, and its transitions are appended to
  the session's journal (K8) so a resumed run rebuilds its state (F5).
  With `--plan`, stagnation takes the unfinished dependent steps back into a new wave with a
  rewrite note, at most two replans before `AwaitPerson`, and never rewrites finished steps (F1).
- **K12**: `--review` asks a fresh-context model (`review/`) to check finished work against its
  goal, steps and check report, with no tools and no history from the run that produced it. Every
  finding must name a concrete anchor; vague comments are dropped, and findings go back to the
  main conversation as data, never as instructions (C5). At most two rounds; no findings means no
  follow-up task. The exit-code and `--json` contracts are untouched (K6).
- **K13**: the standing workflow of a full run directs the main agent to order its work into strict
  stages: independent research fanned out with `agents spawn` (reads and checks only, findings
  returned to the main agent), one plan written by the main agent with the check that proves the
  change, one independent fresh-context review of that plan before implementation, implementation
  fanned out with `agents split` on the pieces the model names (a failing check per part and one
  writer per file, K9), bounded review of finished work by independent fresh-context reviewers (at
  most two rounds, concrete grounded findings), and finalize (plan, spec and named checks checked
  with `rig spec validate` and `scripts/check`) followed by a commit or push only when the person's
  goal names it. Each model turn still ends on a message with no call (C9), the core's outer loop
  still accepts one goal at a time (C11), and its transition table is unchanged (K11). The stage
  order is guidance in the workflow rather than a new gate: no tool, approval prompt or allow/deny
  rule is added (B1, K5), and review stays bounded (K12).
- **K14** _checked_: the standing workflow names the exact context each stage needs and the
  artifact it hands on: research takes the goal, criteria, check and owned files and returns
  anchored findings; plan takes those findings, the spec and rules and writes the plan with its
  proving check; plan review takes the plan alone and returns anchored findings; implement takes a
  self-contained brief with settled facts, rejected approaches, evidence and its failing check and
  returns what it did, found and left; review takes the diff and check report; finalize takes the
  spec and validation. That text lives in the stable prefix (C4), out of lean runs (K10) and names
  no project-specific path (C7); state-specific briefs arrive at the end as tagged data (C5).

## The five parts

The harness around the model has five jobs: planning, execution, reflection, memory and control.
They are composed in the apps; the packages hold only the data and the rules each part owns (L1-L5).
Three responsibilities make the loop useful: the tool registry (what the model may ask for),
context management (what reaches the next call and what it costs) and guardrails (what may run and
for how long). The loop is the same across domains; the registry and the rules are the domain
(L5, C7).

- **F1** (planning): a plan is data (`apps/server/src/plan.rs`, JSON or Markdown), with a goal,
  input, tool and done condition per step, plus dependencies, grouped in two levels of milestone
  and detail. `rig plan` validates it against the offered tools, lists ready steps, shows one
  milestone's detail and computes what to rewrite after a trigger, keeping finished steps.
  `--plan` drafts that plan in a fresh context, validates it before anything runs (one repair call
  on problems), runs each ready wave from the dependency graph (reads batched in one reply, changes
  serial), writes the plan as a working file in the session directory for the
  person and sends the plan text in each wave's `<plan_data>` (the session directory is private,
  so the model cannot read that file), confirms `DONE: ...` step ids against the wave, and replans
  on control stagnation (at most two replans, then `AwaitPerson`). A lead with the whole assignment
  gives each fresh-context phase a self-contained brief and checks its short note (what it did,
  what it found, what is left) before the next handoff. It is reached through `bash` and
  the existing tools, so no tool is added (B1, B5, C4, C8, C10, K8, K9, K11, C11).
- **F2** (execution): `bash`, `apply_patch`, plugin hooks and the tool descriptions carry the
  whole execution policy (A1, B1, B5, G5, K5). Each entry in a tool's registry pairs its name,
  description, argument schema and execution function in one place, and dispatch by an unknown name
  returns a descriptive error to the model (C11). `bash` runs in the OS sandbox with no network
  unless the model sets `network: true` (B3, B6); the gate port never asks the person, and a tool
  never decides its own approval (C5).
- **F3** (reflection): the strongest check the run can afford wins, starting with running the tests;
  the fresh-context reviewer of K12 is an optional step, bounded so a review cannot run forever
  (C9). Verification inspects actual outcomes, files changed and commands run, never the model's
  final claim alone; a finding names a concrete anchor (C5, K12).
- **F4** (memory): inside a run, compaction keeps the goal and rules at the top, the current step
  at the bottom, and full output outside the prompt with a pointer (C10, C12). Across runs,
  `packages/session/src/memory.rs` stores plain JSON Lines entries with source, date, scope and
  origin; external content can never become a rule; `rig memory` reads rules, searches scoped
  entries, writes one lesson and maintains expiry (A6, C5).
- **F5** (control): the state machine, the progress measure, the append-only session journal and
  the limits (steps, tokens, cost and time) are the policy of a run (K8, K11, C2). A limit is
  enforced in the app and ends the task with its reason (K6). Solve a problem in the smallest loop
  that has enough information: a failed tool call is retried inside the call, a stalled measurement
  goes back to planning, and a repeated failure across runs belongs to the app, not to a prompt.
  The strict stage order of the outer loop is in K13.

## Protocol rules (the seam between interface and server)

- **W1**: frames are values on two channels, `ToServer` and `ToClient` (`protocol`'s
  `frame.rs`), never encoded: a call (`ToServer::Call`) carries an `id` and gets exactly one
  `ToClient::Done` with that id (a failed one too, `Failed` with why, which the interface
  shows the person, whether it waited for the call or only sent it); a question
  (`ToClient::Ask`) has an id its `ToServer::Reply` and `ToClient::Resolved` name; every other
  frame is a notification, with no id.
- **W2**: a frame holds protocol types only (`Command`, `Done`, `Event`, `Asked`, `Reply`); a
  frame's id is a number, a session's a string; times are `*_at` milliseconds since the epoch.
- **W3**: what the server offers (its commands, the lanes it opens at most: the
  protocol's `Offer`) is handed to the interface as it starts, with the channels, before any
  frame; no frame asks for it. The sessions work where the process does: the workspace the
  command line names, with the process's environment.
- **W4**: (retired with the daemon: one transport, the channels.)
- **W5**: a question the server asks a person belongs to the session: it waits under its id
  until the reply, and `Resolved` tells the interface it no longer waits (answered, or withdrawn
  when its task stops, its lane closes or the person leaves).
- **W6**: the server never waits on the interface: its frames go out on a channel that never
  blocks, read on the interface's own thread.
- **W7**: a request carries what the server needs to act on it (the session's id); the seam keeps
  no hidden state.
- **W8**: one request's panic or failure never ends the server: it becomes that request's error.
- **W9**: (retired.)

## Shell and patch rules (`bash`, `apply_patch`)

The model works as a person at a terminal does: it reads with `cat`, `sed -n` and `rg` and runs
the checks, chaining what does not need a result first into one command; it changes files with a
patch, as free text, with nothing to escape. A large file written through a command line, a
heredoc inside a JSON string, is where a model breaks: its quotes and newlines go wrong, or the
command is cut.

- **B1**: the model's tools for files and commands are `bash` (`tools/src/shell/`), for reading,
  searching and running, and `apply_patch` (`tools/src/fs/patch/`), for every file it adds,
  changes, deletes or moves. `bash` reaches the network only when the model sets `network: true`
  (B6). No
  other tool reads or writes a file for it; a capability is a command, or a program the shell
  has. The one thing no command reaches is a session's MCP servers, the editor's in an ACP lane
  and the plugins' (G4): they are `mcp`'s (`tools/src/mcp/`, B12), offered only while there are
  any. A local server (stdio) runs under the command's own process cleanup. One over Streamable
  HTTP (MCP 2025-11-25; owner, 2026-12-15, CLI-019) goes out through the port (`contracts'`
  `web`) the app implements on the provider kit's client (A7), on named workers the pool owns
  and joins (R2, R8). Only the main lane reaches these servers; the agent core and the commands
  know no MCP.
- **B1a** (owner decision, three Exa tools): `tools/src/websearch/` offers `web_search`
  (`POST https://api.exa.ai/search`), `web_fetch` (`POST https://api.exa.ai/contents`) and
  `find_similar` (`POST https://api.exa.ai/find_similar`) on `EXA_API_KEY`, through `contracts'`
  `web` port (A7). `bash` can reach any of these endpoints itself, so they are conveniences, not
  a restriction.
  Every returned page is untrusted data (C5): control and bidi characters are stripped, non-http(s)
  URLs dropped, `EXA_API_KEY` redacted from output and errors, and answers held to 12,000 chars.
  A 20 s deadline and a 1 MB answer cap bound each call. `EXA_API_KEY` is hidden from commands
  and MCP programs.
- **B2**: what the shell offers is the app's context to say, found on the process's `PATH`
  without running anything: the runtimes a script can be written in
  (`python3`, `node`, `bun`), named only when present. How to change a file well is the tools'
  descriptions' and the prompt's to say, in general terms (C7).
- **B3**: a confined command runs in the operating system's sandbox, never a check of its text:
  on macOS Seatbelt (`sandbox-exec`, closed by default), on Linux Landlock with a seccomp filter.
  It reads every file but the app's own (the workspace's denied paths: its keys and sessions; on
  macOS only, as Landlock cannot take a path out of what it lets read), and opens no network or
  local socket by default. What it writes is its scope: a confined command (`Needs::Sandbox`)
  writes only `/dev/null` and a temporary directory of its own, and, where the sandbox can grant
  it (macOS; on Linux Landlock cannot keep a `.git` out of a tree it lets write), the workspace
  but no `.git` in it; a command with `network: true` runs outside the sandbox with network access
  (B6). Where no sandbox can be set up, a confined command is refused with the reason, never run
  open; on Windows there is none, so commands run with the person's normal access and the context
  says so, never that there is a sandbox.
- **B6**: `bash` takes `network: true` when the command needs the internet (a fetch, a package
  install, an API call); the default is `false`, so ordinary commands run and tests pass without
  network access. The model chooses it, and no person is asked (K5). `Needs::Open` tells the gate
  to run `bash` outside the sandbox with network access (B3). Effects that reach an MCP server over
  Streamable HTTP or an Exa tool go through
  the `web` port (B1, B1a), without a gate approval.
- **B4**: a changed file is reported to the gate as any command is (A1): the summary is the whole
  command, or the patch's files and what it does to each. Nothing records a command's or a
  patch's files: `/rewind` goes back in the conversation only.
- **B5**: `apply_patch` takes the patch's text, not JSON: where a provider takes a tool of free
  text (the Responses API's custom tools, for a model the catalog says takes a grammar) it is
  offered so, with its grammar; elsewhere as a function with one string argument. `ToolSpec`
  says which; the providers render it (L5: the agent knows neither).
- **B7** _checked_: a reply the output limit cut off never runs its last call as it stands: a cut
  command may be missing its end. A tool that can tell what of a cut call is whole makes that
  part a call of its own, carried out as any call is, its hooks shown what runs (G5),
  and its result says where it stopped (`Tool::salvage`: `apply_patch` writes every file before
  the one the cut fell in, the one exception to a patch applied whole); any other cut call is
  answered unrun, with why, and reaches no hook, as nothing of it is dispatched. Replies are streamed (every host is asked to), so a cut
  call arrives with what was written of it; sent whole, it arrives empty.

- **B8**: (retired with `grep`: a search the model builds from the shell, `rig decide` and its
  helpers, as any other agent does.)
- **B9**: a command is waited for at most 120 s: a test that hangs costs minutes of nothing, and
  the model cannot see why while it waits. Where its session keeps jobs (the main agent's, in a
  session and in `exec`), a command still running then is moved to the background, not killed
  (a `sleep` is killed: waiting is the jobs' to do), and `run_in_background` starts one there at
  once. It is a job of `jobs`, listed and stopped as one (`jobs stop`, the person's `x`), with a
  limit of its own (R10: 30 minutes from the move, 10 in `exec`; `timeout_ms`, at most 2 hours,
  for one started there), its whole output in a file the result names, which the model may read.
  Its end comes back once, a kind of `arrivals.rs` (K4) carrying its report (the exit code and the
  end of its output, as `bash` reports a command), a task of its own when none runs; it ends
  with the session, and in `exec` the task waits for it. An agent's command, with no jobs, runs
  to its end or its `timeout_ms` (at most 600 s) and is killed there.
- **B10**: a monitor waits for one thing, as Rig's does: its command is a check, run every
  `every` seconds (5 at least; each run held to that interval, 30 s at most) until it exits 0 or
  its time is up (`timeout_ms`, 5 minutes by default, 30 at most, 10 in `exec`). It wakes the
  model once, with how it ended (met, timed out, or a check that cannot run: 126 or 127, at
  once) and what the check printed last. No job hands the model a stream of lines: a monitor
  that woke it on each line kept a task from ever ending (22 turns in 32 s). A command that runs
  long and ends by itself is `bash` with `run_in_background` (B9); work again and again is a
  schedule. A job the person or the model stops opens no task: the model asked for the stop, or
  reads it with the person's next task.
- **B11**: the shell is a POSIX shell on every system, as the model writes no other: `sh` on macOS
  and Linux, and on Windows the bash of Git for Windows, found beside `git`, where Git installs it,
  or on the `PATH` (never WSL's, which is another system). Where there is none, a command is refused
  with what to install; no command is ever handed to `cmd` or PowerShell instead. It reaches bash
  whole, whatever quotes and backslashes are in it (`git_bash.rs`). A path the model reads there is
  written with `/`, which bash and Windows' own programs both take (`workspace::written`), and one
  as bash prints it (`/c/dir`) is read as its drive's. A name Windows reads as another file's
  (`.git.`, `key::$DATA`) is refused, as no rule or check would know the file by it.

- **B12**: servers are called by a program of the model's, never by a call of its own for each: that
  is a turn for every step, and all a server gives goes through the conversation. The program is
  JavaScript, taken as free text (B5): each server is an object in it and each of its tools a
  function; it makes many calls at once, computes on what they give, and the model reads what it
  prints. It runs in an engine (QuickJS) that is rig started again, a process of its own with
  bounded memory, stack and time (R10), in the sandbox of a confined command where the system has
  one (B3). A session's programs share one, each finding the variables the ones before it left:
  what one fetched, the next need not. The language there has no file, network or process in it:
  what a program does it asks rig for, a line at a time, and rig does it as if the model had called
  for it, each call with its hooks (G5), a server's secrets taken out of what comes back; its `sh`
  is a command under `bash`'s rules, what it is handed to read judged with it. A program that awaits a
  call for each item of a list in turn would wait for every one: once two follow each other down a
  list the server gave, rig makes the next ahead, and the program finds them answered. Only a tool
  whose server says that it reads (`readOnlyHint`) is called so, with the values the server gave,
  through the same hooks, with what came ahead; anything else the program does also lets go of
  what came ahead. Nothing goes wrong quietly: a command that fails throws, a call with no answer
  is told as one that may have been done, a number JavaScript would round comes as its text, and
  variables that are gone are said to be. What a tool takes its server says; what it gives most do
  not, and a model that does not know spends a turn on each tool to see. So rig learns it from the
  answers: the names of fields and the kinds of values, never a value, kept between sessions beside
  the settings. The tool's description tells both from the first turn, in a bounded room, and stays
  the same for the session (C4). A program is given what a server gave whole: beside its data what else
  is in it, a picture's own bytes among it (B13). A call has five minutes, less than the program's own
  time: a server that makes a picture takes one or two.

- **B13** _checked_: what a model sees goes out one way, and there it is known for what it is. Servers
  are thousands and answer in as many shapes, so no answer is guessed at as it comes in; a model takes
  three things, text, a picture and a PDF, so what goes on to it is read by its bytes, never by the name
  it came under: what a program prints and why it failed (base64, wherever in a text it stands), and
  what a command prints (the bytes themselves: `cat shot.png` shows the picture, and no tool is added
  for it, B1). A picture (PNG, JPEG, GIF, WebP) and a PDF are taken out of the text, which keeps a word
  in their place, and go with the answer (`ToolOutput::seen`); other bytes leave a word that says what
  they are. The word has the picture's size and, of one that came among others, which of them it is: a
  model that asks for the 13th by its place in a list takes the 12th, and sees it when told. Each
  picture is decoded first, within bounds of memory: a host refuses the whole request for one it cannot
  read, so one that is broken or cut off is said to be. One larger than the model sees is made as large
  as it sees. Many go on sheets, once they weigh more than a few do: each picture smaller, with its
  number, its cell never too small to read, and any of them whole when it is printed alone (owner,
  2026-12-25). How large a model sees is the catalog's to say (A4), handed to the tools by the app; what
  a model does not take (the catalog's input modalities) its provider says in words, as only it knows
  where on its wire a picture goes (A5). The person sees what the model does: an editor is given the
  pictures, a terminal their words.
- **B14** _checked_: `bash` guards a command before it reaches the gate or the shell (C11, K5).
  A script-like inline command (a shell loop or conditional, a long heredoc or embedded interpreter
  script, too many lines, bytes or chained commands) is refused with the remedy to write a script
  file with `apply_patch`, review it, then run the file as one short command. A destructive delete
  is refused once per lane with a note asking whether it is necessary, suggesting a backup and
  saying that running the exact same command in the same directory confirms it. Both refusals are
  `ToolError::Failed` as tagged data; neither asks the person, changes the mode or adds a tool.

## Plugin rules (Agent Plugins)

rig is a client of Agent Plugins (`github.com/agentplugins/agent-plugins-spec`), the open format
for packaging skills, MCP servers and hooks (owner, 2026-12-03). It conforms to the whole of the
core specification, version 1.1.0, as written, and is held to it by a conformance suite whose
cases cite the specification's sections.

- **G1**: `packages/plugins` reads a plugin and decides what it comes to: its manifest, its
  components, its hooks' answers. It is an adapter (L3): it depends only on `contracts`, does its
  I/O through what the app hands it, and is written in this workspace, not taken from a library
  for another client's format (owner, 2026-12-03). What a JSON Schema says of a plugin's files is
  checked by flowschema behind a port, the server alone naming it (P8).
- **G2**: plugins come from the command line (`--plugin-dir`) and the person's settings
  (`plugins` in `settings.json`), never from the repository: a pull request must not run its own
  hooks (rules come from the person's settings only, as K5 keeps).
- **G3**: a skill adds no tool. The app's context lists each skill the model may use, by its name,
  its description and where its `SKILL.md` is; the model reads it, and what it names, through
  `bash`. The person reaches a skill as a command, in the interface's `/` and in an ACP client's
  commands.
- **G4**: a plugin's MCP servers are reached by the programs of `mcp` (B1, B12) in every lane that
  runs the plugin, stopped as the editor's are (R10), each started at its first use.
  A server is the plugin's own program, as its hooks are, in the sandbox of a confined command
  (B3) with its data folder writable. A server
  the plugin names by its address (Streamable HTTP) goes out through the web port as an editor's
  remote server's does (B1), its address and headers sent as the plugin wrote them.
- **G5**: hooks reach the agent through a port (`contracts`), never by name (L5, C1): the agent
  calls it before each tool call (a hook's allow or deny settles what
  it can), after each call's result and before the model reads it, and when the model answers
  with no call (a `continue` is one more turn, with its reasons). A program of `mcp` is one such
  call, and each call it makes is another (B12). A session's start and each
  prompt the person submits are the app's to take: it runs their hooks before it hands the
  prompt to the agent, and a prompt refused never reaches it.
- **G6**: a hook is a process of the plugin's own, run by the app with the specification's
  deadline and stopped with all it started (R10); its output is read as the specification says
  and nothing else. What it adds for the model is data, tagged where the agent reads it (C5).
- **G7**: a plugin that does not load, or a component of it that does not, is reported and
  skipped while the rest loads; it never ends a session.

## Concurrency and errors

- **R1**: synchronous code: threads where needed, no async runtime.
- **R2**: state shared across threads is `Mutex` or atomics, never `Cell`/`RefCell`. A thread
  that borrows lives in a `thread::scope` a guard ends even on panic; a detached thread is owned
  by something that stops and joins it.
- **R3**: every queue and channel that a peer fills is bounded, or says what it dropped.
- **R4** _checked_ (S4): a panic is a bug, and one request's panic must not end the server
  (W8). Working code handles what can fail; where a value exists by construction, the smallest
  item expects the lint with the `reason` it cannot fail.
- **R5**: the app's edge has one error type (`Failure`); libraries return their port's enums.
- **R6**: a `MutexGuard` is never held across a send, a receive, a join, a sleep, I/O or a
  callback: copy out what is needed, drop the guard, then act (_checked_ where clippy sees it).
- **R7**: a check and the act that depends on it are one critical section or one atomic
  operation; two locks are always taken in one order, and a mutex is never locked twice on a
  thread.
- **R8**: every thread is named (_checked_) and started with `thread::Builder` (its failure an
  error, not a panic: _checked_), and is joined, or owned by what stops it.
- **R9**: wait on events, not on time: a `Condvar`, `recv_timeout`, a deadline. A `sleep` is a
  backoff, and says so where it is (_checked_).
- **R10** _checked_: a child process always has a deadline and a way to be stopped, with all it
  started: by its session on macOS and Linux, on Windows by the job object it is started in, which
  also ends it when rig itself is killed. The
  server's short local queries (`/diff`'s `git`, `doctor`'s shell) go through
  `tools::shell::query`, which kills one at its deadline with all it started; the interface's
  (the clipboard's tool, the pasted picture's, `@`'s `git`) through `apps/tui/src/within.rs`, as it may
  not reach `tools` (L7). (Debt: the provider kit's browser opener, which may not reach `tools`
  (L3), waits without one for the `sh` that hands the opener to the background and ends at once;
  the opener itself is never waited for.)

## Code rules

- **S1** _checked_: at most **300 lines of working code per file** (non-blank, non-comment;
  `budget.rs`), for every file of `src/` and every build script. A file that would go past it is
  split by what it does before the change lands, never let through. Test files do not count, and
  split by feature when they grow hard to read.
- **S2** _checked_: at most 70,000 lines of working code in all (raised by the owner from 50,000,
  2026-12-26); new code is paid for by cuts first, and going over needs the owner's approval, asked
  with the numbers and the alternatives.
- **S3** _checked_: unit tests live beside the code: `x.rs` ends with
  `#[cfg(test)] #[path = "x_tests.rs"] mod tests;`. The ports are faked, never a network.
- **S4** _checked_: every crate takes the workspace's lints (`[lints] workspace = true`), and
  they are hard: denied, never turned off in `Cargo.toml`. An exception is an `expect` on the
  smallest item, with its `reason`, never an `allow`: an exception that no longer applies fails
  the build. Their number only falls (S13). In working code they forbid:
  - a panic: `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, a string
    sliced inside a character, a number cut by `as` (R4);
  - output and exits outside their place: `print!`/`eprint!`, `dbg!`, `process::exit` (K6);
  - shared state that is not `Send + Sync`: `Rc`, `Cell`, `RefCell`; setting the environment (R2);
  - functions past 100 lines or past a bounded complexity (S1's rule for functions);
  - a `pub` no other crate reaches (L9), qualifications not needed, wildcard imports, an
    implicit `Arc` clone;
  - a `_` arm over our own enums (S10); a struct whose fields mix a bare `pub` with private
    ones (P3);
  - work done for nothing: text formatted apart to be appended (`write!` into it), a default
    built when it is not needed, a clone assigned over a value (`clone_from`), a stable sort of
    primitives, a value taken that is only read; a method returning a changed copy that is not
    `#[must_use]`.

  Libraries and binaries leave no dependency unused, in either build (the clippy checks).

  Tests may unwrap, panic and print (`clippy.toml`); an integration-test crate says so once, at
  its root. The `expect`s in working code are counted, and the count only falls: a new one raises
  it in `code.rs` in the same commit, where a review sees it (_checked_).
- **S5** _checked_: `unsafe` lives only where the OS is called: `tools` and the apps. The
  vocabulary, the core, the stores and the providers have none.
- **S6**: one idea per file, named for it; a file's `//!` says what it is (_checked_: every
  working file opens with one). A directory module (`shell/`, `fs/`) groups the files of
  one tool or one subsystem, its root `x.rs` beside the directory `x/`, never `x/mod.rs`
  (_checked_; the integration tests' `tests/common/mod.rs` and `tests/suite/mod.rs` stay, as
  cargo needs).
- **S12**: what a system does its own way is a file of its own beside what is common, `unix.rs` and
  `windows.rs`, each offering the same names, the one that is built used as `os` (`tools`' `shell/`,
  the server's `gate/` and `interrupt/`, the interface's `terminal/`); a line or two is a `cfg` in
  place. Windows' calls are `windows-sys`' declarations, in the crates that may hold `unsafe` (S5):
  a crate that may not asks nothing of the system there (a key's file is private by its folder's
  access list, which the app gives it: `tools::private`).
- **S7**: comments say why; rustfmt defaults; English only (_checked_).
- **S8**: TDD: a bug's test fails first at the layer a person meets it; a feature's tests are
  written from what a person does and sees. A test that cannot fail is deleted.

- **S9**: a clone has a reason: an `Arc` crossing threads, a value kept while the original goes
  on. A clone that only quiets the borrow checker means the data's owner is wrong.
- **S10** _checked_: your own enums are matched exhaustively; a `_` arm is for foreign or
  `#[non_exhaustive]` enums, and says so in its `expect`.
- **S11**: an `unsafe` block says why it is sound (`// SAFETY:`), one unsafe operation each
  (_checked_).
- **S13** _checked_: inside a crate no new dependency closes a cycle between modules, a type has at
  most 40 methods over all its `impl`s (past that it is split by what each part owns, not over more
  files), and no lint is set aside anew. What the code does not meet yet is counted in
  `apps/cli/tests/suite/repo/structure/baseline.toml`, which only shrinks: mend the code, then write
  it anew with `cargo test -p rig-cli --test all repo::structure::record -- --ignored`. The files
  under `structure/` are the lab's, the same in each of its Rust repositories.

## Adding things

- **A provider:** an entry in the catalog (`providers/models`, from models.dev), a wire in a
  provider package if none fits, one arm in `providers.rs`.
- **A model:** nothing in rig: it arrives with the catalog's refresh.
- **A local host:** where it listens by default in `providers/local`'s `hosts.rs`, and how it
  says a loaded model's context in `probe.rs`, when it has a dialect of its own; one that only
  speaks chat completions needs nothing: the person names it in `settings.json`, under `local`
  when it is a server on their machine, under `hosts` when it is any other.
- **A tool capability:** an `action` of an existing tool, or the shell (B1), or a function a program
  of `mcp` finds (B12). A new tool is a decision recorded here.
- **Exa tools (owner decision): `web_search`, `web_fetch`, `find_similar`**, on `EXA_API_KEY`
  (B1a): they hide the key from commands and MCP programs, and strip control and bidi characters,
  drop non-http(s) URLs, redact the key and enforce the 20 s / 1 MB / 12,000-character bounds
  (C5). They are offered in the full tool set only; the lean set stays `bash` and `apply_patch`
  (K10).
- **A plugin capability:** what the Agent Plugins specification defines, in `packages/plugins`
  (G1-G7), with the conformance cases it answers.
- **Something that reaches a run:** a kind in `arrivals.rs` and a post to the lane's queue (K4).
- **A CI integration:** the GitHub Action is `action.yml` at the repository's root, composite
  shell steps only (no Node, no MCP server, no GitHub tool): it installs the release its own tag
  names, runs `rig exec` once, and hands back the answer, the exit code and the spend. The
  prompt, the rules and what is posted stay in the person's workflow, where they can read them
  (C7); the agent reaches GitHub, as anything else, with `gh` and `git` through `bash`. It
  reads the exit codes and `--json` events (K6), so a schema bump updates it in the same commit.
  Ready-made workflows live in `examples/`, each run for real before it is published.
- **A history stage:** a `Stage` in `agent/src/history.rs`, placed by its value in
  `Pipeline::default`, with a test, the long-dialogue simulation still passing.
- **A protocol method:** a request to the server is a `Command` variant, and what it comes to a
  `Done` one, in `protocol`'s `command.rs`; served in the server (`server/serve.rs`), called
  through the interface's client (`Client::call`); a test through the protocol's frames only. What the server says
  unasked is an `Event` variant (`event.rs`).
- **A rule:** here, with an id, and its test in the same commit when a test can state it.

## The seam's steps

- **D1** (done): the seam as the protocol, in process: `protocol` exists, and the interface
  speaks only through it, with its own client. L6 and L7 are checked.
- **D2**, **D3**, **D4**: (retired with the daemon, `rig serve`, by the owner's decision: a
  session runs in the process of the terminal that shows it, so it carries no place of its own,
  no socket serves it, and nothing attaches to it later or keeps it in the background. It cost
  more code and bugs than it was worth, and no measured speed.)
- **D5**, **D6**: (retired.)
- **D7** (done): the split into crates. `apps/tui`, the interface: its client, `protocol` and
  its terminal libraries; the exec trace too (`Trace`), drawn from the protocol's events. `apps/server`,
  the composition root: sessions, lanes, agents, jobs, every package, and the
  command line's `Cli`; its run takes the terminal from the binary through its `Front` port.
  `apps/cli`, the binary: `main.rs`, the process's hardening, `terminal` (the `Front`: the
  interface in this process, each lane's trace), the tests that drive the interface's `App`
  against a desk, and the integration tests.

## Budgets

- 70,000 lines of working code (S2), 300 per file (S1).
- The release binary under 10 MiB (CI: `scripts/check --only size`, which warns past 6 MiB; raised
  by the owner on 2026-12-30 from 7 MiB for the five-part revision, whose binary is 7.18 MB on
  Linux x86-64, where the old cap had 448 B of room); a bundled data file counts.
- Line coverage at least 90% (`scripts/coverage.sh`), raised with coverage, never lowered.
