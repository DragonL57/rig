# shellcheck shell=sh
# What each check runs: `run_check NAME SCOPE`, from the repository's top, in a subshell of
# scripts/check (so nothing here leaks into the next check). It passes with 0, is skipped with
# $SKIPPED (the reason printed), and fails with anything else. These commands are the ones CI
# runs (.github/workflows/ci.yml calls `scripts/check --only ...`): change them here, once.

SKIPPED=99
# The release binary's hard cap (10 MiB, ARCHITECTURE.md's Budgets), and the goal above which it
# warns (6 MiB, AGENTS.md).
SIZE_LIMIT=10485760
SIZE_GOAL=6291456

run_check() {
  run_scope=$2
  "check_$(printf '%s' "$1" | tr '-' '_')"
}

# What a check runs, in a line (`scripts/check --list`).
describe() {
  case $1 in
    fmt) echo "cargo fmt --all --check" ;;
    clippy) echo "cargo clippy --all-targets -D warnings, then unused dependencies" ;;
    repo) echo "the repository's rules: cargo test -p $REPO_CRATE --test all -- suite::repo::" ;;
    spec) echo "validate spec/: cargo run --quiet --locked --offline --bin rig -- spec validate" ;;
    test) echo "cargo test" ;;
    windows) echo "on Windows: clippy, and the tests that run there; elsewhere clippy for it (skipped without the target)" ;;
    coverage) echo "scripts/coverage.sh: line coverage, at least 90% (needs cargo-llvm-cov)" ;;
    size) echo "the release build: rig fails above 10 MiB, warns above 6" ;;
    mcp) echo "scripts/checks/mcp.sh: the MCP client against the official conformance suite (skipped without node_modules)" ;;
    site) echo "npm run build in site/: types, build, prerender (skipped without node_modules)" ;;
    action) echo "action/test.sh: the GitHub Action's script on a stub rig" ;;
    check-test) echo "scripts/checks/check_test.sh: the plan's examples, the link and skill checkers'" ;;
    shellcheck) echo "shellcheck (pinned) on every shell script" ;;
    actionlint) echo "actionlint (pinned) on the workflows and examples, the examples against action.yml" ;;
    examples) echo "the example workflows' schemas, time limits, models, versions and two-job split" ;;
    skill) echo "the skill's frontmatter (yq) and the skills the plugin's manifest lists (jq)" ;;
    mdlinks) echo "relative links and anchors in every Markdown file" ;;
    secrets) echo "gitleaks (pinned) on every commit and on the working tree's changes" ;;
  esac
}

# A line scripts/check shows under the check's verdict, even when its output is not shown.
note() {
  printf '%s\n' "$*" >>"${check_notes:?}"
}

check_fmt() { cargo fmt --all --check -- --color "${CARGO_TERM_COLOR:-auto}"; }
# A dependency no library or binary uses: test targets are left out, as each
# uses only some of its crate's dependencies and would name the rest. Workspace-wide: `--lib`
# on a scope of the binary alone finds no library, and the whole is quick once checked.
unused_dependencies() {
  cargo clippy --locked --workspace --lib --bins "$@" -- -D warnings -D unused_crate_dependencies
}
# shellcheck disable=SC2086 # a scope is cargo's words: `-p a -p b` or `--workspace`
check_clippy() {
  cargo clippy --locked --all-targets $run_scope -- -D warnings && unused_dependencies
}
check_repo() { cargo test --locked -p "$REPO_CRATE" --test all -- suite::repo::; }
check_spec() { cargo run --quiet --locked --offline --bin rig -- spec validate; }
# shellcheck disable=SC2086
check_test() { cargo test --locked $run_scope; }

# What Windows is given of the code. On Windows it is linted and tested: every crate, then the binary
# itself (`everywhere`); the binary's other tests drive a POSIX system. Elsewhere it is linted for Windows, which needs no Windows
# linker, and its tests are compiled.
check_windows() {
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*)
      # Every part runs whatever the others found: a round there takes minutes.
      failed=0
      unused_dependencies || failed=1
      cargo test --locked --no-fail-fast --workspace --lib --bins || failed=1
      cargo test --locked -p "$REPO_CRATE" --test all -- suite::everywhere:: || failed=1
      return "$failed"
      ;;
    *)
      windows_target=x86_64-pc-windows-msvc
      if ! rustc --print target-libdir --target "$windows_target" 2>/dev/null |
        { read -r windows_libs && [ -d "$windows_libs" ]; }; then
        echo "the Rust target is absent: run \`rustup target add $windows_target\` to check what Windows builds"
        return "$SKIPPED"
      fi
      # The engine's C code is no lint's to read, and only Windows has what compiles it.
      export CC_x86_64_pc_windows_msvc="$PWD/scripts/checks/no-cc"
      export AR_x86_64_pc_windows_msvc="$PWD/scripts/checks/no-cc"
      unused_dependencies --target "$windows_target" &&
        cargo check --locked --workspace --tests --target "$windows_target"
      ;;
  esac
}

