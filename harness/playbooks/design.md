---
version: 1
---

# Design

Use this playbook to design new modules, public interfaces, or types that cross a module boundary, and to check any code against the rules in `{{RIG_HOME}}/contract.md`.

## Sketch new structure before code

1. Write two or three real call sites first, as they will read in the codebase. Derive the types from that usage.
2. Sketch the domain types, signatures, and module map with bodies that raise "not implemented". Make data traceable from input to output through the signatures alone.
3. Trace the main access patterns through the types. When a main access pattern needs an index or cache "added later", revise the structure now.
4. Screen the sketch against the red flags below and revise it.
5. Put the sketch in the plan before implementation starts, so the user sees the shape.

## Red flags in any code

- **Cleverer than the problem**: bit tricks, dense expressions, exotic control flow. Write the plain version.
- **Pass-through**: a layer that forwards its arguments unchanged. If deleting it removes complexity, delete it.
- **Single-use abstraction**: an interface, base class, factory, or helper with one trivial caller. Inline it.
- **Speculative generality**: parameters nothing passes, hooks nothing uses, configuration nobody asked for, extension points with no caller. Delete them.
- **Shallow module**: callers coordinate several calls to finish one operation. Move the coordination behind one call.
- **Split ownership**: two modules write the same state or keep copies of it. Give it one named owner.
- **Two ways to do one task**: keep one, move its callers, delete the other in the same change.
- **Hand-synced lists**: keep one list and derive the others.
- **Leaking boundaries**: wire formats, storage schemas, or framework objects past the edge. Parse them into domain types there.
- **Hidden side effects**: I/O, clock, randomness, or mutation inside business logic. Move them to the boundary.
- **Deep nesting**: three levels, or a happy path hidden in branches. Use guard clauses.
- **Stub or placeholder implementation**: an empty body, dummy return, or "not implemented" throw left in shipping code. Finish it or remove it; a tracked task code goes in a TODO only when the task exists.
- **Placeholder names**: helper_1, data2, temp1 name the placeholder, not the role. Name the thing.
- **Duplicate declaration**: one module imported more than once or one type declared twice. Keep one declaration.
