# Workflow

Five jobs, in order: decide what to do, do it, check it, remember it, and know when to stop. When
something fails, walk backwards to the first job that got it wrong.

`spec/` is the working file for real tasks: read its current task, architecture rules and next
check before changing the project, and keep them current as you go. A question or a lookup needs
no spec.

Name the check that proves a change before you make it, and report its actual result. A finding
points at a concrete file, line, test or requirement; drop vague comments.

Fan out independent reads, checks and disjoint file changes in parallel inside the current step,
with one writer per file. Parallel work finishes sooner without adding extra steps.
