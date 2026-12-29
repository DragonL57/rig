#!/usr/bin/env bash
# The action's script, in three steps of action.yml:
#   run.sh prepare   checks the inputs, installs rig, and writes what the run needs into a
#                    directory: the arguments, the variables, the prompt, where to work;
#   . run.sh exec    sourced by the next step's shell, which rig then replaces (exec): while the
#                    agent runs, no other process of the step holds the step's variables, the
#                    provider's key among them, so rig's own guard is the only one that matters;
#                    where privileges are dropped, through sudo and this script's lockdown, under
#                    which rig has neither sudo nor the runner's groups (setpriv), and cannot
#                    change what the next step runs from (guarded);
#   run.sh finish    writes the outputs and the summary whatever happened, and ends with rig's code.
# Inputs arrive as INPUT_* variables, so nothing from a workflow or from the model is ever part of
# a command's text.
set -uo pipefail

# --- prepare -------------------------------------------------------------------------------------

dir=''

# A failure before rig runs: said, kept for finish (exit code 3, not ready), and this step fails.
die() {
  echo "rig: $*" >&2
  if [ -n "$dir" ]; then printf 'rig: %s\n' "$*" >"$dir/error"; fi
  exit 3
}

# The release this action's tag is: [workspace.package]'s version in the Cargo.toml beside it.
default_version() {
  sed -n '/^\[workspace\.package\]/,/^\[/{s/^version *= *"\(.*\)".*/\1/p;}' "$GITHUB_ACTION_PATH/Cargo.toml" 2>/dev/null | head -n 1
}

sha256_of() {
  if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d ' ' -f 1; else shasum -a 256 "$1" | cut -d ' ' -f 1; fi
}

# in_range VALUE MAX: a whole number from 1 to MAX, as rig takes it.
in_range() {
  [[ $1 =~ ^[0-9]{1,6}$ ]] && [ "$((10#$1))" -ge 1 ] && [ "$((10#$1))" -le "$2" ]
}

# install-only is on only when it says true: "false" is a value a workflow writes too.
install_only() { [ "${INPUT_INSTALL_ONLY:-}" = true ]; }

validate() {
  local tool
  for tool in jq perl; do command -v "$tool" >/dev/null || die "needs $tool on PATH"; done
  { install_only || [ -n "${INPUT_PROMPT:-}${INPUT_PROMPT_FILE:-}" ]; } || die "give prompt or prompt-file"
  [ -z "${INPUT_MAX_TURNS:-}" ] || in_range "$INPUT_MAX_TURNS" 10000 || die "max-turns is a number from 1 to 10000"
  in_range "${INPUT_TIMEOUT:-900}" 86400 || die "timeout is a number of seconds from 1 to 86400"
  [[ -z ${INPUT_BUDGET:-} || ( $INPUT_BUDGET =~ ^([0-9]+\.?[0-9]*|\.[0-9]+)$ && $INPUT_BUDGET =~ [1-9] ) ]] || die "budget is an amount in dollars above 0"
  [[ -z ${INPUT_MODE:-} || $INPUT_MODE =~ ^[A-Za-z0-9_-]+$ ]] || die "mode is a name"
  [[ -z ${INPUT_PRIVILEGES:-} || $INPUT_PRIVILEGES =~ ^(drop|keep)$ ]] || die "privileges is drop or keep"
  [[ -z ${INPUT_INSTRUCTIONS_FROM:-} || $INPUT_INSTRUCTIONS_FROM =~ ^[0-9A-Za-z._/^~][0-9A-Za-z._/^~-]*$ ]] ||
    die "instructions-from is base or a git revision"
  if [ -n "${INPUT_WORKING_DIRECTORY:-}" ]; then
    cd -- "$INPUT_WORKING_DIRECTORY" 2>/dev/null || die "working-directory does not exist"
  fi
  [ -z "${INPUT_PROMPT_FILE:-}" ] || [ -f "$INPUT_PROMPT_FILE" ] || die "prompt-file does not exist"
  case "${INPUT_SCHEMA:-}" in
    '') ;;
    @*) [ -f "${INPUT_SCHEMA#@}" ] || die "schema file does not exist" ;;
    *) jq -e 'type == "object"' <<<"$INPUT_SCHEMA" >/dev/null 2>&1 || die "schema is not a JSON object" ;;
  esac
}