check_coverage() {
  if ! cargo llvm-cov --version >/dev/null 2>&1 || ! cargo nextest --version >/dev/null 2>&1; then
    echo "coverage needs cargo-llvm-cov and cargo-nextest: cargo install cargo-llvm-cov cargo-nextest"
    return 1
  fi
  scripts/coverage.sh
}

# The release binary's size, gated.
check_size() {
  size_bin="${CARGO_TARGET_DIR:-target}/release/rig"
  cargo build --release --locked -p "$REPO_CRATE" || return 1
  size_bytes=$(wc -c <"$size_bin" | tr -d ' ')
  note "release rig on $(tool_platform): $size_bytes B (fails above $SIZE_LIMIT, warns above $SIZE_GOAL)"
  if [ "$size_bytes" -gt "$SIZE_LIMIT" ]; then
    echo "the release binary is $size_bytes B, over its cap of $SIZE_LIMIT B (10 MiB):"
    echo "a dependency has to earn its size (AGENTS.md)"
    return 1
  fi
  if [ "$size_bytes" -gt "$SIZE_GOAL" ]; then
    note "warning: the release binary is $size_bytes B, past the $SIZE_GOAL B (6 MiB) goal"
    if [ -n "${GITHUB_ACTIONS:-}" ]; then
      echo "::warning title=binary size::the release binary is $size_bytes B, past the $SIZE_GOAL B (6 MiB) goal"
    fi
  fi
}

# The suite is the pinned one conformance/mcp/package-lock.json names, installed there.
check_mcp() {
  if [ ! -d conformance/mcp/node_modules ]; then
    echo "conformance/mcp/node_modules is absent: run \`npm ci\` in conformance/mcp to check the MCP client"
    return "$SKIPPED"
  fi
  sh scripts/checks/mcp.sh
}

# `npm run build` type-checks first (tsc --noEmit), then builds and prerenders.
check_site() {
  if [ ! -d site/node_modules ]; then
    echo "site/node_modules is absent: run \`npm ci\` in site/ to check the site"
    return "$SKIPPED"
  fi
  (cd site && npm run --silent build)
}

check_action() { bash action/test.sh; }
check_check_test() { sh scripts/checks/check_test.sh; }
check_mdlinks() { sh scripts/checks/mdlinks.sh; }
check_skill() { sh scripts/checks/skill.sh; }

# Keys and tokens, by gitleaks' own rules: every commit there is (a shallow clone has fewer), then
# what the index and the working tree change of the tracked files. A new file is read once staged,
# as the pre-commit hook does. A finding is shown with its secret redacted, as CI's logs are public;
# one known to be fake goes in .gitleaksignore by its fingerprint, never a whole path.
check_secrets() {
  gitleaks_bin=$(tool gitleaks) || return 1
  for gitleaks_scan in "" --staged --pre-commit; do
    # shellcheck disable=SC2086 # the scan is a flag, or none
    "$gitleaks_bin" git $gitleaks_scan --no-banner --no-color --redact --verbose --log-level warn . || return 1
  done
}

# Every shell script of the repository, tracked or new.
shell_files() {
  git ls-files --cached --others --exclude-standard -- \
    '*.sh' scripts/check scripts/setup scripts/ci-docker scripts/checks/no-cc 'scripts/hooks/*' |
    while IFS= read -r shell_file; do
      if [ -f "$shell_file" ]; then printf '%s\n' "$shell_file"; fi
    done
}

check_shellcheck() {
  shellcheck_bin=$(tool shellcheck) || return 1
  shell_files | tr '\n' '\0' | xargs -0 "$shellcheck_bin" -x --
}

