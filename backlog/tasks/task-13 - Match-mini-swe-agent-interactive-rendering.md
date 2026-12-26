---
id: TASK-13
title: Match mini-swe-agent interactive rendering
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-26T15:08:44Z'
updated_date: '2026-12-26T15:31:53Z'
labels: []
dependencies: []
priority: medium
type: enhancement
ordinal: 11000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Make interactive rig sessions easier to read using the original mini-swe-agent CLI rendering concept. Sources: https://github.com/SWE-agent/mini-swe-agent/blob/main/src/minisweagent/agents/interactive.py and https://github.com/Textualize/rich/blob/master/rich/default_styles.py. Use clear section rules, partial bold-red step headers, bold-green labels, bright-green rules, and bold-yellow prompts. Preserve XML tags, six-decimal costs, plain piped output, one-shot and role output, model JSON, and the rig info subcommand. No version bump or reinstall is included.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Colored terminal output uses partial bold-red step fields, bold-green Observation, Background, and Run info labels with plain colons, bright-green U+2500 rules, and bold-yellow prompts; banner, help command names, and clear-status text use the same green section style; piped output keeps ASCII rules and contains no ANSI bytes.
- [x] #2 Assistant prose, actions, observations, and per-turn statistics have explicit blank-line or rule separations, with statistics under Run info and indented multiline submission continuations; XML tags, rig info, one-shot output, and role output remain unchanged.
- [x] #3 Focused unit and CLI tests plus an actual PTY smoke verify colored and plain rendering, and cargo test --locked plus cargo build --release --locked pass.
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
```text
Goal: Make interactive rig output follow the original mini-swe-agent rendering concept with clear parts and readable run information.
Scope: Restyle interactive transcript, prompts, and per-turn stats while preserving plain piped output and every non-interactive contract.
Requirements: TASK-13 acceptance criteria 1-3; keep XML tags, six-decimal costs, rig info, one-shot and role output, and model JSON unchanged.
Files: src/transcript.rs: shared style tokens, rules, step and observation rendering plus tests; src/interactive.rs: REPL styles, separated session outcome plus tests; tests/cli.rs: piped integration coverage; docs/knowledge.md: rendering contract; CHANGELOG.md: TASK-13 entry; backlog/tasks/task-13 - Match-mini-swe-agent-interactive-rendering.md: CLI-managed record.
Units and waits: A stays in the main session; failing tests -> shared renderers -> docs -> global and PTY verification because the style tokens and outcome contract cross file boundaries.
Routed playbooks: product.md, ui.md, security.md, testing.md, parallel.md, review.md, docs.md, writing.md, observations.md; verify-app was assessed and its browser driver cannot express ANSI terminal byte streams, so project tests and a PTY smoke own that evidence.
Defaults: follow the rendering concept rather than clone upstream text; keep six-decimal costs and XML tags; color only when stdout is a terminal; plain output keeps ASCII rules; add no config variable, dependency, version bump, or reinstall.
Out of scope: rig info, src/cli.rs, src/roles.rs, docs/design.md, every other sensitive path, one-shot and role rendering, model JSON, new dependencies, and release steps.
Risks: untrusted bodies must stay redacted, sanitized, and unpainted; Unicode rules are color-only; multiline submissions need clear continuations; the known subagent timing flake may require one diagnosed rerun.
Checks: focused tests fail before and pass after the renderers, full locked tests and build pass, actual PTY output contains the expected ANSI and piped output contains none, and the sensitive-path diff stays empty.
```

Product and interface sketch:

- User and job: the owner reads a live interactive turn to distinguish model prose, commands, command results, and run statistics.
- Current workaround: scan adjacent plain-text blocks and an unseparated stats tail.
- Smallest outcome: one interactive turn with distinct step, observation, and `Run info` sections, plus an equivalent readable plain turn when piped.
- Non-goals: changing `rig info`, one-shot or role output, model messages, XML tag content, cost precision, or release version.
- Success signal: an actual PTY turn shows the original palette and clear section boundaries; the same turn piped remains readable and ANSI-free.
- Failure path: nonterminal output keeps the plain ASCII renderer; redaction, sanitization, and existing error text remain in place.
- Style tokens name jobs: `ASSISTANT` and `ASSISTANT_BOLD` for red step fields, `SECTION` for bold-green labels, `SEPARATOR` for bright-green rules, `PROMPT` for bold-yellow prompts, and `RESET`. Body text stays neutral. Text labels carry meaning without color.
- The owner-requested mini-swe-agent palette deliberately repeats green rules and labels across sections instead of using one accent once or twice. One blank line separates prose from actions and major blocks; XML tag lines stay adjacent. Rules use terminal width with an 80-column fallback. Browser and HIG checks are not applicable to this terminal surface and remain UNVERIFIED.

