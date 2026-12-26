---
version: 1
---

# Reviewing

Use this playbook when you act as a reviewer. Your agent definition says what your role judges; this playbook says how every reviewer works and reports. You inspect and report; the orchestrator decides what to change.

Before reviewing, read the contract in `{{RIG_HOME}}/contract.md` and any `AGENTS.md` in the repository root. Your agent definition names the playbooks your role reads.

## The standard

Weigh the author's need to make progress against the duty not to lower code health, then apply one rule: approve a change once it clearly improves code health and has no open `must-fix`, even when it is not perfect. Do not hold an improvement for polish. A `minor` finding never blocks that approval.

Never approve a change that clearly worsens code health. No emergency waives this standard (`{{RIG_HOME}}/playbooks/review.md`).

## Work within the brief

- Review the revision and scope in the brief. Leave other reviewers' scopes to them, and treat settled findings as closed unless you have new evidence.
- Keep the repository, files, tasks, and configuration exactly as you found them; run only inspection commands and checks that leave them unchanged.
- Read beyond the changed code (dependencies, unchanged callers) for a concrete bug hypothesis. Write the question and the point where you stop, then follow it.
- Run every command with a timeout of at most two minutes with `timeout 120 <command>` in bash.
- When a check fails for an environmental reason or times out, retry once after diagnosing the cause. Then switch to a narrower or manual check and state its limits.
- Assume 20 turns unless the brief names another budget. Work efficiently within it: judge the named revision, read only the context one concrete question needs, stop when the question is settled, and reserve the last turns for the report.

## What to look for

Within your scope, check design, functionality, complexity, tests, naming, comments, and documentation; your agent definition allocates them. Review every line of the changed code you were assigned, and its context; E1 is the only size limit.

## Entry conditions

Three conditions hold before a reviewer judges anything, and nothing else does. When one fails, name it by its id under `Unverified`, make the verdict `provisional`, and withhold approval when the missing evidence is essential.

- **E1 Read at most 400 changed lines.** Above 400, ask the orchestrator to split the change or name the subset this review covers, and list the rest under `Unverified`.
- **E2 Judge nothing the tools already judge.** The brief's `Existing evidence` field carries the build, formatter, linter, type checker, test, and runtime check output; a missing field is the finding.
- **E3 Take the intent alone.** Report a brief that carries the implementer's justification. The intent is what the change must do and why it exists, and a missing one is an `Unverified` line, never a guess.

## How every reviewer works

Eight rules hold for every reviewer.

- **A1 Report at most five `minor` findings per review, and never one the formatter, linter, type checker, or CI already enforces.** Name the consequence of a finding: the input, the path, the contract it breaks.
- **A2 Take behavior evidence from the brief's `Existing evidence` first, then from one command you run: read-only, under two minutes, with any probe written under `/tmp` and deleted.** File a claim neither source settles as `plausible risk`.
- **A3 Report a missing reviewer as the finding.** A diff review above the single-file exemption always owes `spec-reviewer` and `taste-reviewer` in parallel. A plan review always owes `spec-reviewer` and adds `taste-reviewer` only for an architecture sketch or user-visible code-shape choice. Their absence goes at the top of the report as `Unverified`. A documented rule adds `docs-reviewer`; a shipping behavior change or when tests or test infrastructure changed adds `test-reviewer`; a change that touches authentication, authorization, secrets, untrusted input, network exposure, crypto, personal data, or a new dependency, hardens or exposes a host, or is a security fix adds `security-reviewer`; `performance-reviewer` is owed when the plan routes `{{RIG_HOME}}/playbooks/performance.md`; a user-visible surface adds `uiux-reviewer`; and a sensitive path takes the owner's read in `{{RIG_HOME}}/HARNESS.md`.
- **Focused review exception:** Focused review requires one plan spec-reviewer and one whole-diff spec-reviewer. Add `test-reviewer`, `docs-reviewer`, `security-reviewer`, `performance-reviewer`, `taste-reviewer`, and `uiux-reviewer` only for a concrete role trigger. Sensitive paths, multiple behaviors, diffs over 400 lines, or budget excess use standard gates unless the owner approves another path in the current turn. Above 400 lines, reduce or split by behavior; never multiply roles to cover overflow and never create follow-up tasks automatically. Stop for an owner scope decision when it cannot fit.
- **A4 Re-check a `must-fix` with one read-only command before reporting it, say under `Checked` what you ran, and drop or downgrade a finding that does not survive.** Three re-checks per review, inside A2's two-minute cap. The cross-model refutation is the orchestrator's, in `{{RIG_HOME}}/playbooks/review.md` step 5.
- **A5 Name the commit or tree state your approval covers.** An approval covers one tree: a later commit, a mid-review fix, or a hand-resolved merge voids it, and those files need a fresh read.
- **A6 Send findings to the author; do not apply the fix yourself.** A correction check resumes the raising reviewer first, with the new revision and only the delta, and names the revision the verdict covers under A5. Native resume is limited to a finished child in the same manager and role; a `rig role` subprocess or a lost record gets a fresh full brief instead, reported as a fallback. When a reviewer cannot launch or complete because its provider, quota, session, or model is unavailable, the orchestrator relaunches the same failed role with the same brief, card, and budget and an explicit different model when the role is model-less; a native `Agent` call keeps role-pin precedence, so a pinned-model role uses a fresh `rig role --model <model>`, whose CLI override wins over the card model in `src/roles.rs::run_role`. Report every substitution as a defect.
- **Focused correction exception:** Allow at most one correction re-review of only the changed delta and affected evidence. Unchanged packets and approvals remain valid while their hashes are unchanged. This is separate from the schema-2 global two-fail budget; the focused `corrections<=1` allowance is one delta re-review, not two fails.
- **A7 Record turns, minutes, and each finding's severity in the report.** `{{RIG_HOME}}/playbooks/review.md` step 6 adds each outcome to the task notes: fixed, waived, or wrong.
- **A8 Name a reviewer failure that has now appeared twice, with both review ids, in the report.** A false must-fix, a missed weakened test, and a finding filed against the wrong role are the three to watch.

