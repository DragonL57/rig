---
id: TASK-5
title: >-
  Show mini-swe-agent style live transcript in interactive sessions and diagnose
  invalid UTF-8 input bytes
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-25T14:22:12Z'
updated_date: '2026-12-25T18:15:50Z'
labels: []
dependencies: []
ordinal: 5000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Session-mode turns print a live transcript: per assistant step a rule line, a rig (step N, $cost): header, the assistant text and one line per action, then one Observation: block per executed action; background subagent results print under Background: and format-error feedback prints verbatim under its own Tool call error: heading.
- [x] #2 ANSI colors appear only when stdout is a terminal when the session opens; piped stdout prints the same transcript with no escape bytes; rig run and subagent runs print no transcript.
- [x] #3 Every printed string is redacted through Model::redact; observation bodies use the same 10000-byte head cap as the model view (cap applied to the redacted text before sanitizing) with elision note, offload path, nonzero exit-code line, and exception line.
- [x] #4 Invalid UTF-8 input prints the warning naming the 0-based byte offset and first invalid byte hex; lossy decode and session-continue behavior are unchanged.
- [x] #5 src/transcript.rs unit tests and tests/cli.rs integration tests cover the transcript, the no-ANSI piped case, the kept stats block, and the new warning message; all existing tests pass with only the two intended warning-message assertion updates.
- [x] #6 docs/knowledge.md, docs/design.md, and CHANGELOG.md are updated; cargo test and cargo build --release --locked pass; target/release/rig check-plan TASK-5 exits 0.
- [x] #7 Printed transcript text is sanitized: ESC renders as a visible marker, newlines and tabs are kept, other control bytes are dropped, and no raw escape byte reaches the terminal even when a command prints escape sequences.
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
## Goal and scope

Two owner-reported items in the interactive session (`rig` terminal mode and `rig chat`):

1. Show the agent's work live, formatted like the classic default mini-swe-agent console: per step a rule line, a `rig (step N, $cost):` header, the assistant's text and commands, then an `Observation:` block with the command output. Today a turn prints only `working...` and the end-of-turn stats block, so the steps are invisible unless the owner reads `trajectory.json`.
2. Make the invalid-UTF-8 input warning diagnostic: name the byte offset and hex value of the first invalid byte so the owner can see what their terminal actually sent.

The end-of-turn stats block (`exit:`, `submission:`, `steps:`, `cost_usd:`, `cache_hit:`, `trajectory:`) stays unchanged; the owner picked "live transcript plus stats" over replacing it.

### Diagnosis recorded for item 2 (evidence, not a guess)

The warning is honest; rig is not the source of the bad bytes. The owner's session trajectories store the received lines as `h�ow �are you` (two invalid bytes) and `can you search the �web ?` (one invalid byte), while the first line of every session (`hi`) is clean. `repl_loop` reads raw bytes with `read_until(b'\n')` and only warns when `std::str::from_utf8` fails. Model bash commands run with `stdin(Stdio::null())` and piped stdout/stderr (`src/env.rs`), so nothing rig runs can write bytes into the owner's terminal input. The bytes arrive invalid from the Windows Terminal to WSL input path (host `thelong-win`, WSL Ubuntu 26.04, locale `C.UTF-8`); typical causes are pasted Windows-1252 text (smart quotes, non-breaking spaces), an IME or AltGr layout emitting legacy codepage bytes, or type-ahead while a turn prints. The owner can capture the exact bytes with `read -r l; printf '%s' "$l" | od -An -tx1`. The rig-side change is the diagnostic message, not a behavior fix; the lossy decode and session-continue behavior stay as they are.

### Interpretation and defaults (round 2, after plan review)