# The workflows and the examples, then the examples again as this checkout's action would run
# them (`uses: ./`), so each input and output they name is checked against action.yml. actionlint
# reads a local action from the project around the workflow: that is a scratch project holding
# action.yml and the rewritten examples, never this tree. Its `run:` scripts go through the
# pinned shellcheck, put first on PATH.
check_actionlint() {
  actionlint_bin=$(tool actionlint) && shellcheck_bin=$(tool shellcheck) || return 1
  PATH="$(dirname "$shellcheck_bin"):$PATH"
  export PATH
  "$actionlint_bin" .github/workflows/*.yml examples/github/*.yml || return 1
  actionlint_scratch=$(mktemp -d)
  mkdir -p "$actionlint_scratch/.git" "$actionlint_scratch/.github/workflows"
  cp action.yml "$actionlint_scratch/"
  for example in examples/github/*.yml; do
    sed 's#uses: DragonL57/rig@v0#uses: ./#' "$example" \
      >"$actionlint_scratch/.github/workflows/example-$(basename "$example")"
  done
  echo "the examples against action.yml (example-NAME.yml is examples/github/NAME.yml):"
  (cd "$actionlint_scratch" && "$actionlint_bin" .github/workflows/example-*.yml)
  actionlint_status=$?
  rm -rf "$actionlint_scratch"
  return "$actionlint_status"
}

# examples_guard FILE: the check of .github/ in the example's last job, its own line run on what is
# staged in a new repository: a file elsewhere, a file there, and a submodule there that
# .gitmodules says to ignore.
examples_guard() (
  guard=$(sed -n 's/^ *if ! \(git diff --cached .*\); then$/\1/p' "$1")
  [ -n "$guard" ] || return 1
  # The hook that runs this names its own repository in these.
  unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX
  guard_repo=$(mktemp -d) && trap 'rm -rf "$guard_repo"' EXIT && cd "$guard_repo" || return 1
  git init -q . && mkdir .github src && echo x >src/a && echo x >.github/a && git add src || return 1
  sh -c "$guard" || return 1
  git add .github || return 1
  ! sh -c "$guard" || return 1
  printf '[submodule "n"]\n\tpath = .github/n\n\turl = https://example.com/n\n\tignore = all\n' >.gitmodules
  git rm -q --cached .github/a && git add .gitmodules &&
    git update-index --add --cacheinfo "160000,$(git hash-object src/a),.github/n" || return 1
  ! sh -c "$guard"
)

# The examples' conventions: their schemas parse as JSON objects, every job has a time limit,
# every rig step names its model, and each action is used at one version in all of them.
check_examples() {
  yq_bin=$(tool yq) && jq_bin=$(tool jq) || return 1
  for example in examples/github/*.yml; do
    "$yq_bin" -o=json '[.jobs[].steps[] | select(.with.schema != null) | .with.schema]' "$example" |
      "$jq_bin" -e 'all(.[]; fromjson | type == "object")' >/dev/null ||
      { echo "$example: a schema is not a JSON object"; return 1; }
    "$yq_bin" -e '[.jobs[] | select(has("timeout-minutes") | not)] | length == 0' "$example" \
      >/dev/null || { echo "$example: a job has no timeout-minutes"; return 1; }
    "$yq_bin" -e '[.jobs[].steps[] | select(.uses == "DragonL57/rig@v0" and
      .with.install-only == null and .with.model == null)] | length == 0' "$example" \
      >/dev/null || { echo "$example: a rig step names no model"; return 1; }
    # The two-job split, as each example keeps it: no permission by default, no job that runs the
    # model may write, and no job that may write holds a model's key.
    examples_split=$("$yq_bin" -o=json . "$example" | "$jq_bin" -r '
      def writes: [.permissions // {} | if type == "object" then to_entries[] | select(.value == "write") | .key else . end];
      def model: [.steps[]? | select(.uses == "DragonL57/rig@v0" and .with["install-only"] == null)] | length > 0;
      def key: tostring | test("secrets\\.[A-Z_]*API_KEY");
      if .permissions != {} then "the workflow does not start from permissions: {}" else empty end,
      (.jobs | to_entries[] | select(.value | model) | select(.value | writes | length > 0)
        | "the job \(.key) runs the model and may write"),
      (.jobs | to_entries[] | select(.value | writes | length > 0) | select(.value | key)
        | "the job \(.key) may write and holds a model key")')
    [ -z "$examples_split" ] || { echo "$example: $examples_split"; return 1; }
    ! grep -q 'git apply --index' "$example" || examples_guard "$example" ||
      { echo "$example: a change to .github/ passes the job that pushes"; return 1; }
  done
  examples_twice=$(grep -ho 'uses: [^ ]*@[^ ]*' examples/github/*.yml | sort -u |
    sed 's/@.*//' | uniq -d)
  if [ -n "$examples_twice" ]; then
    echo "used at more than one version: $examples_twice"
    return 1
  fi
}
