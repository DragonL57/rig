---
version: 1
---

# Testing

Use this playbook to write, change, or review tests, and to choose how to verify a change.

## Enable missing checks

1. **Inspect the repository's tooling.** Read the manifest, config, CI, and
   project scripts for the build, lint, typecheck, and test checks the change
   needs.
2. **Flag and enable a missing or disabled check.** When a check the repository
   documents or the change needs is missing or disabled, name the gap in the
   plan and add installing or enabling it to the plan's steps and the `Done when`
   command before implementation.
3. **Stop on an unusable environment.** When the environment cannot install or
   enable the check, report the missing check and the reason; never record a
   skipped or unavailable required check as passed.

## Choose the evidence by purpose

Choose verification depth by the decision the artifact must support. Shipping code gets meaningful tests, applicable lint and type checks, and a regression test before the bug fix. Exploration is done when it answers its question; give its behavior the narrowest test or probe that answers it, and apply delivery standards once it is promoted to shipping code.

For shipping code, test observable product promises. Prefer integration tests at stable boundaries, keep end-to-end coverage to critical user paths, and unit-test pure logic, tricky edge cases, and decisions hard to reach through a boundary.

## Start from the invariants

For shipping work, the planner turns the requirement into "when X, then Y" invariants and writes each as a test against the sketched interface before the implementation exists. Run them and check they fail for the missing behavior, not for an import error or a typo. The implementer makes them pass and adds tests for promises the implementation reveals. Take a failure-path test's expected value from the requirement, never from the value the code happens to produce. Test the boundary cases explicitly: empty, zero, one, exactly at the limit, too large, duplicate, malformed, and wrong type.

## Judge each test with two imagined edits

1. **Break the behavior**: the code returns a wrong value, skips an effect, or performs it twice. A test that still passes proves nothing. The usual causes are an assertion looser than the contract, an expected value computed by the code under test, an assertion on data the test built itself, and a failure swallowed by the shell or test framework.
2. **Change the internals**: every observable result stays the same and the code underneath is restructured. A test that now fails is pinned to the implementation. The usual causes are assertions on internal calls or their order, on private state, and on wording no caller reads.

Keep a test that fails under the first edit and survives the second. Rewrite or delete the rest.

## Write tests that pass both edits

- Drive the code through the interface its users call, with concrete input.
- Take expected values from an independent source: the contract, a fixture, or a result derived by hand.
- Assert exactly what the contract promises. An effect on an external system is behavior; a call to an internal helper is implementation. The error type callers branch on is the contract; its message usually is not.
- Pair a "this never happens" test with a case where it happens, so the test shows it can see the effect.
- Use coarse fakes at real boundaries (network, storage, clock, providers) shaped by the provider's documented contract, and real code inside them.
- Use the real database or a clean test database for anything involving SQL.
- Add a test only when it protects a promise whose breakage is a bug, beyond what types, static analysis, compilation, linting, existence checks, or a stronger test already guarantee. Use a few representative fixtures.