install_rig() {
  local version=${INPUT_VERSION:-} target base archive bin sums want
  if [ "$version" = system ]; then
    command -v rig >/dev/null || die "version: system, but rig is not on PATH"
    return
  fi
  version=${version#v}
  [ -n "$version" ] || version=$(default_version)
  [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+([.+-][0-9A-Za-z.-]+)?$ ]] || die "no rig release to install (version '$version')"
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
    Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-gnu ;;
    Darwin-*) target=universal-apple-darwin ;;
    *) die "no rig build for $(uname -s) $(uname -m); build it and use version: system" ;;
  esac
  bin=${RUNNER_TEMP:-${TMPDIR:-/tmp}}/rig-bin/$version
  archive=rig-cli-$target.tar.gz
  base=https://github.com/DragonL57/rig/releases/download/v$version
  if [ ! -x "$bin/rig" ]; then
    sums=$(mktemp -d)
    curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$sums/$archive" "$base/$archive" || die "could not download $base/$archive"
    curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$sums/SHA256SUMS" "$base/SHA256SUMS" || die "could not download $base/SHA256SUMS"
    want=$(awk -v name="$archive" '$2 == name || $2 == "*" name { print $1 }' "$sums/SHA256SUMS")
    [ -n "$want" ] || die "SHA256SUMS lists no $archive"
    [ "$(sha256_of "$sums/$archive")" = "$want" ] || die "checksum mismatch for $archive"
    mkdir -p "$bin"
    tar -xzf "$sums/$archive" -C "$bin" rig || die "could not unpack $archive"
    rm -rf "$sums"
  fi
  export PATH="$bin:$PATH"
  [ -z "${GITHUB_PATH:-}" ] || echo "$bin" >>"$GITHUB_PATH"
}

# $NAME and ${NAME} become the variable's value when it is set, in one pass over the text; a name
# that is not set stays as written. Perl only reads %ENV here: nothing in the text is evaluated.
expand() {
  perl -pe 's#\$(?:\{([A-Za-z_][A-Za-z0-9_]*)\}|([A-Za-z_][A-Za-z0-9_]*))#exists $ENV{$1 // $2} ? $ENV{$1 // $2} : $&#ge'
}

# rules FLAG LINES: one --allow or --deny for each non-blank line.
rules() {
  local line
  while IFS= read -r line; do
    line=${line%$'\r'}
    line=${line#"${line%%[![:space:]]*}"}
    line=${line%"${line##*[![:space:]]}"}
    [ -z "$line" ] || cmd+=("$1" "$line")
  done <<<"$2"
}

# A line for the summary, under its table.
note() { printf '%s\n' "$*" >>"$dir/notes"; }

# --- privileges ----------------------------------------------------------------------------------

# A hosted runner's user has passwordless sudo, and the docker group: either reads any process's
# memory, rig's key among them. Dropped, rig and every command it starts run as the same user with
# no supplementary group, nogroup as their group, and no_new_privs, which keeps sudo and every other
# setuid program from raising them; rig is non-dumpable, so no command can read it either. As root
# (a job container's default) there is no unprivileged user of the runner's own to become, so the
# drop does not apply.
can_drop() { [ "$(id -u)" -ne 0 ] && command -v setpriv >/dev/null && sudo -n true >/dev/null 2>&1; }

choose_privileges() {
  local linux=false how=keep
  [ "$(uname -s)" != Linux ] || linux=true
  case "${INPUT_PRIVILEGES:-}" in
    keep) ;;
    drop)
      $linux || die "privileges: drop is for Linux runners"
      can_drop || die "privileges: drop needs a non-root runner with passwordless sudo and setpriv; set privileges: keep"
      how=drop
      ;;
    *)
      if $linux && can_drop; then
        how=drop
      elif $linux; then
        note "rig: privileges kept: no non-root runner with passwordless sudo and setpriv to drop to."
      fi
      ;;
  esac
  echo "$how" >"$dir/privileges"
  # drop asked by name must be the full guarantee or refused (lockdown, where root gets no namespace),
  # not silently degraded; the default degrades with a note where it must.
  if [ "$how" = drop ] && [ "${INPUT_PRIVILEGES:-}" = drop ]; then : >"$dir/drop-required"; fi
}

# Where finish finds its programs: the step's own PATH begins with folders the runner's user may
# write, and so an agent's command, and finish holds the step's variables again.
system_path=/usr/bin:/bin:/usr/sbin:/sbin:/usr/local/bin

