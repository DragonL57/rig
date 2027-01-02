#!/bin/sh
# scripts/check's own tests: the plan chosen for sample changes (scripts/checks/plan.awk's rules,
# one example each), its determinism, the link checker on good and broken links, and the skill
# check on a good skill and each way one breaks. They read this checkout's crates through cargo
# metadata, so a new crate or a new edge between crates changes the expected scopes here, as it
# should. `scripts/check --only check-test` runs them.
set -u
cd "$(dirname "$0")/../.." || exit 1

tab=$(printf '\t')
failures=0
check_dir="${CARGO_TARGET_DIR:-target}/rig-check"
if ! mkdir -p "$check_dir" 2>/dev/null || ! printf '' 2>/dev/null >"$check_dir/.probe"; then
  # A confined sandbox may allow writes only to its own temp directory.
  check_dir="$(mktemp -d)/rig-check"
  mkdir -p "$check_dir" || exit 1
else
  rm -f "$check_dir/.probe"
fi

pass() { printf 'ok   %s\n' "$1"; }
fail() {
  printf 'FAIL %s\n' "$1"
  failures=$((failures + 1))
}

# The plan's `check scope` lines for some paths: `plan_for FLAGS PATH...`.
plan_for() {
  plan_flags=$1
  shift
  # shellcheck disable=SC2086 # the flags are words
  printf '%s\n' "$@" | scripts/check --plan $plan_flags | cut -f1,2 | sed "s/$tab\$//; s/$tab/ /"
}

# `expect NAME FLAGS EXPECTED PATH...`: EXPECTED holds the plan's `check scope` lines.
expect() {
  expect_name=$1
  expect_flags=$2
  expect_want=$3
  shift 3
  expect_got=$(plan_for "$expect_flags" "$@")
  if [ "$expect_got" = "$expect_want" ]; then
    pass "$expect_name"
  else
    fail "$expect_name"
    printf '  expected:\n%s\n  got:\n%s\n' "$expect_want" "$expect_got" | sed 's/^/    /'
  fi
}

core="-p agent -p anthropic -p contracts -p local -p models -p openai -p openrouter -p plugins -p rig-cli -p server -p session -p tools"

expect "a core crate: it and every dependent, tested" "" "fmt
clippy $core
test $core
windows
mcp
secrets" packages/contracts/src/tool.rs

expect "fast: fmt, clippy on the crate changed, the repository's rules" --fast "fmt
clippy -p contracts
repo
secrets" packages/contracts/src/tool.rs

expect "the app: itself; its tests hold the rules" "" "fmt
clippy -p rig-cli
test -p rig-cli
windows
secrets" apps/cli/src/main.rs

expect "the server: itself and the binary, which composes it" "" "fmt
clippy -p rig-cli -p server
test -p rig-cli -p server
windows
secrets" apps/server/src/commands.rs

expect "the interface: itself and the binary, which composes it" "" "fmt
clippy -p rig-cli -p tui
test -p rig-cli -p tui
windows
secrets" apps/tui/src/app.rs

expect "a leaf crate: it and its dependents" "" "fmt
clippy -p queue -p rig-cli -p server
test -p queue -p rig-cli -p server
windows
secrets" packages/queue/src/lib.rs

expect "a file a crate includes is the crate's (and Markdown has links)" "" "fmt
clippy -p agent -p rig-cli -p server
test -p agent -p rig-cli -p server
windows
mdlinks
secrets" packages/agent/src/prompt.md

expect "the lock: the whole workspace, and the binary's size" "" "fmt
clippy --workspace
test --workspace
windows
size
mcp
secrets" Cargo.lock

expect "clippy.toml: the whole workspace, no size" --fast "fmt
clippy --workspace
repo
secrets" clippy.toml

expect "a crate's manifest: its crates, and the size" "" "fmt
clippy -p rig-cli -p server -p tools
test -p rig-cli -p server -p tools
windows
size
mcp
secrets" packages/tools/Cargo.toml

expect "a doc: the rules, the site, the links" "" "repo
site
mdlinks
secrets" docs/ci.md

