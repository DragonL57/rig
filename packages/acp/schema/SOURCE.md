# Where these schemas come from

The Agent Client Protocol's JSON Schemas, copied unchanged from
`github.com/agentclientprotocol/agent-client-protocol` at commit
`0514d64fa228df0b9def0446829d49046fc2e0f4` (2026-12-16), which holds the releases
`schema-v1.39.0` and `schema-v2.0.0-beta.8` with these files as they were tagged. Licence:
`LICENSE` beside this file (Apache-2.0).

| File | From | SHA-256 |
| --- | --- | --- |
| `v1/schema.json` | `schema/v1/schema.json` | `db91ef5f4f7b2d3ef00be47ecc0ce0ae8212a54e4f7b4b657ae08a86a85b7079` |
| `v2/schema.json` | `schema/v2/schema.json` | `04366167ae1f978fdc30fb171eddbdb450e85f8d2602871c6b766a74defc124b` |
| `v2/schema.unstable.json` | `schema/v2/schema.unstable.json` | `de183d87ccd3769c7fb2b828c27ae705ac2e80b64f81a45387d24b697fe21ead` |

The build makes the types from `v1/schema.json` and `v2/schema.unstable.json`
(`packages/acp/build.rs`, with flowapi); the tests read every message rig sends against the schema
of the version the client chose, and a test holds each file to the hash above, so none is changed in
place. To update: copy the files from a newer commit, put the commit and the new hashes here, and
build.

    git clone --depth 1 https://github.com/agentclientprotocol/agent-client-protocol
    git -C agent-client-protocol log -1 --format='%H %cs'
    shasum -a 256 agent-client-protocol/schema/v1/schema.json agent-client-protocol/schema/v2/*.json