# Root, started by sudo from exec with the run's directory: the step's variables sudo dropped or
# changed put back, sudo checked to be gone under setpriv and no service socket left in reach, then
# rig, in namespaces of its own where the system lets root make them (guarded), else in this
# shell's place. The directory comes as an argument: sudo-rs (Ubuntu 26.04's sudo) takes no -E.
lockdown() {
  local run=${1:?} uid=${SUDO_UID:-} group arg args=() var sock drop tool
  local own=(unshare --mount --pid --fork --kill-child --mount-proc --propagation private --)
  dir=$run
  if [ -f "$run/kept" ]; then
    while IFS= read -r -d '' var; do export "${var?}"; done <"$run/kept"
    rm -f -- "$run/kept"
  fi
  unset SUDO_USER SUDO_UID SUDO_GID SUDO_COMMAND SUDO_HOME
  [[ $uid =~ ^[1-9][0-9]*$ ]] || die "privileges: the lockdown was not started by sudo from the runner's user"
  group=$(getent group nogroup 2>/dev/null | cut -d : -f 3)
  [[ $group =~ ^[1-9][0-9]*$ ]] || die "privileges: no nogroup group to run rig with"
  drop=(setpriv --reuid="$uid" --regid="$group" --clear-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all --)
  if "${drop[@]}" sudo -n true >/dev/null 2>&1; then die "privileges: sudo still works without privileges; set privileges: keep"; fi
  # A service's socket the runner reaches by a group or an ACL (docker, containerd) runs anything as
  # root; one that is everyone's by its mode (D-Bus, the journal) does not, so it is skipped — save a
  # socket of a service known to run things as root (docker, containerd, podman, crio), which is
  # refused whatever its mode, so a docker socket left world-writable (a copied `chmod 666` cure for
  # its permission error) is caught too. A socket the dropped user owns is its own (a rootless
  # service running as that user), no way to root, so it is left be.
  # shellcheck disable=SC2086 # the directories are words
  while IFS= read -r -d '' sock; do
    if "${drop[@]}" test -w "$sock"; then die "privileges: rig's commands could still reach $sock; set privileges: keep"; fi
  done < <(find ${RIG_ACTION_SOCKET_DIRS:-/run} -maxdepth 3 -type s ! -user "$uid" \
    \( ! -perm -o+w -o -name docker.sock -o -name containerd.sock -o -name podman.sock -o -name crio.sock \) -print0 2>/dev/null)
  for tool in jq perl; do
    PATH=$system_path command -v "$tool" >/dev/null || die "privileges: $tool is in no system folder ($system_path); set privileges: keep"
  done
  while IFS= read -r -d '' arg; do args+=("$arg"); done <"$run/args"
  # Said only now, past every check above: the drop is in effect and rig is about to run, so a run
  # the lockdown refused never claims it in the summary.
  note "rig: sudo and the runner's groups dropped for rig and every command it runs."
  if ! "${own[@]}" true 2>/dev/null; then
    # drop asked by name promises the last step cannot be changed; without a namespace that cannot be
    # kept, so it is refused, not quietly degraded. The default drops what it can and says the rest.
    if [ -f "$run/drop-required" ]; then
      die "privileges: drop needs a mount namespace this runner denies root; set privileges: keep, or use a runner that allows namespaces"
    fi
    echo "rig: no namespaces here: what a command changes in the runner's own files, the next steps run" >&2
    note "rig: this runner gives no namespaces, so a command could change what the job's next steps run."
    exec "${drop[@]}" "${args[@]}"
  fi
  # unshare ignores the signals a cancelled job sends: they go to the process it started.
  set -m # each in a group of its own, where an interrupt is not ignored
  "${own[@]}" "$BASH" "${BASH_SOURCE[0]}" guarded "$run" "$uid" "$(runner_folder)" "${#drop[@]}" "${drop[@]}" "${args[@]}" <&0 &
  relay "$!" "\$(cat /proc/$!/task/$!/children)"
}

# relay PID TO: waits for PID and ends as it did; a signal meanwhile goes to TO, as a SIGTERM.
relay() {
  local code
  # shellcheck disable=SC2064 # both are known now
  trap "kill -TERM $2 2>/dev/null" INT TERM HUP
  while :; do
    wait "$1"
    code=$?
    kill -0 "$1" 2>/dev/null || exit "$code" # else a signal ended the wait, not the process
  done
}

