# Where this schema comes from

`schema.json` is the Model Context Protocol's JSON Schema of revision 2025-11-25, copied unchanged
from `github.com/modelcontextprotocol/modelcontextprotocol`, file `schema/2025-11-25/schema.json`,
at commit `583690ba12fa3fd1c30a316495151226ac37f090` (2026-12-14). Licence: `LICENSE` beside this
file (Apache-2.0 for the specification, MIT for contributions not relicensed).

SHA-256: `268a5f82ba70fd7e4b6dc4aa1e64f116f74b4d0edcb69dc046829c79dd4e97e7`

The build makes the MCP types from it (`packages/tools/build.rs`, with flowapi); a test holds the
file to the hash above, so it is never changed in place. To update: copy the file from a newer
commit, put the commit and the new hash here, and build: what rig sends is typed by it, and the
tests read its answers against it.

    git clone --depth 1 https://github.com/modelcontextprotocol/modelcontextprotocol
    git -C modelcontextprotocol log -1 --format='%H %cs'
    shasum -a 256 modelcontextprotocol/schema/2025-11-25/schema.json