- Transcript scope: session mode only. `Agent::set_session_mode(true)` (already called by `roles::open_agent` for `rig` terminal sessions and `rig chat`) enables the transcript, so `src/roles.rs` and `src/cli.rs` are not touched. `rig run` one-shot runs and every subagent child keep `session_mode = false` and print no transcript.
- Color gate: ANSI colors only when `std::io::stdout().is_terminal()` at the moment `set_session_mode(true)` runs. Piped stdout prints the same transcript with no escape bytes, so scripted `rig chat` output stays machine-readable and integration tests can assert on it. The probe inside `set_session_mode` is a deliberate choice recorded in `docs/design.md` (passing the flag from `roles::open_agent` would touch the sensitive `src/roles.rs`); session-mode tests in `tests/agent_loop.rs` will print plain transcripts into captured test output, which is harmless.
- Step header: `rig (step {n}, ${cost:.6}):` where `n` is the per-turn step counter and cost is the session-cumulative `cost_usd` after that step's message is accounted. Six decimals matches the stats block's `cost_usd: %.6` (one number format per screen, uiux finding); `docs/knowledge.md` documents that step numbers reset each turn while cost accumulates.
- Rule line: width = terminal width from `libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, ...)` when stdout is a terminal, fallback 80 columns when piped or the ioctl fails (libc is already a dependency, used in `src/env.rs` and `src/workflow.rs`; uiux finding corrected the earlier no-width-API claim). ASCII `-` characters only (the contract bans non-ASCII in a new file).
- Action lines under the header: bash prints `$ {command}`; `Agent` prints `Agent({subagent_type}) {description}`; `get_subagent_result` prints `get_subagent_result({agent_id})`; `steer_subagent` prints `steer_subagent({agent_id})`. The assistant's text content prints above the action lines when non-empty.
- Observation blocks: one `Observation:` header per executed action, then the body from `EnvOutput` only (the actions parameter is dropped from the display call, taste finding). Bodies are head-capped at the same 10,000-byte `OFFLOAD_THRESHOLD_BYTES` head cap the model sees (`truncate_head`, made `pub(crate)` in `src/model.rs`), followed by `[... {n} chars elided]` when elided, `[full output: {path}]` when offloaded, `[exit code: {n}]` when a bash returncode is nonzero, and `[exception: {info}]` when exception_info is non-empty. Subagent and skipped outputs print their text with the same head cap.
- Sanitization (uiux must-fix): every printed untrusted string (assistant content, command lines, observation bodies, notification text, format-error content) passes through `transcript::sanitize`: `\n` and `\t` are kept, ESC renders as the visible two-character marker `^[`, other C0 controls, DEL, and C1 (U+0080..=U+009F) are dropped, and each printed body ends with a newline before any note line. This keeps command output from clearing or retitling the owner's terminal and keeps the no-raw-escape-byte invariant true even when a command prints escape sequences.
- Other conversation messages: background subagent results print under a `Background:` header formatted by the transcript from `&[Notification]` (agent id, name, role, exit status, steps, cost, head-capped submission) — no duplicated `Background subagent results:` heading and no model-facing hint line (uiux finding). Format-error feedback prints verbatim sanitized with no added header; its own first line `Tool call error:` is the heading (uiux finding). Compaction prints nothing (harness-internal, not a conversation message).
- Colors follow mini's classic scheme because the owner asked for mini-compatible output: agent step header red bold (`\x1b[1;31m`), `Observation:`/`Background:` green bold (`\x1b[1;32m`), reset `\x1b[0m`. Recorded choice against the ui playbook's status-color convention; the owner can ask for a different scheme.
- Redaction happens once, in the agent: every string is redacted through `Model::redact` before being handed to the transcript, which takes already-redacted `&str` (no redact parameter, no double redaction; taste finding). `append_notifications` redacts its text once and passes the same redacted text to `Message::user` and the transcript.
- State invariant: `Agent` keeps `session_mode: bool` and `transcript: Option<Transcript>` with a one-line comment stating `transcript` is `Some` exactly when `session_mode` is true (taste finding); `set_session_mode` sets both.
- UTF-8 warning: `rig: input contained invalid UTF-8 at byte {offset} (0x{byte:02x}); invalid bytes replaced` on stderr, where `offset` is `Utf8Error::valid_up_to()` (0-based byte offset into the raw line including the trailing newline) and `byte` is the first invalid byte at that offset, lowercase two-digit hex. `valid_up_to()` is always below the line length when decoding fails, so the index is safe. Lossy decode, slash-command dispatch on the lossy line, and real-I/O-error behavior are unchanged.
- No new decision record: this extends decision-7's interactive mode; the output-style choices are recorded here and in `docs/knowledge.md`.
- Rejected review finding, recorded: renaming or dropping `working...` (uiux minor) — the line covers the whole turn including command execution, so `waiting for model...` would be inaccurate, and dropping it leaves no feedback during the first model call.
- Plan-review gap, reported as a run defect: spec-reviewer returned no verdict — round 1 hit the 12-turn budget (LimitsExceeded) and round 2 hit the doubled 24-turn budget (LimitsExceeded); per the review playbook a second increase is a budget stop, so no third launch was made. Taste-reviewer and uiux-reviewer verdicts were received and applied (below).
- Defaults for reviewer user decisions: keep the mini-compatible colors, the 6-decimal cost, and the terminal-width ASCII rule unless a reviewer names a concrete defect; record any chosen alternative in the task notes.
- Out of scope: a transcript for `rig run`, a spinner, compaction notices, new slash commands, config flags for the transcript, silencing the UTF-8 warning, fixing the owner's terminal input path, sanitizing the pre-existing `submission:` stats line (pre-existing behavior, noted for a separate task), push or release.