expect "a doc, fast: no site build" --fast "repo
mdlinks
secrets" docs/ci.md

expect "the site's code" "" "repo
site
secrets" site/src/App.tsx

expect "a file no check reads: the rules only" "" "repo
secrets" LICENSE

expect "the action's script" "" "repo
action
shellcheck
secrets" action/run.sh

expect "the action's metadata" "" "repo
action
actionlint
secrets" action.yml

expect "an example workflow" "" "repo
actionlint
examples
secrets" examples/github/review.yml

expect "CI's workflow" "" "repo
actionlint
secrets" .github/workflows/ci.yml

expect "scripts/check itself" "" "repo
check-test
shellcheck
secrets" scripts/check

expect "a shell script" "" "repo
shellcheck
secrets" scripts/dist.sh

expect "a hook, a shell script with no extension" "" "repo
shellcheck
secrets" scripts/hooks/pre-commit

expect "CI's jobs in Docker, a shell script with no extension" "" "repo
shellcheck
secrets" scripts/ci-docker

expect "the skill: its frontmatter and the manifest that lists it, its links" "" "repo
skill
mdlinks
secrets" skills/rig/SKILL.md

expect "the plugin's manifest" --fast "repo
skill
secrets" .claude-plugin/marketplace.json

expect "a file gone: its crate, and the links that may name it" "" "fmt
clippy -p rig-cli -p server -p tools
test -p rig-cli -p server -p tools
windows
mcp
mdlinks
secrets" packages/tools/src/no-such-file.rs

expect "nothing changed: nothing to check" "" ""

expect "every check: the workspace, the rules inside its tests" --all "fmt
clippy --workspace
spec
test --workspace
windows
size
mcp
site
action
check-test
shellcheck
actionlint
examples
skill
mdlinks
secrets"

expect "a spec file: validates the spec and its links" "" "repo
spec
mdlinks
secrets" spec/INDEX.md

expect "a spec file gone: the spec is still validated" "" "repo
spec
mdlinks
secrets" "spec/INDEX.md	 gone"

expect "a spec file, fast: no debug binary build" --fast "repo
mdlinks
secrets" spec/INDEX.md

expect "only the spec check" "--only spec" "spec"

if scripts/check --list | grep -q '^spec '; then
  pass "check --list names the spec check"
else
  fail "check --list does not name the spec check"
fi

expect "the MCP suite's list: the client against the official conformance suite" "" "repo
mcp
secrets" conformance/mcp/2025-11-25.failing

expect "fast: no conformance suite" --fast "repo
secrets" conformance/mcp/2025-11-25.failing

expect "the suite's client, an example of the server's" "" "fmt
clippy -p rig-cli -p server
test -p rig-cli -p server
windows
mcp
secrets" apps/server/examples/mcp_conformance.rs

expect "coverage only when asked" "--fast --coverage" "repo
coverage
secrets" LICENSE

expect "only the checks named, in the one order" "--only test,fmt" "fmt
test --workspace"
windows

# The same paths in another order, or repeated, give the same plan.
one=$(plan_for "" README.md apps/cli/src/main.rs docs/ci.md)
two=$(plan_for "" docs/ci.md apps/cli/src/main.rs README.md README.md)
if [ "$one" = "$two" ]; then pass "the order of the paths does not matter"; else fail "the order of the paths changes the plan"; fi

scripts/check --only nosuch >/dev/null 2>&1
if [ $? -eq 2 ]; then pass "an unknown check is a usage error"; else fail "an unknown check exits 2"; fi

# The link checker, on a sample under target/ (ignored by git).
sample="$check_dir/mdlinks-sample"
rm -rf "$sample"
mkdir -p "$sample/sub"
cat >"$sample/a.md" <<'EOF'
# Title here

## A `code` heading

## Repeat

## Repeat

