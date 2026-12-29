#!/bin/sh
# rig's MCP client held to the official conformance suite (modelcontextprotocol/conformance, the
# version conformance/mcp/package-lock.json pins): every client scenario the suite's frozen
# requirement set scores for each revision rig speaks, run against the client in
# apps/server/examples/mcp_conformance.rs (a session's servers, as the calls of a program reach
# them), and judged here more strictly than the suite judges itself. A scored scenario passes only
# when the client ended with 0 (conformance/mcp/client.sh records how it ended), the suite made a
# check of the scenario's own that passed (`wire-schema-valid` alone proves nothing was done), and no
# check failed or warned: `wire-schema-valid`, every message the client sent valid against the
# revision's schema, has no exception. Run as a whole set, the suite counts a client that failed
# before any check as passing.
#
# The scored scenarios that fail are listed in conformance/mcp/REVISION.failing, and the lists
# only shrink: a failing scenario not listed fails the check (a regression), and so does a listed
# one that passes, until its line is taken out, and a line the list did not have at the branch's
# base (scripts/checks/tree.sh's merge base: $RIG_CHECK_BASE, main or origin/main). A broken stand
# (a scenario the suite did not run, a client it ran with no end recorded, checks that do not
# parse) fails it whatever the lists say. The scenarios a set does not score run, are counted and
# decide nothing.
#
#   scripts/checks/mcp.sh            build the client, run each revision's set, judge them
#   scripts/checks/mcp.sh judge SCORED FAILING RUNS EXITS [UNSCORED]
#                                    judge one run (scripts/checks/check_test.sh's samples):
#                                    SCORED and UNSCORED hold a scenario a line, RUNS is the
#                                    suite's output (-o), EXITS what client.sh wrote
#   scripts/checks/mcp.sh shrinks LIST
#                                    whether LIST names only what its base's copy did
set -u
checks=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$checks/../.." && pwd)
# shellcheck source=scripts/checks/tools.sh
. "$checks/tools.sh"
# shellcheck source=scripts/checks/tree.sh
. "$checks/tree.sh"

# The revisions rig speaks, each with its requirement set in the suite and its list here.
REVISIONS="2025-11-25 2026-07-28"
suite=$root/conformance/mcp
stamp='[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T*'

# `verdict RUNS EXITS SCENARIO`: `pass`; `client: WHY`, a failure of the client the lists may
# name; or `stand: WHY`, a failure of the stand itself, which no list excuses.
verdict() {
  verdict_checks=
  # The suite's folder for a scenario is its name and the time it started (auth/x in auth/).
  for verdict_found in "$1/$3"-$stamp/checks.json; do
    if [ -f "$verdict_found" ]; then verdict_checks=$verdict_found; fi
  done
  if [ -z "$verdict_checks" ]; then
    echo "stand: the suite did not run it"
    return
  fi
  if [ ! -f "$2/$3" ]; then
    echo "stand: the suite ran no client, or its end was not recorded"
    return
  fi
  verdict_status=$(cat "$2/$3")
  case $verdict_status in
    0) ;;
    timeout)
      echo "client: it did not end in its time"
      return
      ;;
    *)
      verdict_said=$(tail -n 1 "$(dirname "$verdict_checks")/stderr.txt" 2>/dev/null)
      echo "client: it ended with $verdict_status${verdict_said:+: $verdict_said}"
      return
      ;;
  esac
  # shellcheck disable=SC2016 # jq's own syntax
  "$jq_bin" -r '
    [.[] | select(.status == "FAILURE" or .status == "WARNING") | .id] as $bad
    | if length == 0 then "client: no check was made"
      elif ($bad | length) > 0 then "client: checks failed: " + ($bad | unique | join(", "))
      elif ([.[] | select(.status == "SUCCESS" and .id != "wire-schema-valid")] | length) == 0
      then "client: no check of the scenario passed"
      else "pass" end' "$verdict_checks" 2>/dev/null || echo "stand: its checks.json does not parse"
}