### Product sketch

- User and job: the owner runs `rig` interactively in a terminal against their configured model and wants to watch what the agent did each step, the way mini-swe-agent's classic console shows it.
- Current workaround: read `.rig/runs/<id>/trajectory.json` after the turn to see commands and outputs.
- Smallest end-to-end outcome: a two-turn session prints each step's rule, header, commands, and observation outputs as they happen, then the unchanged stats block.
- Non-goals: listed in out of scope above.
- Success signal: the owner sees commands and outputs live; piped `rig chat` output contains no ANSI escapes and keeps the stats lines scripts parse today.
- Failure path: a model or env error mid-turn leaves the steps printed so far, then `rig: <error>` on stderr and the stats block with the real exit status.

### Architecture sketch (corrected edges, taste must-fix)

- New component `transcript` in `src/transcript.rs`, owned by the agent layer. Crate-public surface: `Transcript::new(color: bool)`, text-building methods that return `String` (`step_text`, `observation_text`, `background_text`) with thin print wrappers, and the free function `sanitize(&str) -> String`. Formatting returns text so unit tests can assert on it without capturing process stdout (taste must-fix).
- Dependency direction: `agent -> transcript`, `transcript -> model` (reuses `truncate_head` and `OFFLOAD_THRESHOLD_BYTES`), `transcript -> message` (types), `transcript -> subagent` (`Notification`). Acyclic: `model`, `message`, and `subagent` never import `agent` or `transcript` (`docs/design.md` edge list updated in U3). `transcript` never imports `env`, `roles`, `interactive`, or `cli`; redaction stays in `agent`.
- Data flow: model message -> `handle_assistant_message` accounts step/cost, prints the step block BEFORE `self.messages.push(message)` (borrow before move, taste must-fix), then pushes -> actions execute -> `append_observations` pushes tool messages and prints their views. Trajectory storage is untouched; the transcript is a pure side output.
- Rejected simpler options: printing from `interactive.rs` after each turn (not live; `run_loop` is monolithic); printing inside `model.rs` (the model layer must stay I/O-free); a listener/callback abstraction (single caller, speculative generality).

### Design sketch (call sites as they will read, corrected)

```rust
// src/agent.rs, in handle_assistant_message, before the push:
if let Some(transcript) = &self.transcript {
    transcript.print_step(step, self.cost_usd, &message, &actions);
}
self.messages.push(message);
// src/agent.rs, in append_observations after messages.extend(...):
if let Some(transcript) = &self.transcript {
    transcript.print_observations(outputs);
}
// src/agent.rs, set_session_mode:
self.session_mode = enabled;
self.transcript = enabled.then(|| Transcript::new(std::io::stdout().is_terminal()));
// invariant comment on the two fields: transcript is Some exactly when session_mode is true
```

```rust
// src/transcript.rs (sketch)
pub struct Transcript { color: bool }
pub fn sanitize(text: &str) -> String;
impl Transcript {
    pub fn new(color: bool) -> Self;
    pub fn step_text(&self, step: u32, cost_usd: f64, message: &Message, actions: &[Action]) -> String;
    pub fn observation_text(&self, output: &EnvOutput) -> String;
    pub fn background_text(&self, notifications: &[Notification]) -> String;
    pub fn print_step(&self, step: u32, cost_usd: f64, message: &Message, actions: &[Action]);
    pub fn print_observations(&self, outputs: &[EnvOutput]);
    pub fn print_background(&self, notifications: &[Notification]);
    pub fn print_format_error(&self, content: &str); // verbatim sanitized, no added header
}
```