# The folder of the runner's own programs (bin/Runner.Worker), found among this process's parents.
runner_folder() {
  local pid=$$ exe
  while [ "${pid:-0}" -gt 1 ]; do
    exe=$(readlink "/proc/$pid/exe")
    if [[ $exe == */bin/Runner.Worker ]]; then printf '%s' "${exe%/bin/Runner.Worker}"; return; fi
    pid=$(sed -n 's/^PPid:[[:space:]]*//p' "/proc/$pid/status" 2>/dev/null)
  done
}

# Root, the first process of a mount and a process namespace: what the job's next steps run from
# and who may log in made read-only, then rig started and waited for. The processes a command left behind come to this
# shell, which reaps them; it ends with rig, and the kernel kills the rest, so none of them waits
# for the next step.
# guarded RUN UID RUNNER N DROP... COMMAND...: DROP, N words, is the setpriv line COMMAND runs under.
guarded() {
  local uid=$2 worker=$3 drop=("${@:5:$4}") here=$PWD path at kept=() pins=() logins
  dir=$1
  shift 4
  # This script, the actions of the job, the files the runner reads variables and PATH from, rig
  # itself, and the runner's own programs.
  for path in "$(dirname -- "${BASH_SOURCE[0]}")" "${RUNNER_WORKSPACE:+${RUNNER_WORKSPACE%/*}/_actions}" \
    "${GITHUB_ENV:+${GITHUB_ENV%/*}}" "${RUNNER_TEMP:+$RUNNER_TEMP/rig-bin}" ${worker:+"$worker/bin" "$worker/externals"}; do
    [ -n "$path" ] && [ -d "$path" ] || continue
    kept+=("$(realpath -- "$path")")
  done
  # The event file a later rig step reads the base commit from (instructions-from: base): held so a
  # command cannot point that step at a commit of its own.
  if [ -n "${GITHUB_EVENT_PATH:-}" ] && [ -f "$GITHUB_EVENT_PATH" ]; then
    kept+=("$(realpath -- "$GITHUB_EVENT_PATH")")
  fi
  # The user's own ssh folder: with a key added there, a command logs in to this machine's sshd, and
  # that session is outside of all this, sudo and all. Made here when missing, so no command makes it.
  logins=$(getent passwd "$uid" | cut -d : -f 6)
  if [ -d "$logins" ]; then
    logins=$logins/.ssh
    [ ! -L "$logins" ] || die "privileges: $logins is a link, which a command could point elsewhere; set privileges: keep"
    [ -d "$logins" ] || install -d -m 700 -o "$uid" -g "$(id -g "$uid")" -- "$logins" ||
      die "privileges: could not make $logins; set privileges: keep"
    kept+=("$(realpath -- "$logins")")
  fi
  # A folder above one of them that could be renamed, another put in its place, is held by a mount
  # on itself: the kernel renames no mount point.
  for path in "${kept[@]}"; do
    at=$path
    while [ "$at" != / ]; do
      if "${drop[@]}" test -w "$(dirname -- "$at")"; then pins+=("$at"); fi
      at=$(dirname -- "$at")
    done
  done
  while IFS= read -r -d '' path; do
    mount --rbind -- "$path" "$path" || die "privileges: could not hold $path in place; set privileges: keep"
  done < <(printf '%s\0' ${pins[@]+"${pins[@]}"} | sort -zu)
  for path in "${kept[@]}"; do
    if ! { mount --bind -- "$path" "$path" && mount -o remount,bind,ro -- "$path"; }; then
      die "privileges: could not make $path read-only; set privileges: keep"
    fi
  done
  # The user's service manager starts programs outside of all this: its sockets (D-Bus, systemd's
  # own) go under a fresh tmpfs. The user's own and writable (mode 700), so a program that keeps its
  # runtime files in XDG_RUNTIME_DIR, which the hosted images point here, still runs.
  if [ -d "/run/user/$uid" ]; then
    mount -t tmpfs -o "nosuid,nodev,mode=700,uid=$uid,gid=$(id -g "$uid")" none "/run/user/$uid" ||
      die "privileges: could not replace /run/user/$uid; set privileges: keep"
  fi
  cd -- "$here" || die "privileges: the working directory is gone" # by its path, through the mounts
  set -m
  "$@" <&0 &
  relay "$!" "$!"
}

