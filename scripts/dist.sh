#!/bin/sh
# Builds release archives into dist/: one per target, named the way install.sh looks them up,
# plus SHA256SUMS. CI (.github/workflows/release.yml) runs it once per platform; it needs only
# what the runners have: cargo with rustup, and tar.
#
#   scripts/dist.sh                            # every target this host builds
#   scripts/dist.sh x86_64-unknown-linux-gnu   # just these
#
# Host targets: Linux x86_64 (glibc), and Windows x86_64 from Git's bash.
#
# Archives: rig-cli-<target>.tar.gz holding rig (rig.exe for Windows), README.md and LICENSE at
# the top level. Windows has had a tar of its own since Windows 10.
set -eu

cd "$(dirname "$0")/.."
root=$(pwd)
dist="$root/dist"
# Where cargo puts the builds: CARGO_TARGET_DIR when set, as cargo itself does.
target_dir=${CARGO_TARGET_DIR:-target}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

host_targets() {
  case "$(uname -s)" in
    Linux)
      [ "$(uname -m)" = x86_64 ] || {
        echo "dist.sh: no Linux release for $(uname -m); only x86_64 is built" >&2
        exit 1
      }
      echo x86_64-unknown-linux-gnu
      ;;
    MINGW* | MSYS*) echo x86_64-pc-windows-msvc ;;
    *)
      echo "dist.sh: no release targets for $(uname -s); name them as arguments" >&2
      exit 1
      ;;
  esac
}

# Prints the SHA-256 of a file as `<hash>  <name>`, with whichever tool the host has (on Windows
# sha256sum marks a binary file with a `*`, which is taken out).
sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | sed 's/ \*/  /'
  else
    shasum -a 256 "$1"
  fi
}

# package NAME BINARY: stages the binary with the docs and archives them into dist/ as
# rig-NAME.tar.gz. NAME is a target. The loop's own `target` is not touched: the variables are
# global in sh.
package() {
  name=$1
  binary=$2
  stage=$(mktemp -d)
  # The binary's own name: rig, or rig.exe.
  program=$(basename "$binary")
  cp "$binary" "$stage/$program"
  archive="rig-cli-$name.tar.gz"
  cp README.md LICENSE "$stage/"
  rm -f "$dist/$archive"
  tar -C "$stage" -czf "$dist/$archive" "$program" README.md LICENSE
  rm -rf "$stage"
  echo "packaged $archive"
}

targets=${*:-$(host_targets)}
rm -rf "$dist"
mkdir -p "$dist"

for target in $targets; do
  # Idempotent, and installs the target when building on a fresh machine.
  if command -v rustup >/dev/null 2>&1; then
    rustup target add "$target" >/dev/null
  fi
  cargo build --release --locked --target "$target"
  case "$target" in
    *-windows-*) package "$target" "$target_dir/$target/release/rig.exe" ;;
    *) package "$target" "$target_dir/$target/release/rig" ;;
  esac
done

(
  cd "$dist"
  for archive in rig-cli-*; do sha256 "$archive"; done >SHA256SUMS
)
echo "rig $version -> dist/"
ls -l "$dist"
