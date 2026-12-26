---
id: TASK-10
title: Label interactive transcript output with XML-style tags
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-26T04:11:49Z'
updated_date: '2026-12-26T04:35:19Z'
labels: []
dependencies: []
ordinal: 7000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The interactive transcript prints raw command output after Observation:, so the owner cannot tell where each output block starts and ends or which action produced it. Add explicit XML-style source, output, and return-code boundaries to session transcripts while preserving the native JSON tool messages.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Interactive bash observations identify the source command, output body, and return code with explicit XML-style tags, including empty and multiline output.
- [x] #2 Tagged output preserves redaction, sanitization, head-cap elision, offload paths, and exception details.
- [x] #3 Unit and CLI integration tests cover tagged output and preserve the no-transcript behavior of rig run.
- [x] #4 Project knowledge and the changelog describe the tagged transcript, and cargo test plus cargo build --release --locked pass.
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
## Goal and scope

Add human-readable XML-style boundaries to bash observations in interactive `rig` and `rig chat` transcripts. Each result will identify its source command, output head, and return code so the owner can distinguish command output from assistant text and associate multi-action steps correctly.

Default decisions: print `<returncode>N</returncode>` for every tagged bash result, including zero and negative values. This tag replaces the conditional `[exit code: N]` line rather than duplicating it. Use `<command>`, `<output>`, and `<returncode>` as human-readable boundaries, not machine-parseable XML. Tag bash observations only. Subagent, skipped, background, and format-error rendering stays unchanged. Native model tool messages remain JSON. Do not add a field to `EnvOutput`. The existing `$ <command>` step line stays unchanged, so the source command also appears inside its result block. `docs/design.md` is on the sensitive-path list and stays outside this change; file an observation for its owner-read wording update before commit.

## Display contract

Keep the `Observation:` header, then emit this block style with opening and closing tags on their own lines:

```text
Observation:
<command>
printf 'hi\n'
</command>
<output>
hi
</output>
<returncode>0</returncode>
```

Empty output renders `<output>` followed immediately by `</output>` on the next line. Multiline output keeps its newlines. When the head lacks a trailing newline, the renderer adds one structural newline before `</output>`. The cap applies to the redacted output before any tags are added. Elision and offload notes stay outside `<output>` in their existing order and wording. `<returncode>` occupies the old exit-code note's slot. A nonempty exception keeps the existing `[exception: <info>]` line after the return code. Tags themselves are not color-painted.

If the positional action is missing, is not bash, or the detail is not `ObservationDetail::Bash`, use the legacy untagged body renderer. Never invent an empty `<command>` label. In particular, a skipped bash action keeps its existing skipped rendering.

## Implementation Plan

1. Rewrite the old conditional-exit-code pins in `src/transcript.rs` (`observation_shows_exit_code_only_when_nonzero`) and `tests/cli.rs` (`chat_transcript_shows_exit_code_only_when_nonzero`) to the always-print `<returncode>` contract. Add failing full-string and CLI assertions for the example above, empty output, multiline output, a missing trailing newline, negative return codes, and two distinct bash actions in one assistant step with distinct outputs and return codes. Extend the existing tagged elision/offload, exception, sanitization, and redaction tests, including both redaction and sanitization of the source command. Add a skipped-bash assertion proving that block stays untagged and retain the `rig run` no-transcript guard. Run the targeted tests and confirm they fail because the tags are absent.
2. Thread the existing `actions` slice from `Agent::append_observations` through `Transcript::print_observations` into `observation_text`. Resolve each output with the same positional `actions.get(index)` mapping used by `format_observation_messages`. Put tagged bash rendering in a small dedicated helper called only for a bash action paired with `ObservationDetail::Bash`; keep the legacy renderer for every fallback and non-bash case. Preserve redaction, sanitization, the 10000-byte head cap, elision, offload, and exception behavior. Leave model-facing JSON unchanged.
3. Update `docs/knowledge.md` and `CHANGELOG.md` with the exact tagged display contract and the replaced exit-code line. Confirm `observations/20261226T041931Z-update-sensitive-design-transcript-wording-after-task-10.md` tracks the sensitive `docs/design.md` wording follow-up. Run targeted tests, full `cargo test`, `cargo build --release --locked`, `target/release/rig check-plan TASK-10`, and diff/read-back checks.

Done when: export PATH="$HOME/.cargo/bin:$PATH"; cargo test && cargo build --release --locked && target/release/rig check-plan TASK-10

### Graph