# The step's variables sudo drops or changes (it resets the environment: PATH, HOME, the key), for
# the lockdown to put back: what sudo gives a command, compared with this shell's own.
keep_lost() {
  sudo -n -- env -0 2>/dev/null | perl -0 -e '
    my %after;
    while (my $kv = <STDIN>) { chomp $kv; my ($k, $v) = split /=/, $kv, 2; $after{$k} = $v }
    for my $k (sort keys %ENV) { print "$k=$ENV{$k}\0" unless exists $after{$k} && $after{$k} eq $ENV{$k} }'
}

# --- instructions --------------------------------------------------------------------------------

# instructions-from: AGENTS.override.md, AGENTS.md and CLAUDE.md, at any depth, and what they import
# from the repository, as a trusted revision has them (a pull request's base): on a pull request
# the checkout is its author's, and rig reads these as instructions. A file the revision lacks is
# removed. Git is told to look past them, so a change made from the tree never carries them.
trusted_instructions() {
  local rev=${INPUT_INSTRUCTIONS_FROM:-} top count
  [ -n "$rev" ] || return 0
  if [ "$rev" = base ]; then
    rev=$(jq -r '.pull_request.base.sha // empty' "${GITHUB_EVENT_PATH:-/dev/null}" 2>/dev/null)
    [ -n "$rev" ] || die "instructions-from: base, but the event has no pull request"
  fi
  top=$(git rev-parse --show-toplevel 2>/dev/null) || die "instructions-from needs a git checkout"
  git cat-file -e "$rev^{commit}" 2>/dev/null ||
    die "instructions-from: $rev is not in the checkout (check out with fetch-depth: 0)"
  count=$(cd -- "$top" && restore_instructions "$rev") || die "instructions-from: could not put back the files of $rev"
  note "rig: instructions from ${rev:0:12} ($count files), not the checkout's."
}

# In any case, as the disk may take it (macOS's opens Agents.md as AGENTS.md, and a long s as an s).
is_instruction() {
  local yes=1
  shopt -s nocasematch
  if [[ $1 =~ (^|/)(AGENT(S|ſ)(\.override)?|CLAUDE)\.md$ ]]; then yes=0; fi
  shopt -u nocasematch
  return "$yes"
}