All strings handed to these methods are already redacted by the agent; the transcript sanitizes and formats.

### Interface sketch (what the owner sees, color shown as plain text here)

```
rig> hi
working...
--------------------------------------------------------------------------------
rig (step 1, $0.001313):
$ pwd; ls -la /home/thelong | head -40

Observation:
/home/thelong
total 196
...

--------------------------------------------------------------------------------
rig (step 2, $0.002600):
$ printf 'COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT\nHi...'

Observation:
Hi. Nothing to do yet: /home/thelong is not a git repository...

exit: Submitted
submission: Hi. Nothing to do yet: ...
steps: 2
cost_usd: 0.002600
cache_hit: 91.8% (45696/49761 prompt tokens)
trajectory: /home/thelong/.rig/runs/<id>/trajectory.json
```

### Test invariants (written as failing tests before the implementation)

- When a session turn runs one bash step, stdout shows, in order: the rule line, `rig (step 1, $`, `$ <command>`, `Observation:`, the command output, then the stats block lines.
- When stdout is piped, no byte `0x1b` appears anywhere in session output, even when a command prints escape sequences (sanitization invariant).
- When a command emits `\x1b[2J`, the transcript shows the visible marker `^[[2J` and no raw escape byte.
- When a bash command exits nonzero, its observation block contains `[exit code: N]`; when it exits 0, the block has no exit-code line.
- When an output exceeds 10,000 bytes, the block shows the head plus `[... N chars elided]` and `[full output: <path>]`.
- When stdin line bytes are invalid UTF-8 with the first bad byte at offset k, stderr contains `rig: input contained invalid UTF-8 at byte k (0xhh); invalid bytes replaced` and the session keeps running the lossy line.
- When `rig run` (one-shot) runs, no rule line or `rig (step` header appears in stdout.
- Unit level (src/transcript.rs tests): header text with and without color, action line rendering for each of the four tool kinds, elision note exactly at the 10,000-byte boundary, ANSI absent when color is off, sanitize keeps `\n`/`\t`, renders ESC visibly, and drops other control bytes.

### Graph

```rig-graph
U1 | files=src/transcript.rs,src/lib.rs,src/model.rs | waits=none | check=cargo test --lib | isolation=shared | turns=40
U2 | files=src/agent.rs,src/interactive.rs,tests/cli.rs | waits=U1 | check=cargo test --test cli | isolation=shared | turns=60
U3 | files=docs/knowledge.md,docs/design.md,CHANGELOG.md | waits=U2 | check=python3 -I -c "from pathlib import Path; req={'docs/knowledge.md':['rig (step','Observation:','Background:','at byte','invalid UTF-8'],'docs/design.md':['transcript','session-mode printer'],'CHANGELOG.md':['TASK-5']}; texts={f:Path(f).read_text() for f in req}; assert all(all(s in texts[f] for s in ss) for f,ss in req.items()); print('docs readback ok')" | isolation=shared | turns=30
```

Fan-out: U1 first; U2 after U1; U3 after U2. Serial because U2 compiles against U1's `Transcript` and U3 documents the landed behavior; the main session writes all units itself (dispatch skip noted at the review mark) because the units are strict layers of one behavior and this session's native subagent tool is read-only.

Done when: `cargo test` passes, `cargo build --release --locked` succeeds, `target/release/rig check-plan TASK-5` exits 0, and the U3 docs read-back passes. Evidence (not a deterministic gate): a live two-turn `rig chat` on a terminal shows the colored transcript plus the stats block, and a piped `rig chat` shows the plain transcript with no ANSI bytes.

