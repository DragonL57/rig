---
version: 1
---

# Architecture

Use this playbook when a task adds or changes a module, service, dependency, persistent store, cross-module contract, or LLM feature. An unchosen default that breaks a rule here is a `must-fix`; a deliberate project choice that differs is a `user decision` with its options and costs, recorded in the project knowledge file.

## Sketch before code

Before code, draw in the plan:
- each new component, its owner, and its public surface;
- the dependency direction and what must not cross each boundary;
- the data flow from input to output, and each stored fact's owner;
- for a new store, service, dependency, or LLM call, the rejected simpler option and its cost.

## Red flags

- **Premature distribution**: a queue, cache, search cluster, microservice, or second datastore before a measured limit calls for it. Start with one deployable process and one database; record the constraint that forces a split.
- **Shared database split**: two services that read or write the same tables or share one transaction are one service. Split only when data ownership is separable.
- **Dependency cycle or layer inversion**: domain rules import a framework, transport, or UI type, or two modules import each other. Move the fact to one owner or merge the modules; do not hide the cycle behind a local import or callback.
- **Reaching past the owner**: one service reads another service's database or files, or a client reaches into another module's storage. Export a public contract and call that.
- **Dual service ownership**: two services keep copies of one persisted fact in separate stores or define one permission rule twice. Give each persisted fact and permission rule one owning service; other services call its contract.
- **Orphan state**: a new table, bucket, queue, cache, or file collection with no owner, retention rule, backup or rebuild path, or deletion path. Give it an owner, retention rule, backup or rebuild path, and deletion path.
- **Unversioned contract change**: a schema, API, or event change with no version, migration, backfill, or rollback path. Ship the reversible migration with the change.
- **UI-only permission**: a permission checked in the interface but not where the data is read or written. Enforce it at the owning boundary on the server.
- **Unrecorded architecture**: a new framework, datastore, service, dependency, or cross-module contract with no recorded decision naming the constraint, the chosen shape, the simpler option rejected, and the cost. Record the decision before the change lands.

## LLM features

- **Unbounded model call**: a model call whose model, output limit, timeout, retry limit, and spend or iteration cap are not set in one place.
- **No contract around the model**: a call with no system instruction or task context, or parsed prose with no schema validation. Require structured output the code validates before use.
- **Unversioned prompt**: a prompt or model configuration edited in place with no version and no check covering a representative success and failure. Version them, and add that check.
- **Trusted model output**: model output passed to a query, shell, file path, HTML, or tool action without validation. Treat it as untrusted input, and limit tool permissions to the task.
- **No failure path**: a timeout, refusal, empty output, malformed output, or unavailable provider with no defined fallback or clear error. Define the fallback or clear error for each case.