# A path inside the repository with . and .. resolved; fails when it leaves it.
inside() {
  local part out='' parts
  IFS=/ read -r -a parts <<<"$1"
  for part in ${parts[@]+"${parts[@]}"}; do
    case $part in
      '' | .) ;;
      ..)
        [ -n "$out" ] || return 1
        if [[ $out == */* ]]; then out=${out%/*}; else out=''; fi
        ;;
      *) out=${out:+$out/}$part ;;
    esac
  done
  [ -n "$out" ] && printf '%s' "$out"
}

# PATH in REV with symlinks followed inside the revision, to the file whose text to restore: for a
# link git prints its target's path, not the file it names, so writing that out would lose the rules.
# Fails (the whole restore is then not ready) where a link leaves the revision, names no file or loops.
resolve_link() {
  local rev=$1 path=$2 mode target depth=0
  while [ "$depth" -lt 5 ]; do
    mode=$(git ls-tree "$rev" -- "$path" | cut -c1-6)
    [ "$mode" = 120000 ] || { printf '%s' "$path"; return 0; }
    target=$(git show "$rev:$path") || return 1
    case $target in /*) return 1 ;; esac # an absolute link is not the checkout's
    [[ $path == */* ]] && target=${path%/*}/$target
    path=$(inside "$target") || return 1
    [ "$(git cat-file -t "$rev:$path" 2>/dev/null)" = blob ] || return 1 # nothing there, or a folder
    depth=$((depth + 1))
  done
  return 1
}

# restore_instructions REV, in the repository's top: prints how many files it put back or removed.
# Paths go from git with their end marked by a zero byte: written as lines, git quotes some.
restore_instructions() {
  local rev=$1 paths=() queue=() next path src target depth=0 exclude
  while IFS= read -r -d '' path; do
    if is_instruction "$path"; then paths+=("$path"); fi
  done < <(git ls-tree -r -z --name-only "$rev")
  queue=(${paths[@]+"${paths[@]}"})
  while IFS= read -r -d '' path; do
    if is_instruction "$path" && ! among "$path" ${paths[@]+"${paths[@]}"}; then paths+=("$path"); fi
  done < <(git ls-files -z --cached --others --exclude-standard)
  # What the revision's files import, to the depth rig reads (3), as the revision has it.
  while [ "${#queue[@]}" -gt 0 ] && [ "$depth" -lt 3 ]; do
    next=()
    for path in "${queue[@]}"; do
      # rig reads a link's target but resolves its imports by the named file's own directory, so
      # read the target's text here while keeping $path for the import's path. A link that cannot be
      # followed is left to fail the write below.
      src=$(resolve_link "$rev" "$path") || continue
      while IFS= read -r target; do
        case $target in \~/* | /*) continue ;; esac # the home's and absolute paths are not the checkout's
        [[ $path == */* ]] && target=${path%/*}/$target
        target=$(inside "$target") || continue
        if ! among "$target" "${paths[@]}"; then paths+=("$target") next+=("$target"); fi
      done < <(git show "$rev:$src" 2>/dev/null | sed -n 's/^[[:space:]]*@\([^[:space:]]\{1,\}\)[[:space:]]*$/\1/p')
    done
    queue=(${next[@]+"${next[@]}"})
    depth=$((depth + 1))
  done
  exclude=$(git rev-parse --git-path info/exclude)
  # All removed before any is put back: two names may be one file of the disk.
  for path in ${paths[@]+"${paths[@]}"}; do
    # Never through a link the checkout put on the way.
    target=$path
    while [[ $target == */* ]]; do target=${target%/*}; [ ! -L "$target" ] || return 1; done
    rm -f -- "$path" || return 1
  done
  for path in ${paths[@]+"${paths[@]}"}; do
    if git cat-file -e "$rev:$path" 2>/dev/null; then
      # A symlinked instruction file (AGENTS.md -> CLAUDE.md) is restored by the text it points at,
      # not the link's target path written out as a regular file.
      target=$(resolve_link "$rev" "$path") || return 1
      mkdir -p -- "$(dirname -- "$path")" && git show "$rev:$target" >"$path" || return 1
    fi
    if git --literal-pathspecs ls-files --error-unmatch -- "$path" >/dev/null 2>&1; then
      git update-index --skip-worktree -- "$path" || return 1
    elif [ -e "$path" ]; then
      mkdir -p -- "$(dirname -- "$exclude")" && sed 's/[][*?\\ ]/\\&/g; s|^|/|' <<<"$path" >>"$exclude"
    fi
  done
  echo "${#paths[@]}"
}

# among VALUE LIST...: whether the list has the value.
among() {
  local value=$1 item
  shift
  for item in "$@"; do [ "$item" != "$value" ] || return 0; done
  return 1
}

prepare() {
  local cmd=() extra=()
  dir=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/rig-run-XXXXXX") || die "could not make a directory under RUNNER_TEMP"
  [ -z "${GITHUB_OUTPUT:-}" ] || echo "dir=$dir" >>"$GITHUB_OUTPUT"
  validate
  install_rig
  ! install_only || return 0
  choose_privileges
  trusted_instructions
  : >"$dir/result.txt"
  {
    if [ -n "${INPUT_PROMPT_FILE:-}" ]; then printf '%s\n\n' "$(cat -- "$INPUT_PROMPT_FILE")"; fi
    printf '%s' "${INPUT_PROMPT:-}" | expand
  } >"$dir/prompt.txt"
  pwd >"$dir/cwd"

  # What rig runs with beside the step's own variables: no catalog fetch.
  {
    printf '%s\0' RIG_MODELS_REFRESH=0
    [ -z "${INPUT_PROVIDER:-}" ] || printf 'RIG_PROVIDER=%s\0' "$INPUT_PROVIDER"
    [ -z "${INPUT_MODEL:-}" ] || printf 'RIG_MODEL=%s\0' "$INPUT_MODEL"
    [ -z "${INPUT_REASONING:-}" ] || printf 'RIG_REASONING=%s\0' "$INPUT_REASONING"
  } >"$dir/env"

  cmd+=("$(command -v rig)" exec --json -v -o "$dir/result.txt" --timeout "${INPUT_TIMEOUT:-900}")
  [ -z "${INPUT_MAX_TURNS:-}" ] || cmd+=(--max-turns "$INPUT_MAX_TURNS")
  [ -z "${INPUT_BUDGET:-}" ] || cmd+=(--budget "$INPUT_BUDGET")
  [ -z "${INPUT_SCHEMA:-}" ] || cmd+=(--schema "$INPUT_SCHEMA")
  [ -z "${INPUT_MODE:-}" ] || cmd+=(--mode "$INPUT_MODE")
  rules --allow "${INPUT_ALLOW:-}"
  rules --deny "${INPUT_DENY:-}"
  read -r -d '' -a extra <<<"${INPUT_ARGS:-}" # every line, split on blanks
  # The prompt is stdin (`-`), a file, so no length limit of an argument applies.
  printf '%s\0' "${cmd[@]}" ${extra[@]+"${extra[@]}"} - >"$dir/args"
  [ -z "${GITHUB_OUTPUT:-}" ] || echo "ready=true" >>"$GITHUB_OUTPUT"
}

# --- exec ----------------------------------------------------------------------------------------

# Sourced: this shell becomes rig. The trace goes to the job's log (stderr); stdout is the events.
start() {
  local run=${RIG_RUN:?} arg args=() var
  while IFS= read -r -d '' arg; do args+=("$arg"); done <"$run/args"
  while IFS= read -r -d '' var; do export "${var?}"; done <"$run/env"
  cd -- "$(cat "$run/cwd")" || exit 3
  if [ "$(cat "$run/privileges" 2>/dev/null)" = drop ]; then
    (umask 077 && keep_lost >"$run/kept")
    exec sudo -n -- "$BASH" "${BASH_SOURCE[0]}" lockdown "$run" <"$run/prompt.txt" >"$run/events.jsonl"
  fi
  exec "${args[@]}" <"$run/prompt.txt" >"$run/events.jsonl"
}

# --- finish --------------------------------------------------------------------------------------

# How rig ended: its run.completed event says; with none, rig stopped before the task (no key, a
# bad argument: its trace says which), and a failure here is not ready (apps/server/src/exit.rs).
ended() {
  local code=''
  if [ -s "$run/error" ] || [ -z "$run" ]; then echo 3; return; fi
  [ ! -s "$run/events.jsonl" ] ||
    code=$(jq -R -r 'fromjson? | select(.type == "run.completed") | .exit_code' "$run/events.jsonl" 2>/dev/null | tail -n 1)
  if [ -n "$code" ]; then echo "$code"; elif [ "${RAN:-}" = success ]; then echo 0; else echo 3; fi
}

# redact FILE...: every value of the step's variables named as a secret (*_KEY, *_TOKEN, *_SECRET,
# *_PASSWORD; 16 characters or more) replaced by *** in each file; prints how many were. The model
# can quote what a command printed, and a later job may post the answer.
redact() {
  perl -e '
    my @secrets = grep { length >= 16 } map { $ENV{$_} } grep { /(?:_KEY|_TOKEN|_SECRET|_PASSWORD)\z/ } keys %ENV;
    my $n = 0;
    for my $file (@ARGV) {
      open my $in, "<", $file or next; local $/; my $text = <$in>; close $in;
      my $found = 0;
      $found += ($text =~ s/\Q$_\E/***/g) || 0 for @secrets;
      next unless $found;
      $n += $found;
      open my $out, ">", $file or die "$file: $!"; print $out $text; close $out;
    }
    print $n' "$@"
}