Note: U3 touches the sensitive path `docs/design.md`; per `harness/HARNESS.md` the commit waits for the owner's own read of that diff. `src/cli.rs` and `src/roles.rs` are deliberately not touched. U3 also amends the `docs/design.md` boundary sentence that currently says printing happens in `cli` so it names `transcript` as the session-mode printer (taste finding).
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Code review round (native subagents, 8 reviewers in 2 batches under the 400-line cap): rev-a-spec clean (2 minors fixed: module doc reworded to the redact-closure design; head cap now applies to the redacted text before sanitizing so live head and elision match the model view), rev-a-taste clean (4 minors fixed: with_width made private, action_line/body_text are free functions, doc comment; double redaction of output.output accepted as known - idempotent replace matching the repo's redact-at-every-boundary pattern), rev-a-test changes-needed (must-fix fixed: redaction test now drives every text method through a marking closure; minors fixed: exactly-at-cap and multi-byte straddle cases, full-string order test, background cost format and over-cap submission, DEL in sanitize fixture), rev-a-uiux clean (3 minors fixed: cap order, multi-line Background submissions flattened, rule width probed at every step), rev-b-spec clean (AC#1 reworded to the settled verbatim format-error behavior; its skipped-action doc minor REJECTED with evidence: pending_manager returns None in session mode so deferred-submit skipped observations never print a transcript), rev-b-taste clean (rule-width minor fixed by the per-step probe; bytes[offset] safety confirmed by its probe), rev-b-test changes-needed (must-fix fixed: body assertions now use body-only strings - real-newline span and post-Observation anchor - and the rule assertion is whole-line equality), rev-b-docs changes-needed (must-fix fixed: TASK-4 changelog bullet now quotes the new warning format; minors fixed: transcript added to the knowledge.md module list, four doc parentheticals now state newlines and tabs are kept, cli.rs row reworded). Records reconciliation: the round-2 plan note saying the transcript takes already-redacted strings is superseded - the implemented design passes raw strings plus a Model::redact closure per the redact_json convention, and the module doc now says so.

Verification evidence (2026-12-25): cargo test 253 passed 0 failed across three consecutive full runs (18 suites, includes 13 transcript unit tests and 4 new cli tests); cargo build --release --locked ok with 0 warnings; target/release/rig check-plan TASK-5 exit 0; docs read-back ok; git diff --check ok; ASCII-only check ok on all changed files. Live: piped two-step rig chat printed the plain transcript (80-column rule, rig (step N, $cost): headers, $ command lines, Observation: blocks) plus the unchanged stats block; pty run via script -qec printed the colored transcript (red bold step header, green bold Observation:) plus stats; corrupted-slash run printed the new warning at byte 3 (0xff). Review cost record: plan review round 1 spec LimitsExceeded at 12 turns ($0.015), round 2 spec LimitsExceeded at 24 turns ($0.226, budget stop, no verdict - reported as a run defect), taste round 2 clean at 24 turns ($0.133), uiux round 2 clean at 24 turns ($0.143); code review round used 8 native subagents (no rig role spend) in 2 batches, all verdicts clean after one fix round with correction checks. Wall-clock: plan review about 75 minutes, code review about 40 minutes including the fix round.

Phases: plan -> plan-review -> plan -> plan-review -> proceed -> invariants -> review -> dispatch -> review -> verify
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Added a mini-swe-agent classic live transcript to interactive sessions through the new src/transcript.rs module (agent -> transcript -> model/message/subagent, acyclic): per assistant step a rule line (terminal width probed at every step via libc::ioctl, 80-column fallback), a rig (step N, $cost): header (red bold on a terminal, plain when piped; per-turn step, session-cumulative six-decimal cost), the assistant text and one line per action, then one Observation: block per executed action with the 10,000-byte head cap applied to the redacted text (matching the model view) plus elision, offload, exit-code, and exception notes; Background: lines from Notification structs with flattened multi-line submissions; format-error feedback verbatim. Every printed string is redacted through Model::redact and sanitized (ESC renders as ^[, newlines and tabs kept, other control bytes drop). The invalid-UTF-8 stdin warning now names the 0-based byte offset and first invalid byte hex. rig run and subagent children print no transcript; the stats block is unchanged. Verified: cargo test 253 passed 0 failed (three consecutive runs), release build 0 warnings, check-plan exit 0, docs read-back, live piped and pty runs. Review: 8 native subagent reviewers in 2 batches, all clean after one fix round with clean correction checks; spec plan review returned no verdict (two budget stops, reported). Risks: rule width on non-80 terminals and Background: lines verified by unit tests only, not live. Follow-ups: file an observation for the parallel rig role run-directory prune race discovered during this task.
<!-- SECTION:FINAL_SUMMARY:END -->