[ok](#title-here) [ok](#a-code-heading) [ok](sub/b.md#second) [ok](#repeat-1) [ok](sub/)
[web](https://example.com/x) `[in code](nothere.md)` [ref]: ../../../README.md
[bad](#nope) [gone](missing.md) [bad](sub/b.md#nope)
```
[fenced](nothere.md)
```
<img src="sub/none.png">
EOF
# A footnote's definition is no link: what follows its colon is its text.
printf '# B\n\n## Second\n\nSaid.[^1]\n\n[^1]: The note.\n' >"$sample/sub/b.md"
if found=$(sh scripts/checks/mdlinks.sh "$sample/a.md" "$sample/sub/b.md"); then
  found_status=0
else
  found_status=1
fi
if [ "$found_status" -ne 0 ] && [ "$(printf '%s\n' "$found" | grep -c ':1[0-9]: ')" -eq 4 ] &&
  printf '%s\n' "$found" | grep -q 'a.md:11: no heading #nope in .*a.md' &&
  printf '%s\n' "$found" | grep -q 'a.md:11: missing.md' &&
  printf '%s\n' "$found" | grep -q 'a.md:11: no heading #nope in .*sub/b.md' &&
  printf '%s\n' "$found" | grep -q 'a.md:15: sub/none.png'; then
  pass "mdlinks: four broken links found, the good ones and code left alone"
else
  fail "mdlinks on the sample"
  printf '%s\n' "$found" | sed 's/^/    /'
fi
if sh scripts/checks/mdlinks.sh "$sample/sub/b.md" >/dev/null; then
  pass "mdlinks: a file with no broken link passes"
else
  fail "mdlinks: a file with no broken link fails"
fi
rm -rf "$sample"

# The stamp follows CARGO_TARGET_DIR: a confined Linux command can write only its own TMPDIR, so
# pointing cargo's target there lets scripts/check remember the tree it checked.
sample=$(mktemp -d)
stamped_at=$(
  root="$PWD"
  CARGO_TARGET_DIR="$sample/target"
  . scripts/checks/tree.sh
  stamp pass fingerprint
  printf '%s %s' "$(stamped)" "$stamp_file"
)
if [ "$stamped_at" = "fingerprint pass $sample/target/rig-check/stamp" ] &&
  [ -f "$sample/target/rig-check/stamp" ]; then
  pass "tree: the stamp follows CARGO_TARGET_DIR"
else
  fail "tree: the stamp does not follow CARGO_TARGET_DIR"
fi
rm -rf "$sample"

# The skill check, on a sample under target/: a skill and the marketplace that lists it pass, and
# each break is found, first the one that shipped once (3c070615): a `: ` in an unquoted
# description, which YAML reads as a mapping, so no agent could read the skill.
sample="$check_dir/skill-sample"
# `skill_sample FRONTMATTER [SKILLS]`: skills/demo/SKILL.md, and a marketplace whose plugin lists
# SKILLS (`"./skills/demo"` by default).
skill_sample() {
  rm -rf "$sample"
  mkdir -p "$sample/skills/demo" "$sample/.claude-plugin"
  printf '%s\n%s\n%s\n\n# Demo\n' --- "$1" --- >"$sample/skills/demo/SKILL.md"
  skill_listed=${2:-'"./skills/demo"'}
  printf '{"name": "demo", "owner": {"name": "o"}, "plugins": [%s]}\n' \
    "{\"name\": \"demo\", \"source\": \"./\", \"skills\": [$skill_listed]}" \
    >"$sample/.claude-plugin/marketplace.json"
}
# `skill_expect NAME WANT`: the check on the sample passes (WANT empty), or fails with a line that
# WANT (a grep pattern) matches.
skill_expect() {
  if skill_found=$(sh scripts/checks/skill.sh "$sample" 2>&1); then
    skill_status=0
  else
    skill_status=1
  fi
  if { [ -z "$2" ] && [ "$skill_status" -eq 0 ]; } ||
    { [ -n "$2" ] && [ "$skill_status" -ne 0 ] && printf '%s\n' "$skill_found" | grep -q -- "$2"; }; then
    pass "skill: $1"
  else
    fail "skill: $1"
    printf '%s\n' "$skill_found" | sed 's/^/    /'
  fi
}
skill_tools='allowed-tools: Bash(demo:*)'
skill_sample "name: demo
description: 'Use it for a demo: what it does, and when.'
$skill_tools"
skill_expect "a skill the marketplace lists passes" ""
skill_sample "name: demo
description: Use it for a demo: what it does, and when.
$skill_tools"
skill_expect "a ': ' in an unquoted description is not YAML" \
  '^skills/demo/SKILL.md: the frontmatter is not YAML: .*line 3'
skill_sample "name: other
description: A demo.
$skill_tools"
skill_expect "a name other than its directory's" '^skills/demo/SKILL.md: .*name.*other.*demo'
skill_long=$(awk 'BEGIN { while (n++ < 1024) printf "a" }')
skill_sample "name: demo
description: $skill_long
$skill_tools"
skill_expect "a description of 1,024 characters passes" ""
skill_sample "name: demo
description: ${skill_long}a
$skill_tools"
skill_expect "a description past 1,024 characters" '^skills/demo/SKILL.md: .*1025 characters'
skill_sample "name: demo
$skill_tools"
skill_expect "no description" '^skills/demo/SKILL.md: .*description'
skill_sample "name: demo
description: A demo."
skill_expect "no allowed-tools" '^skills/demo/SKILL.md: .*allowed-tools'
skill_sample "name: demo
description: A demo.
$skill_tools"
sed 1d "$sample/skills/demo/SKILL.md" >"$sample/skills/demo/body" &&
  mv "$sample/skills/demo/body" "$sample/skills/demo/SKILL.md"
skill_expect "no frontmatter" '^skills/demo/SKILL.md: .*frontmatter'
skill_sample "name: demo
description: A demo.
$skill_tools" '"./skills/demo", "./skills/gone"'
skill_expect "a plugin's skill path that holds no SKILL.md" \
  '^.claude-plugin/marketplace.json: .*skills/gone.*SKILL.md'
skill_sample "name: demo
description: A demo.
$skill_tools"
printf '{"plugins": [}\n' >"$sample/.claude-plugin/marketplace.json"
skill_expect "a manifest that is not JSON" '^.claude-plugin/marketplace.json: .*JSON'
rm -rf "$sample"

# A pinned tool fetched into an empty cache, from an archive whose member has the tool's own name
# (actionlint's): a stub curl hands over the archive, so no network is used.
sample="$check_dir/tools-sample"
rm -rf "$sample"
mkdir -p "$sample/src"
printf '#!/bin/sh\necho fake 1.0\n' >"$sample/src/fake"
tar -czf "$sample/fake.tar.gz" -C "$sample/src" fake
if fetched=$(
  RIG_TOOLS_DIR="$sample/cache"
  . scripts/checks/tools.sh
  sum=$(tool_sha256 "$sample/fake.tar.gz")
  tool_table() { printf 'fake 1.0 %s fake https://example.invalid/fake.tar.gz %s\n' "$(tool_platform)" "$sum"; }
  curl() {
    while [ $# -gt 1 ]; do
      if [ "$1" = -o ]; then cp "$sample/fake.tar.gz" "$2"; fi
      shift
    done
  }
  bin=$(tool fake 2>/dev/null) && "$bin"
) && [ "$fetched" = "fake 1.0" ]; then
  pass "tools: an archive's member named as the tool is fetched into an empty cache"
else
  fail "tools: fetching an archive whose member is named as the tool"
  printf '%s\n' "$fetched" | sed 's/^/    /'
fi
rm -rf "$sample"

# The MCP conformance judge, on a sample of the suite's output under target/: a scenario passes
# only when the client ended with 0 and the suite made a check of the scenario's own that passed
# and none that failed or warned; a broken stand fails whatever the list says; the list only
# shrinks. First the hole it closes: the suite, run as a whole set, takes a client that ended with
# an error before any check for one that passed.
sample="$check_dir/mcp-sample"
# `mcp_run SCENARIO END CHECKS`: the suite's folder for SCENARIO with CHECKS (a check each, as
# `id=STATUS`; `!` for a checks.json that does not parse), and how the client ended as client.sh
# writes it (`-` for no record).
mcp_run() {
  mcp_dir="$sample/runs/$1-2026-12-15T18-07-40-638Z"
  mkdir -p "$mcp_dir" "$(dirname "$sample/exits/$1")"
  printf 'said before it ended\nmcp-conformance: boom\n' >"$mcp_dir/stderr.txt"
  if [ "$2" != - ]; then printf '%s\n' "$2" >"$sample/exits/$1"; fi
  if [ "$3" = '!' ]; then
    echo '[{"id":' >"$mcp_dir/checks.json"
    return
  fi
  printf '%s\n' "$3" | tr ' ' '\n' | awk -F= '$0 != "" {
      printf "%s{\"id\":\"%s\",\"status\":\"%s\"}", (n++ ? "," : "["), $1, $2 }
    END { print (n ? "]" : "[]") }' >"$mcp_dir/checks.json"
}
# `mcp_expect NAME STATUS WANT SCORED FAILING`: the judge on the sample ends with STATUS and
# prints WANT, the scored scenarios and the list given a line each.
mcp_expect() {
  printf '%s\n' "$4" | tr ' ' '\n' >"$sample/scored"
  { echo '# a comment'; printf '%s\n' "$5" | tr ' ' '\n'; } >"$sample/failing"
  mcp_got=$(sh scripts/checks/mcp.sh judge "$sample/scored" "$sample/failing" "$sample/runs" \
    "$sample/exits" 2>&1)
  mcp_status=$?
  mcp_got=$(printf '%s\n' "$mcp_got" | sed "s|$sample/||g")
  if [ "$mcp_status" = "$2" ] && [ "$mcp_got" = "$3" ]; then
    pass "mcp: $1"
  else
    fail "mcp: $1 (ended with $mcp_status)"
    printf '  expected:\n%s\n  got:\n%s\n' "$3" "$mcp_got" | sed 's/^/    /'
  fi
}
rm -rf "$sample"
mcp_run ok 0 "a=SUCCESS b=INFO wire-schema-valid=SUCCESS"
mcp_run auth/deep 0 "a=SUCCESS"
mcp_run silent 1 ""
mcp_run quiet 0 ""
mcp_run late timeout "a=SUCCESS"
mcp_run warned 0 "a=SUCCESS w=WARNING"
mcp_run schema 0 "a=SUCCESS wire-schema-valid=FAILURE wire-schema-valid=FAILURE"
mcp_run unchecked 0 "a=INFO"
# Every message valid, and nothing of the scenario done: wire-schema-valid alone proves nothing.
mcp_run idle 0 "wire-schema-valid=SUCCESS a=INFO b=SKIPPED"
mcp_run unrecorded - "a=SUCCESS"
mcp_run garbled 0 '!'
# A name that starts with another's: `dpop` was never run, `dpop-nonce` was.
mcp_run dpop-nonce 0 "a=SUCCESS"
mcp_expect "a failing scenario listed, the rest passing" 0 "pass       ok
pass       auth/deep
listed     silent: it ended with 1: mcp-conformance: boom
2 of 3 scored scenarios pass, 1 fail as failing lists" "ok auth/deep silent" "silent"
mcp_expect "each way a client fails unlisted is a regression" 1 "REGRESSION silent: it ended with 1: mcp-conformance: boom
REGRESSION quiet: no check was made
REGRESSION late: it did not end in its time
REGRESSION warned: checks failed: w
REGRESSION schema: checks failed: wire-schema-valid
REGRESSION unchecked: no check of the scenario passed
REGRESSION idle: no check of the scenario passed
0 of 7 scored scenarios pass, 0 fail as failing lists" \
  "silent quiet late warned schema unchecked idle" ""
mcp_expect "a broken stand fails though the list names it" 1 "BROKEN     unrecorded: the suite ran no client, or its end was not recorded
BROKEN     garbled: its checks.json does not parse
BROKEN     dpop: the suite did not run it
0 of 3 scored scenarios pass, 0 fail as failing lists" \
  "unrecorded garbled dpop" "unrecorded garbled dpop"
mcp_expect "a listed scenario that passes, or one no set scores, fails the list" 1 "FIXED      ok passes: take its line out of failing
UNKNOWN    gone, in failing, is no scored scenario
1 of 1 scored scenarios pass, 0 fail as failing lists" "ok" "ok gone"
rm -rf "$sample"

# How client.sh records a client's end: its status, `timeout` past its time (the client asked to
# stop, then killed when it will not), `stopped` when the suite stops client.sh first.
sample="$check_dir/mcp-client-sample"
rm -rf "$sample"
mkdir -p "$sample"
printf '#!/bin/sh\nexit 3\n' >"$sample/fails"
printf '#!/bin/sh\nexec sleep 30\n' >"$sample/hangs"
printf '#!/bin/sh\ntrap "" TERM\nwhile :; do sleep 1; done\n' >"$sample/deaf"
chmod +x "$sample/fails" "$sample/hangs" "$sample/deaf"
# `mcp_client NAME CLIENT WANT`: client.sh runs CLIENT for the scenario NAME, past a time of 1 s,
# and records WANT within 6 s.
mcp_client() {
  mcp_start=$(date +%s)
  RIG_MCP_EXITS=$sample/exits RIG_MCP_TIMEOUT=1 MCP_CONFORMANCE_SCENARIO=auth/$1 \
    sh conformance/mcp/client.sh "$sample/$2" http://127.0.0.1:9 >/dev/null 2>&1
  mcp_took=$(($(date +%s) - mcp_start))
  mcp_got=$(cat "$sample/exits/auth/$1" 2>/dev/null)
  if [ "$mcp_got" = "$3" ] && [ "$mcp_took" -le 6 ]; then
    pass "mcp client.sh: $1 recorded as $3"
  else
    fail "mcp client.sh: $1 recorded as '$mcp_got' in ${mcp_took}s, not $3"
  fi
}
mcp_client failing fails 3
mcp_client hanging hangs timeout
mcp_client deaf deaf timeout
RIG_MCP_EXITS=$sample/exits RIG_MCP_TIMEOUT=20 MCP_CONFORMANCE_SCENARIO=stopped \
  sh conformance/mcp/client.sh "$sample/hangs" http://127.0.0.1:9 >/dev/null 2>&1 &
mcp_pid=$!
until [ -n "$(pgrep -P "$mcp_pid")" ]; do sleep 0.1; done
kill -TERM "$mcp_pid"
wait "$mcp_pid"
if [ "$(cat "$sample/exits/stopped" 2>/dev/null)" = stopped ]; then
  pass "mcp client.sh: a client the suite stops is recorded as stopped"
else
  fail "mcp client.sh: a client the suite stops is not recorded as stopped"
fi
rm -rf "$sample"

# The list only shrinks: a line its copy at the branch's base did not have fails, removals pass.
sample="$check_dir/mcp-git-sample"
rm -rf "$sample"
mkdir -p "$sample/conformance/mcp"
mcp_git() { git -C "$sample" -c user.name=t -c user.email=t@t -c commit.gpgsign=false "$@" >/dev/null 2>&1; }
mcp_git init -q -b main
printf '# kept\na\nb\n' >"$sample/conformance/mcp/r.failing"
mcp_git add -A
mcp_git commit -q -m base
mcp_git checkout -q -b work
printf '# kept\nb\n' >"$sample/conformance/mcp/r.failing"
if sh scripts/checks/mcp.sh shrinks "$sample/conformance/mcp/r.failing" >/dev/null; then
  pass "mcp: a list with a line taken out passes"
else
  fail "mcp: a list with a line taken out fails"
fi
printf '# kept\nb\nc\n' >"$sample/conformance/mcp/r.failing"
mcp_got=$(sh scripts/checks/mcp.sh shrinks "$sample/conformance/mcp/r.failing")
if [ $? = 1 ] && [ "$mcp_got" = "ADDED      c: conformance/mcp/r.failing at the base did not list it; the list only shrinks" ]; then
  pass "mcp: a line the base's list did not have fails"
else
  fail "mcp: a line added to the list: $mcp_got"
fi
rm -rf "$sample"

if [ "$failures" -gt 0 ]; then
  echo "check-test: $failures failed"
  exit 1
fi
echo "check-test: all passed"