```rig-graph
A | files=src/agent.rs,src/transcript.rs,tests/cli.rs,docs/knowledge.md,CHANGELOG.md | waits=none | check=export PATH="$HOME/.cargo/bin:$PATH"; cargo test && cargo build --release --locked | isolation=shared | turns=50
```

Fan-out: one unit, because the action-to-output mapping, rendering, and their tests form one behavior with no disjoint file unit.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Renumbered from TASK-7 to TASK-10 during the rebase onto origin/main 61d5b5a to avoid the upstream loop-reset TASK-7. Evidence below was produced under the old ID; the untracked .rig/ ledger history was not rewritten.

Plan review evidence: round 1 spec changes-needed (8 turns), taste changes-needed (10 turns), uiux changes-needed (17 reported tool turns); round 2 spec clean (3 turns; 11 total), taste clean (4 turns; 14 total), uiux clean (2 turns; 19 reported tool turns total). No timed-out commands. Named Vibe child reviews have no rig-role JSON cost or trajectory fields; wall-clock minutes UNVERIFIED. Round-1 must-fix findings were fixed in the round-2 plan; the round-2 spec minor about duplicate observation wording was fixed before approval.

Code review round 1: spec clean (10 turns), taste clean with two minors (14 turns), uiux clean with one color-test minor (5 turns), docs clean with one changelog minor (13 turns), test changes-needed (15 turns) for legacy-path coverage, cap-before-sanitize coverage, and missing release/plan evidence. Correction round: test clean (3 turns), taste clean (4 turns), uiux clean (4 turns), docs clean (4 turns). No timed-out commands; wall-clock minutes UNVERIFIED. Named Vibe children provide no rig-role JSON cost or trajectory fields. Fixed the color test, legacy and cap-order tests, changelog annotation, and exception duplication. Orchestrator waived the format-only minor: README names cargo test/build, the repo has extensive pre-existing rustfmt drift, and a formatter write would change unrelated code. Main session ran sequential cargo test (259 passed, 18 suites), cargo build --release --locked, and target/release/rig check-plan TASK-7, all exit 0.

Verification evidence: cargo test exit 0, 259 passed across 18 suites with no failed suites; cargo build --release --locked exit 0; target/release/rig check-plan TASK-7 exit 0; focused transcript run exit 0 with 18 unit and 5 CLI tests; git diff --check exit 0; ASCII check covered 7 changed/new files with 0 non-ASCII lines; target/release/rig observe check exit 0 with 2 files. Release-binary local smoke used two fake HTTP requests on 127.0.0.1 and exited 0: two actions in step 1 kept distinct command/output/returncode blocks (first/3 and empty true/0), and step 2 printed a third returncode. Not covered: no real-TTY visual capture beyond the exact ANSI renderer test; literal tag-like command output can still resemble a boundary by design; sensitive docs/design.md wording remains tracked in observations/20261226T041931Z-update-sensitive-design-transcript-wording-after-task-10.md. Outside this change: cargo fmt -- --check exits 1 on pre-existing repo-wide formatting drift, and one concurrent reviewer run hit tests/subagent.rs:336 before the worker populated controls; sequential full and isolated runs pass, and the unchanged queue-notify-return path permits that scheduling race.

Retrospective: filed observations/20261226T043454Z-repository-wide-rustfmt-check-reports-pre-existing-drift.md and observations/20261226T043454Z-background-launch-assertion-can-read-controls-before-worker.md beside the earlier sensitive-design observation. The pre-existing TASK-6 prune-race observation remains untouched. Automatic upgrade gate: no entry is eligible now; TASK-6 needs runtime behavior, design.md is sensitive, repo-wide formatting is not one focused edit, and the subagent interleaving lacks a reliable reproduction. Dispatch was skipped because the main session wrote the single unit.

Phases: plan -> plan-review -> plan -> plan-review -> proceed -> invariants -> review -> verify
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Interactive bash observations now print tagged source commands, output bodies, and return codes with positional action mapping; legacy fallbacks and native JSON tool messages are unchanged. Added unit and CLI coverage for multi-action association, empty and multiline output, cap/sanitize ordering, redaction, color, and legacy behavior, and updated project knowledge and the changelog. Verified 259 tests across 18 suites, the locked release build, plan gate, diff and ASCII checks, observation validation, and a release-binary two-action smoke. Three open observations track the sensitive docs/design.md wording, pre-existing rustfmt drift, and the unrelated subagent timing assertion. No real-TTY visual capture was available.
<!-- SECTION:FINAL_SUMMARY:END -->