Security sketch:

- Trust boundary: model text and local command output cross into the owner's terminal. The existing model redaction closure owns secret removal, and `transcript::sanitize` owns ESC and control-byte handling. CLI input stays on its existing owner-controlled path.
- Protected asset and sink: terminal integrity and API-key confidentiality at stdout/stderr. Only static labels, prompts, and rules are painted; untrusted transcript bodies stay unpainted. No new file, network, permission, or secret path is added.
- Negative path: existing secret-marker and ESC/C0 tests must keep secrets redacted and raw escapes out of terminal output, while piped output remains ANSI-free. Submission and trajectory values keep their existing non-interactive rendering.

1. Add the rendering invariants first. Rewrite the three old byte-exact pins in `src/transcript.rs` for the whole-header paint, colon-inside-green, and missing prose/action blank line; do not leave contradictory assertions beside new tests. Cover the partial bold-red header, plain-colon green labels, bright-green U+2500 rules only in color mode, and prose/action separation. Add `src/interactive.rs` tests for byte-compatible one-shot output, a separated plain `Run info` block, indented multiline submissions, and colored labels. Extend `tests/cli.rs` to require separate step and run-info rules while preserving piped no-ANSI output and existing tags. Run the focused tests and confirm they fail for the missing rendering.
2. In `src/transcript.rs`, replace hue-named constants with job-named tokens from the verified Rich probe. Share painting, terminal width, and rule rendering with `src/interactive.rs`. Build the step header from red normal and bold-red segments, keep body text plain, put the colons outside the green style for exactly `Observation:`, `Background:`, and the new `Run info:` label, and insert one blank line between nonempty assistant prose and actions. Plain mode keeps ASCII hyphen rules and current text except the new separations.
3. In `src/interactive.rs`, style only the interactive banner, `>` prompt, `working...`, help command names, and clear-status text with the shared tokens. Refactor outcome rendering through one helper so existing `print_outcome` and `print_cache_hit` callers keep their current bytes. Add a session-only path that prints a rule and `Run info:` before the same fields, paints only labels, and indents multiline submission continuations by two spaces. Leave `src/cli.rs` untouched.
4. Update `docs/knowledge.md` and add the `TASK-13` changelog entry with the exact color, separation, plain-mode, and preservation contract. Do not edit `docs/design.md` or any sensitive path; the existing sensitive design-wording observation remains open.
5. Review the whole diff with spec, test, docs, uiux, and security reviewers and consolidate their reports before global verification.
6. Run focused tests, `cargo test --locked`, and `cargo build --release --locked`. Create an ignored `target/TASK-13-pty-smoke.py` with a loopback fake model and a pseudo-terminal, then verify exact ANSI segments and section order in a real `rig chat` turn. Run the same turn piped and verify readable plain output with no ESC bytes. Stop the fake server and keep the evidence logs. Run final global checks including `git diff --check`, `rig observe check`, `backlog doctor`, and an explicit empty diff for every sensitive path. Record evidence, check all acceptance criteria, run the retrospective, and land one local `TASK-13` commit without a version bump, reinstall, tag, or push.

Done when: export PATH="$HOME/.cargo/bin:$PATH"; cargo test --locked transcript::tests && cargo test --locked interactive::tests && cargo test --locked --test cli chat_prints_live_transcript_without_ansi_when_piped && cargo test --locked && cargo build --release --locked && python3 target/TASK-13-pty-smoke.py

### Graph

```rig-graph
A | files=src/transcript.rs,src/interactive.rs,tests/cli.rs,docs/knowledge.md,CHANGELOG.md,backlog/tasks/task-13 - Match-mini-swe-agent-interactive-rendering.md | waits=none | check=export PATH="$HOME/.cargo/bin:$PATH"; cargo test --locked transcript::tests && cargo test --locked interactive::tests && cargo test --locked --test cli chat_prints_live_transcript_without_ansi_when_piped | isolation=shared | turns=50
```

Fan-out: one unit, because shared style tokens and the session outcome contract cross the renderer files and leave no independent disjoint deliverable.

