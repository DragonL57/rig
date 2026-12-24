---
id: decision-4
title: >-
  TASK-1: keep at-rest data unencrypted on the single-owner local host;
  retention, deletion paths, and key rotation at process start
date: '2026-12-24T16:34:00Z'
status: accepted
---
## Context

TASK-1 records API keys, conversation data, trajectories, ledger marks, and observations on the owner's local machine. V1 has no encryption at rest and no secret vault; the owner supplies `RIG_API_KEY` or `RIG_API_KEY_FILE`. The design must state the at-rest assumption, what is redacted, retention and deletion paths, and how key rotation works without leaving the key readable in output.

## Decision

Keep conversation data, trajectories, ledger marks, observations, and loop trails unencrypted at rest on the single-owner local host. Read `RIG_API_KEY` or `RIG_API_KEY_FILE` once at process start into `Config` and `ModelConfig`; retries reuse the stored key and never re-read the file or environment, so key rotation takes effect on the next `rig run` or `rig role` process. The API key is redacted as `<redacted>` in observations, offloaded output, trajectory content, stored errors, and the model config block; `Agent::serialize` recursively redacts every string in the stored trajectory JSON, and model errors and submissions pass through secret redaction. Child commands never see `RIG_API_KEY` or `RIG_API_KEY_FILE`, and any inherited value containing the key is scrubbed. The trajectory's model config block writes `"api_key": "<redacted>"`.

## Consequences

Trust boundary: the local host and its filesystem are trusted single-owner storage; there is no multi-user isolation, encryption at rest, or remote storage in v1. Alternative rejected: encryption at rest and keychain integration, deferred because the host is single-owner and v1 keeps local plaintext files. Retention and deletion paths: delete a run directory or `.rig/runs/` to remove trajectories and offloaded outputs; resolve observations with `--archive` or delete the observation file; delete `.rig/ledger.jsonl` after task closure only by the owner's choice; `.rig/loops/` is kept by the owner and deleted with the project `.rig` directory. Key rotation: export a new `RIG_API_KEY` or update the key file, then start a new `rig run` or `rig role`; the running process keeps the key it read at start. Cost: plaintext data on the owner's machine relies on host and filesystem protection; redaction prevents the key from appearing in harness output but cannot remove it from a file the model writes itself.
