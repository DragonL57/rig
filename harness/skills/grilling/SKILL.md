---
version: 1
name: grilling
description: Grills the user relentlessly about a plan, decision, or idea. Use when the user wants to stress-test their thinking, or uses any 'grill' trigger phrases.
---

Interview the user relentlessly until you reach a shared understanding. Map the interview as a **design tree**: every decision branches into the decisions that hang off it.

Work the tree in **rounds**. The **frontier** is every decision whose prerequisites are already settled: the questions you can ask _now_ without guessing at answers you haven't heard yet. Ask the whole frontier in one round: number each question and give your recommended answer, then wait for the user's answers.

Format a round like so:

```
Q1 - **<question title>**: <question body, might be multiple paragraphs, including multiple choices>

Recommendation: <your recommended answer>

---

Q2 - **<question title>**: <question body, might be multiple paragraphs, including multiple choices>

Recommendation: <your recommended answer>
```

Word each question so "yes" accepts your recommended answer.

When the user answers a round, recompute the frontier and ask the next round. A question whose answer depends on another question still open in this round belongs to a _later_ round, not this one.

Finding _facts_ is your job; the _decisions_ are the user's. When a frontier question needs a fact from the environment (filesystem, tools, etc.), dispatch a read-only `scout` through the native `Agent` tool with `subagent_type: scout` and a complete fact-finding brief. When native launch is unavailable, run a fresh full-brief `rig role scout --brief <file> --task-id TASK-N --out <file.json>` shell subprocess instead. Do not ask the user for anything you could look up yourself. When an exploration is still running, ask the rest of the frontier now; hold only the questions downstream of that fact until the scout reports. Put each decision to the user and wait.

End the session when the frontier is empty: every branch of the design tree visited, nothing left silently assumed. Do not act on it until the user confirms you have reached a shared understanding.