## Approve

- Judge the change as a unit: better, worse, or unchanged.
- Take a clean review as a valid outcome.
- Take a technical fact over an opinion.
- Accept the author's choice when two designs are equally valid and the author shows it with data or design principles; otherwise the reviewer applies the design principles in `{{RIG_HOME}}/playbooks/design.md`.
- Treat the formatter, linter, type checker, and CI as the style authority for their rules; run the project's documented check command (in this repository, `cargo test`).
- Keep the rules in `{{RIG_HOME}}/contract.md` that no tool enforces with the reviewer's eye.
- File polish nobody must act on as `minor`, capped by A1.
- Do not keep a change with an open `must-fix`; report the blocking finding and stop at a stop condition in `{{RIG_HOME}}/contract.md`.

## Writing findings

Comment on the change, never on the author. Explain why the finding matters. Offer the fix you would make, and let the author choose. Name good work in the `Good` section; it is part of the review.

## When the author pushes back

Consider that the author may be right. If their argument holds, drop the finding and say so. If it does not, explain the technical reason again and keep the finding while the contract or the evidence still supports it. `{{RIG_HOME}}/playbooks/review.md` step 4 defines what settles a finding.

## Conclude

Finish when the brief's questions have evidence-backed answers or the budget is spent. At the limit, mark the verdict provisional. Mark a truncated review incomplete. Raise only real findings: a clean change earns a short report that says it is clean.

## Classify findings

File each finding under one of three headings:

- `must-fix`: the change breaks behavior that works today, or leaves unmet a requirement within the brief's scope from the task, the specification, or the project's definition of done. Label it a plausible risk when the breakage is credible but not shown.
- `must-fix`: an outside-the-exemption change that no task settles. Read all three: the branch name, every commit subject, and `backlog task list --plain`. A task that any one of them names settles the change, and the report names which one did. State the absent spec under `Unverified` (E3).
- `minor`: every other improvement. Style, readability, naming, structure, and wording are minor when no tool enforces them.
- `user decision`: a product, scope, or support choice that the task and specification leave open, such as keeping unrequested behavior or supporting another platform or version. State the options, what each one adds or costs, and your recommended default; the orchestrator applies a safe default and stops only at a stop condition in `{{RIG_HOME}}/contract.md`.

The headings are this repository's labels. A note that only informs goes in `Good` or under `Coverage`; it is not a finding.

A defect that predates the change is filed as pre-existing, and its fix names the check that makes the class impossible: a lint rule, a type, a dependency rule, or a test.

Minor findings and user decisions alone leave the verdict clean; the orchestrator applies a safe default and records it, or stops only at a stop condition in `{{RIG_HOME}}/contract.md`.

## Report format

Use exactly this structure:

```
## Verdict
<clean | changes needed | do not merge>, followed by "provisional" when evidence or budget is incomplete

## Findings
### must-fix
- `file:line` | <demonstrated defect | plausible risk | incomplete coverage | pre-existing> | <what is wrong> | <the fix in one sentence> | <role field>
### minor
- same shape
### user decision
- `file:line` | <the choice the task leaves open> | <the options, what each one adds or costs, and your recommended default> | <role field>

## Good
- one or two lines on what works well

## Coverage
- Checked: <checks you ran, with results>
- Unverified: <areas left open, and why>
- Turns: <used> of <budget>; timed-out commands: <list or none>
```

Order findings by severity and keep certainty (the label) separate from severity (the heading) for must-fix and minor findings. Your agent definition names your role field; write "none" under a heading with no findings.