# `judge SCORED FAILING RUNS EXITS [UNSCORED]`: one line a scored scenario, then the revision's
# summary; 1 when a scenario failed unlisted, passed listed, or broke the stand, or the list names
# an unknown one.
judge() {
  judge_failures=0
  judge_passed=0
  judge_listed=0
  judge_total=0
  while IFS= read -r judge_name; do
    [ -n "$judge_name" ] || continue
    judge_total=$((judge_total + 1))
    judge_why=$(verdict "$3" "$4" "$judge_name")
    if grep -qxF "$judge_name" "$2"; then judge_known=1; else judge_known=0; fi
    case $judge_why in
      pass)
        judge_passed=$((judge_passed + 1))
        if [ "$judge_known" = 1 ]; then
          printf 'FIXED      %s passes: take its line out of %s\n' "$judge_name" "$2"
          judge_failures=$((judge_failures + 1))
        else
          printf 'pass       %s\n' "$judge_name"
        fi
        ;;
      stand:*)
        printf 'BROKEN     %s: %s\n' "$judge_name" "${judge_why#stand: }"
        judge_failures=$((judge_failures + 1))
        ;;
      *)
        if [ "$judge_known" = 1 ]; then
          judge_listed=$((judge_listed + 1))
          printf 'listed     %s: %s\n' "$judge_name" "${judge_why#client: }"
        else
          printf 'REGRESSION %s: %s\n' "$judge_name" "${judge_why#client: }"
          judge_failures=$((judge_failures + 1))
        fi
        ;;
    esac
  done <"$1"
  while IFS= read -r judge_line; do
    case $judge_line in '' | '#'*) continue ;; esac
    if ! grep -qxF "$judge_line" "$1"; then
      printf 'UNKNOWN    %s, in %s, is no scored scenario\n' "$judge_line" "$2"
      judge_failures=$((judge_failures + 1))
    fi
  done <"$2"
  printf '%s of %s scored scenarios pass, %s fail as %s lists' \
    "$judge_passed" "$judge_total" "$judge_listed" "$(basename "$2")"
  if [ -n "${5:-}" ]; then
    judge_run=0
    judge_bad=0
    while IFS= read -r judge_name; do
      [ -n "$judge_name" ] || continue
      judge_run=$((judge_run + 1))
      [ "$(verdict "$3" "$4" "$judge_name")" = pass ] || judge_bad=$((judge_bad + 1))
    done <"$5"
    printf '; not scored: %s run, %s failing' "$judge_run" "$judge_bad"
  fi
  printf '\n'
  [ "$judge_failures" = 0 ]
}

# `shrinks LIST`: 1, with each line, when LIST names a scenario its copy at the branch's base did
# not (the merge base of LIST's repository; a list new since the base is its first version).
shrinks() {
  shrinks_dir=$(dirname "$1")
  shrinks_base=$(cd "$shrinks_dir" && merge_base)
  shrinks_path=$(git -C "$shrinks_dir" rev-parse --show-prefix)$(basename "$1")
  shrinks_old=$(git -C "$shrinks_dir" show "$shrinks_base:$shrinks_path" 2>/dev/null) || return 0
  shrinks_added=$(grep -v '^#' "$1" | grep -v '^$' | while IFS= read -r shrinks_line; do
    printf '%s\n' "$shrinks_old" | grep -qxF "$shrinks_line" || printf '%s\n' "$shrinks_line"
  done)
  [ -z "$shrinks_added" ] && return 0
  printf '%s\n' "$shrinks_added" |
    sed "s|^|ADDED      |; s|\$|: $shrinks_path at the base did not list it; the list only shrinks|"
  return 1
}

jq_bin=$(tool jq) || exit 1

case ${1:-} in
  judge | shrinks)
    "$@"
    exit
    ;;
esac

conformance=$suite/node_modules/.bin/conformance
if [ ! -x "$conformance" ]; then
  echo "conformance/mcp/node_modules is absent: run \`npm ci\` in conformance/mcp"
  exit 1
fi
yq_bin=$(tool yq) || exit 1
target=${CARGO_TARGET_DIR:-$root/target}
client=$target/debug/examples/mcp_conformance
case $suite$client in
  *' '*)
    # The suite splits its --command on spaces.
    echo "the suite cannot run a client from a path with a space: $suite, $client"
    exit 1
    ;;
esac
(cd "$root" && cargo build --locked --quiet -p server --example mcp_conformance) || exit 1
# A folder of its own for each run, so two runs never share one; kept when it fails.
mkdir -p "$target/rig-check"
out=$(mktemp -d "$target/rig-check/mcp.XXXXXX") || exit 1
status=0
for revision in $REVISIONS; do
  dir=$out/$revision
  mkdir -p "$dir/exits"
  set=$suite/node_modules/@modelcontextprotocol/conformance/requirements/$revision.yaml
  "$yq_bin" '.client[]' "$set" >"$dir/scored" || exit 1
  "$yq_bin" '.not_scored[] | select(.leg == "client") | .scenario' "$set" >"$dir/unscored" ||
    exit 1
  # The suite's own exit is not the verdict (above); its log stays beside the run. `exec`: the
  # suite's signal to the shell it starts reaches client.sh.
  RIG_MCP_EXITS=$dir/exits "$conformance" client --command "exec sh $suite/client.sh $client" \
    --requirements "$revision" -o "$dir/runs" >"$dir/suite.log" 2>&1
  echo "MCP $revision"
  judge "$dir/scored" "$suite/$revision.failing" "$dir/runs" "$dir/exits" "$dir/unscored" ||
    status=1
  shrinks "$suite/$revision.failing" || status=1
done
if [ "$status" = 0 ]; then
  rm -rf "$out"
else
  echo "the run is kept in $out: each revision's suite.log, and each scenario's checks and output"
fi
exit "$status"