Correction round 1 smoke scope: include /help and /clear in both PTY and piped inputs, assert exact colored help and clear-status segments and ANSI-free plain text, run the PTY at explicit narrow and wide widths, assert step and Run info rule lengths, and retain the 80-column piped assertion.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Plan review: spec-reviewer clean, 9 of 12 turns, approximately 12 minutes, timed-out commands none; named Vibe child completed with submission in this session, cost_usd and trajectory UNVERIFIED, no rig-role JSON. Two minors were fixed by explicitly rewriting the three old byte-exact test pins and naming Observation, Background, and Run info as the labels with plain colons. The wider banner, help-name, and clear-status styling user decision was accepted under the recorded mini-swe-agent concept default; the owner could instead trim those elements to the original acceptance-criterion list. uiux-reviewer reported clean provisional, 14 of 30 turns, timed-out commands none, wall-clock minutes UNVERIFIED, with no findings; its missing-spec-report condition is resolved by the spec clean report now in this session. Named Vibe child cost_usd and trajectory are UNVERIFIED. No must-fix remains. The local Rich probe target/TASK-13-rich-probe.log exits 0 in standard, 256, and truecolor modes with identical ANSI segments. Taste-reviewer was not routed under the Vibe focused-work rule because the plan has no architecture sketch or user-visible code-shape choice.

Orchestrator reordered the plan so diff review precedes full global and PTY verification, matching the six-phase graph. Focused transcript, interactive, and piped CLI tests pass after the renderer edits; one-shot characterization tests pass.

Diff review round 1: the coordinator consolidated five reports into one must-fix, seven minors, and one palette decision. The orchestrator accepted all findings and kept the recorded owner palette; raw submission sanitization is pre-existing and out of scope. Added one-shot multiline, empty-submission, prose-only, and actions-only pins plus the requested docs wording. Focused correction tests pass: 19 transcript and 6 interactive. Full verification remains pending.

Verification: the exact Done-when command exited 0 (target/TASK-13-done-when.log). Focused tests: 19 transcript, 6 interactive, and 1 CLI. Full suite: 301 passed, 0 failed across 19 suites. cargo build --release --locked passed. The loopback PTY smoke passed at colored widths 40 and 100 and piped width 80, checking exact banner, prompt, working, help, clear, step, Observation, Run info, and stats ANSI segments; section order; XML tags; prose/action separation; multiline indentation; and ANSI-free piped output. Evidence: target/TASK-13-pty-smoke-result.json, target/TASK-13-pty-smoke.log, and the raw/normalized logs. rig remains 0.2.0 and rig info works. git diff --check, rig observe check (7 files), rig ledger check, rig check-plan, backlog doctor, and explicit empty sensitive-path/Cargo-manifest diffs all pass; verification logs contain no warnings.

Review round 2: test-reviewer clean, 3/8 turns; docs-reviewer clean, 3/6; spec-reviewer clean, 4/6; review-coordinator turn 2 found no open must-fix or unaccepted minor. Round 1 security-reviewer was clean with one pre-existing submission-sanitization note; round 2 had no production delta. uiux-reviewer was clean provisional, 18/30 turns; its two smoke-scope minors were accepted and are now executed by the PTY/piped smoke. The recorded owner palette decision stays unchanged. Taste-reviewer and performance-reviewer were not routed under the Vibe focused-work dispatch.

Retrospective: one correction round added mutation-effective one-shot multiline, empty-submission, prose-only, and actions-only pins plus exact docs wording. The target-only delta script initially let git apply discover the parent repository and produced an invalid baseline; that attempt was not used, the expected working-file hashes were confirmed, and standalone patch plus six-hash baseline verification produced the reviewed delta. No automatic rule upgrade is needed. Pre-existing raw submission sanitization is recorded at observations/local/20261226T152559Z-sanitize-model-derived-interactive-submission-output.md; the sensitive docs/design.md wording observation remains open. Terminal-theme contrast and light/dark appearance remain UNVERIFIED; byte-level PTY evidence is verified.

Observation gate at handoff: 6 open, 0 parked, 0 unreadable; review due: no. TASK-13 entered the local raw-submission sanitization observation and resolved no entry. The standing automatic-upgrade pass follows the main commit as its own gate. Phases: plan -> plan-review -> build -> review -> verify -> commit
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Interactive sessions now follow the mini-swe-agent section-rendering concept: segmented bold-red step headers, bold-green labels, bright-green U+2500 rules, bold-yellow prompts, separated Run info statistics, and indented multiline submissions. Plain/piped output keeps ASCII rules and no ANSI; XML tags, six-decimal costs, one-shot and role output, model JSON, and rig info are preserved. Verified with 301 locked tests, a release build, and real 40/100-column PTY plus 80-column piped smoke. No version bump or reinstall.
<!-- SECTION:FINAL_SUMMARY:END -->