# The calls of the run, each a line: how it ended (✓, ✗, … when no result came), its tool, what it
# did (a command's first line, a patch's files, a search's question, an action), escaped so none
# of it becomes markup.
calls() {
  jq -R -s -r '
    [split("\n")[] | fromjson? | objects] as $events
    | ([$events[] | select(.type == "tool.result") | {key: (.id | tostring), value: .failed}] | from_entries) as $ended
    | [$events[] | select(.type == "tool.call")]
    | (length | tostring) as $n
    | select(length > 0)
    | "<details><summary>Calls (\($n))</summary>\n",
      (.[:200][]
        | (.id | tostring) as $id
        | (if $ended[$id] == true then "✗" elif $ended[$id] == false then "✓" else "…" end) as $mark
        | (if (.arguments | type) == "string" then
              [.arguments | split("\n")[] | capture("^\\*\\*\\* (?<verb>Add|Update|Delete) File: (?<file>.*)$")?
                | "\(.verb | ascii_downcase) \(.file)"] | join(", ")
            else (.arguments.command // .arguments.action // (.arguments | tostring)) | tostring | split("\n")[0]
            end) as $what
        | "- \($mark) \(.name): <code>\($what | .[:160] | gsub("&"; "&amp;") | gsub("<"; "&lt;") | gsub(">"; "&gt;"))</code>"),
      "\n</details>\n"' "$1" 2>/dev/null | head -c 20000
}

finish() {
  local run=${RIG_RUN:-} code status delim fence answer='' last='{}' error='' redacted=0
  if install_only && [ "${PREPARED:-}" = success ]; then exit 0; fi
  # This step holds the key again, and an agent's command could write in the home (jq reads ~/.jq),
  # in folders of PATH, and in the run's directory: no program is taken from there, no link followed.
  export PATH="$system_path:$PATH" HOME=/
  if [ -L "$run" ]; then rm -f -- "$run"; fi
  if [ -n "$run" ]; then find "$run" -mindepth 1 ! -type f -exec rm -rf -- {} + 2>/dev/null; fi
  code=$(ended)
  if [ -n "$run" ]; then redacted=$(redact "$run/result.txt" "$run/events.jsonl"); fi
  case "$code" in
    0) status="done" ;;
    1) status="no-data" ;;
    2) status="out-of-budget" ;;
    3) status="not-ready" ;;
    130) status="interrupted" ;;
    *) status="failed" ;;
  esac
  if [ -n "$run" ] && [ -s "$run/events.jsonl" ]; then
    last=$(jq -R -c 'fromjson? | select(.type == "run.completed")' "$run/events.jsonl" | tail -n 1)
    [ -n "$last" ] || last='{}'
  fi
  field() { jq -r "$1" <<<"$last" 2>/dev/null || echo "$2"; } # a path into the event, else the default
  if [ -n "$run" ] && [ -s "$run/error" ]; then error=$(<"$run/error"); fi
  [ -n "$run" ] || error="rig: the action could not prepare the run"
  [ -n "$error" ] || error=$(field '.error // .data_error // empty' '')
  # Only what rig wrote with -o: with a schema that is the data, or nothing when none matched.
  if [ -n "$run" ] && [ -s "$run/result.txt" ]; then answer=$(<"$run/result.txt"); fi
  if [ "${#answer}" -gt 900000 ]; then
    echo "rig: the answer is too long for an output; it is in result-file" >&2
    answer=''
  fi
  if [ -n "${GITHUB_OUTPUT:-}" ]; then
    {
      printf '%s=%s\n' exit-code "$code" status "$status" turns "$(field '.usage.agent.calls // 0' 0)" \
        cost-usd "$(field '.usage.cost_usd // 0' 0)" result-file "${run:+$run/result.txt}" events-file "${run:+$run/events.jsonl}"
      # A heredoc under a delimiter the answer does not hold: the model cannot add outputs.
      delim="rig_$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
      while [[ $answer == *"$delim"* ]]; do delim="${delim}x"; done
      printf 'result<<%s\n%s\n%s\n' "$delim" "$answer" "$delim"
    } >>"$GITHUB_OUTPUT"
  fi
  {
    printf '### rig: %s\n\n| model | turns | cost | time |\n|---|---|---|---|\n' "$status"
    printf '| %s | %s | $%s | %ss |\n\n' "$(field '.usage.agent.model // "-"' -)" "$(field '.usage.agent.calls // 0' 0)" \
      "$(field '.usage.cost_usd // 0' 0)" "$(($(field '.duration_ms // 0' 0) / 1000))"
    [ -z "$error" ] || printf '%s\n\n' "$error"
    if [ -n "$run" ] && [ -s "$run/notes" ]; then printf '%s\n\n' "$(cat "$run/notes")"; fi
    [ "${redacted:-0}" = 0 ] || printf "rig: %s secrets of the step's variables were replaced by *** in the answer and the events.\n\n" "$redacted"
    if [ -n "$run" ] && [ -s "$run/events.jsonl" ]; then calls "$run/events.jsonl"; fi
    if [ -n "$answer" ] && [ -n "${INPUT_SCHEMA:-}" ]; then
      fence=$'\x60\x60\x60' # three backticks: the data as a JSON block
      printf '<details><summary>Answer</summary>\n\n%sjson\n%s\n%s\n\n</details>\n' "$fence" \
        "$(jq . <<<"$answer" 2>/dev/null | head -c 20000)" "$fence"
    elif [ -n "$answer" ]; then
      printf '<details><summary>Answer</summary>\n\n%s\n\n</details>\n' "${answer:0:20000}"
    fi
  } >>"${GITHUB_STEP_SUMMARY:-/dev/null}"
  exit "$code"
}

case "${1:-}" in
  prepare) prepare ;;
  exec) start ;;
  lockdown) lockdown "${2:-}" ;;
  guarded) shift && guarded "$@" ;;
  finish) finish ;;
  *) die "run.sh prepare, . run.sh exec, or run.sh finish" ;;
esac
