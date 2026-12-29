# MCP conformance

rig's MCP client is held to the official MCP conformance suite,
[modelcontextprotocol/conformance](https://github.com/modelcontextprotocol/conformance), at the
version `package-lock.json` pins. For each revision rig speaks the suite has a frozen requirement
set, and every client scenario the set scores is run against rig.

```bash
(cd conformance/mcp && npm ci)
sh scripts/checks/mcp.sh     # or: scripts/check --only mcp
```

The suite starts a server for each scenario and runs `client.sh`, which runs
`apps/server/examples/mcp_conformance.rs`: a session's servers, reached the way the calls of a
program reach them, with that server the only one. The scenario decides what the client does (connect, list the tools, call
one); nothing in the MCP client itself knows of the suite.

`scripts/checks/mcp.sh` judges each scenario more strictly than the suite does. When the suite runs
a whole set, it counts a client that failed before any check as passing. Here a scenario passes
only when:

- the client ended with 0 (`client.sh` writes down how it ended, and stops a client still running
  after 25 s);
- a check of the scenario's own passed (`wire-schema-valid` alone shows only that nothing invalid
  was sent);
- no check failed or warned, `wire-schema-valid` included (every message the client sent valid
  against the revision's schema).

The scenarios that fail today are listed in `2025-11-25.failing` and `2026-07-28.failing`, and a
list only shrinks. The check fails when a scenario fails and is not listed, when a listed one
passes (until its line is taken out), and when a list names a scenario its copy at the branch's
base did not. A broken stand fails it whatever the lists say: a scenario the suite did not run, a
client whose end was not recorded, checks that do not parse. Scenarios the set does not score still
run, and are counted but decide nothing. A run that fails is kept in `target/rig-check/mcp.*/`, a
folder per revision with the suite's log and each scenario's `checks.json`, `stdout.txt` and
`stderr.txt`.
