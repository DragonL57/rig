# shellcheck shell=sh
# The linters scripts/check runs, at pinned versions: downloaded once into a cache and checked
# against their SHA-256 before first use, never installed system-wide. A linter's version decides
# what it reports, so the one on a person's PATH (Homebrew's, the runner's) is never used: a
# laptop and CI read the same code the same way. Sourced by scripts/check.
#
# The cache is $RIG_TOOLS_DIR, else $XDG_CACHE_HOME/rig/tools, else ~/.cache/rig/tools. A new
# version is a new row with the release's published SHA-256 (actionlint's, jq's and gitleaks'
# checksum files, GitHub's asset digests for shellcheck, yq's `checksums` file, column SHA-256).

tools_dir=${RIG_TOOLS_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/rig/tools}

# name version platform archive-member url sha256 (member `-`: the download is the binary)
tool_table() {
  cat <<'EOF'
shellcheck 0.12.0 darwin-arm64 shellcheck-v0.12.0/shellcheck https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.darwin.aarch64.tar.gz c014f7e5f766d68c9ce6f2cd322f8c2b7e531dc7ad7f008b30ec76b6d606a307
shellcheck 0.12.0 darwin-amd64 shellcheck-v0.12.0/shellcheck https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.darwin.x86_64.tar.gz 5d7d970bb3b1f4bbc085bb832931732628969873df9e13678cd0204ab540fc65
shellcheck 0.12.0 linux-amd64 shellcheck-v0.12.0/shellcheck https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.linux.x86_64.tar.gz 11b3672390576d2dc9d7172d52d51a90f917100b07e0f840a1a96bcc6bc9294e
shellcheck 0.12.0 linux-arm64 shellcheck-v0.12.0/shellcheck https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.linux.aarch64.tar.gz 67c620344c90f87fe229844d537bc45499c9e6bb93efeb136d0ccf05b6f51aed
actionlint 1.7.12 darwin-arm64 actionlint https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_darwin_arm64.tar.gz aba9ced2dee8d27fecca3dc7feb1a7f9a52caefa1eb46f3271ea66b6e0e6953f
actionlint 1.7.12 darwin-amd64 actionlint https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_darwin_amd64.tar.gz 5b44c3bc2255115c9b69e30efc0fecdf498fdb63c5d58e17084fd5f16324c644
actionlint 1.7.12 linux-amd64 actionlint https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_linux_amd64.tar.gz 8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8
actionlint 1.7.12 linux-arm64 actionlint https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_linux_arm64.tar.gz 325e971b6ba9bfa504672e29be93c24981eeb1c07576d730e9f7c8805afff0c6
yq 4.55.1 darwin-arm64 - https://github.com/mikefarah/yq/releases/download/v4.55.1/yq_darwin_arm64 62907c8dd0e5b1679716271c7f9b1e21f09678f0a2d3b02cbad27d86b3189c13
yq 4.55.1 darwin-amd64 - https://github.com/mikefarah/yq/releases/download/v4.55.1/yq_darwin_amd64 112156510d0b78a31ed1a6dc7277bf6c7e7b8914a5792e6df3864614e2947a4d
yq 4.55.1 linux-amd64 - https://github.com/mikefarah/yq/releases/download/v4.55.1/yq_linux_amd64 6e92be74575f4a03255b0aff9f7fcba37071a26c955387d4f62ca21ed4e190e9
yq 4.55.1 linux-arm64 - https://github.com/mikefarah/yq/releases/download/v4.55.1/yq_linux_arm64 69d0349df0e6b6bcedc7261d4672c09169505fbbbce277e4a20dcec8ee7580e9
jq 1.8.2 darwin-arm64 - https://github.com/jqlang/jq/releases/download/jq-1.8.2/jq-macos-arm64 2d75340ba57a4b4b4c8708a21c2dc8e958a48aaa8bba13b27f77f6e4c0eca07e
jq 1.8.2 darwin-amd64 - https://github.com/jqlang/jq/releases/download/jq-1.8.2/jq-macos-amd64 e94b266e3c26690550006abe63152b782280f4e14374accdf04cbde844f00bc0
jq 1.8.2 linux-amd64 - https://github.com/jqlang/jq/releases/download/jq-1.8.2/jq-linux-amd64 b1c22172dd303f3be49e935aa56aa48a8b7a46e0bc838b4997d3bb451495870f
jq 1.8.2 linux-arm64 - https://github.com/jqlang/jq/releases/download/jq-1.8.2/jq-linux-arm64 8b85c817833814ddca00a144c33705546355afccf0cf39b188f3cdb48b852309
gitleaks 8.30.1 darwin-arm64 gitleaks https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_darwin_arm64.tar.gz b40ab0ae55c505963e365f271a8d3846efbc170aa17f2607f13df610a9aeb6a5
gitleaks 8.30.1 darwin-amd64 gitleaks https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_darwin_x64.tar.gz dfe101a4db2255fc85120ac7f3d25e4342c3c20cf749f2c20a18081af1952709
gitleaks 8.30.1 linux-amd64 gitleaks https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_linux_x64.tar.gz 551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb
gitleaks 8.30.1 linux-arm64 gitleaks https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_linux_arm64.tar.gz e4a487ee7ccd7d3a7f7ec08657610aa3606637dab924210b3aee62570fb4b080
EOF
}

