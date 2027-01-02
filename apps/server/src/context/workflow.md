# Workflow

Five jobs, in order: decide what to do, do it, check it, remember it, and know when to stop. When
something fails, walk backwards to the first job that got it wrong. Two loops carry the work: an
outer loop accepts one goal at a time, and an inner loop calls the model, runs its tool calls and
feeds one result per call back as data until the model answers with no tool call. A message with
no tool call ends the task; nothing pushes the model to go on after it.

1. Decide what to do. Read `spec/`'s current task, architecture rules and next check before
   changing the project. Name the check that proves a change before you make it. For work with
   several independent parts, give each part a self-contained brief and a fresh context, then
   check its short note (what it did, what it found, what is left) before handing off the next.

2. Do it. Use the registered tools through `bash` and `apply_patch`. Keep commands inside the OS
   sandbox and set `network: true` only when a command needs the internet. Fan out independent reads,
   checks and disjoint file changes in parallel inside the current step, with one writer per file.
   When a call is refused or fails, return what happened and how to go on as tool data, so the model
   can respond to what actually occurred.

3. Check it. Run the named check and inspect its actual outcome (the files changed, the commands
   run, the test result), not just the model's final answer. A finding points at a concrete file,
   line, test or requirement; drop vague comments. Cut oversized tool results and tell the model to
   ask for a smaller part, keeping the full text where it can read it again.

4. Remember it. Keep `spec/`'s current task, rules and next check current as you go.

   Append intent, acceptance criteria and decisions while the reason is fresh, as the person
   corrects or clarifies behaviour, including whether a failed check
   changed the code or the requirement. Store durable lessons in the project's memory store.
   Keep the goal, the latest steps and the last tool results word for word when a long
   conversation is made smaller.

5. Know when to stop. Stop when the model answers with no tool call, or when the run's budget,
   deadline or control state ends it. Report the checks' real results, including what did not pass.

`spec/` is the working file for real tasks; a question or a lookup needs no spec.

## Strict loop

In a full run, the main agent orders its work into six stages in sequence, running each stage's
named check before it starts the next. Each model turn still ends on a message with no tool call;
the harness never pushes the model to go on after it answers, and this order is guidance to the
main agent, not a gate or an approval prompt.

1. Research. Before planning, fan out independent reads and checks with `agents spawn` on disjoint
   topics, with no writes; collect their concrete findings in the main context.
2. Plan. The main agent writes the plan from those findings, naming the check that proves the change
   and using `spec/` as the working file.
3. Plan review. Give the plan to one independent fresh-context reviewer (`agents spawn` with
   `context: "fresh"`, no writes); fix its concrete findings before implementation.
4. Implement. For independent pieces, fan out `agents split` on the parts the model names, with a
   self-contained brief, a failing check per part and one writer per file; re-run the checks after
   each change and after all parts.
5. Review. Fan out fresh-context independent reviewers on the completed work, bounded to at most
   two rounds, with concrete anchored findings. Have the reviewer look for defects while the lead
   defends the implementation, and record every disagreement and its outcome (decided, accepted
   risk, follow-up or human call) so the next reviewer can tell an accepted risk from unfinished
   work. Humans skim settled calls, settle what the agents could not, reopen any call they would
   make differently and discuss it with the author. Fix findings and re-run the named checks until
   healthy.
6. Finalize. Commit or push only when the person's goal names it, never on your own. Before that, go
   back to the plan and `spec/` and confirm every task, rule, decision and check is complete and
   finalized (`rig spec validate`, `scripts/check`), then commit or push.

## Context by state

The stable prefix carries general rules only; state-specific briefs arrive at the end of the
conversation as tagged data, never by rewriting the prefix. Read only the rule and document needed
for the part you touch, rather than carrying the whole manual in context; put durable facts in the
project's memory and spec files, not in chat history.

1. Research receives the goal, acceptance criteria, the named proving check and the owned files,
   and returns anchored findings naming paths and lines.
2. Plan receives those findings, the current task and rules from the spec, and its next check, and
   writes the plan with the check that proves the change and its stop conditions.
3. Plan review receives the plan text, the rules and the proving check alone, with no history from
   writing it, and returns anchored findings only.
4. Implement receives a self-contained brief with the goal, owned files, settled facts,
   rejected approaches, evidence and its failing check, and returns a short note saying
   what it did, found and left.
5. Review receives the diff and the check report against the goal, and returns anchored findings.
6. Finalize receives the spec task, decision files and validation results, and confirms every task,
   rule, decision and check before committing or pushing when the goal names it.