# This machine as the table names it.
tool_platform() {
  case "$(uname -s)" in
    Darwin) tool_os=darwin ;;
    Linux) tool_os=linux ;;
    *) tool_os=unknown ;;
  esac
  case "$(uname -m)" in
    arm64 | aarch64) tool_arch=arm64 ;;
    x86_64 | amd64) tool_arch=amd64 ;;
    *) tool_arch=unknown ;;
  esac
  printf '%s-%s\n' "$tool_os" "$tool_arch"
}

tool_sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  else
    shasum -a 256 "$1" | cut -d' ' -f1
  fi
}

# Prints the path of a pinned tool, fetching it first when the cache lacks it. Progress and
# failures go to stderr; a download whose hash differs is deleted and fails.
tool() {
  tool_row=$(tool_table | awk -v name="$1" -v platform="$(tool_platform)" \
    '$1 == name && $3 == platform')
  if [ -z "$tool_row" ]; then
    echo "check: no pinned $1 for $(tool_platform) (scripts/checks/tools.sh)" >&2
    return 1
  fi
  # shellcheck disable=SC2086 # the row is six words
  set -- $tool_row
  tool_bin="$tools_dir/$1-$2/$1"
  if [ -x "$tool_bin" ]; then
    printf '%s\n' "$tool_bin"
    return 0
  fi
  echo "check: fetching $1 $2 into $tools_dir" >&2
  tool_part="$tools_dir/.part-$1-$$"
  rm -rf "$tool_part"
  mkdir -p "$tool_part" || return 1
  if ! curl --proto '=https' --tlsv1.2 -fsSL --retry 2 -o "$tool_part/download" "$5"; then
    rm -rf "$tool_part"
    echo "check: could not download $5" >&2
    return 1
  fi
  tool_got=$(tool_sha256 "$tool_part/download")
  if [ "$tool_got" != "$6" ]; then
    rm -rf "$tool_part"
    echo "check: $5 has SHA-256 $tool_got, expected $6; not used" >&2
    return 1
  fi
  # The archive unpacks into a directory of its own: a member named as the tool (actionlint's)
  # would otherwise be moved onto itself, which GNU mv refuses.
  if [ "$4" = - ]; then
    mv "$tool_part/download" "$tool_part/$1"
  elif ! mkdir "$tool_part/unpacked" ||
    ! tar -xzf "$tool_part/download" -C "$tool_part/unpacked" "$4" ||
    ! mv "$tool_part/unpacked/$4" "$tool_part/$1"; then
    rm -rf "$tool_part"
    return 1
  fi
  chmod +x "$tool_part/$1"
  mkdir -p "$(dirname "$tool_bin")"
  # A rename, so a check running beside this one never sees half a binary.
  mv "$tool_part/$1" "$tool_bin.$$" && mv "$tool_bin.$$" "$tool_bin"
  rm -rf "$tool_part"
  printf '%s\n' "$tool_bin"
}
