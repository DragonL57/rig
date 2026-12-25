#!/bin/sh
set -eu

die() {
  printf 'install.sh: %s\n' "$*" >&2
  exit 1
}

validate_version_chars() {
  case "$1" in
    ''|*[!ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789._-]*)
      return 1
      ;;
  esac
  return 0
}

escape_dq() {
  printf '%s' "$1" | sed 's/[\\"$`]/\\&/g'
}

escape_sq() {
  printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e "s/'/\\\\'/g"
}

line_in_file() {
  line_file=$1
  line_wanted=$2
  [ -f "$line_file" ] || return 1
  while IFS= read -r existing || [ -n "${existing:-}" ]; do
    if [ "$existing" = "$line_wanted" ]; then
      return 0
    fi
  done < "$line_file"
  return 1
}

work_dir=
stage_dir=
cleanup() {
  if [ -n "${work_dir:-}" ]; then
    rm -rf "$work_dir" || true
  fi
  if [ -n "${stage_dir:-}" ]; then
    rm -rf "$stage_dir" || true
  fi
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

version_raw=${RIG_VERSION:-latest}
download_base=${RIG_DOWNLOAD_BASE:-https://github.com/DragonL57/rig/releases/download}

if [ -z "${RIG_INSTALL_DIR:-}" ]; then
  if [ -z "${HOME:-}" ]; then
    die "HOME is not set; set RIG_INSTALL_DIR"
  fi
  install_dir="$HOME/.local"
else
  install_dir=$RIG_INSTALL_DIR
fi

case "$download_base" in
  https://*|file://*) ;;
  *) die "invalid RIG_DOWNLOAD_BASE (must start with https:// or file://): $download_base" ;;
esac

if [ "$version_raw" != "latest" ]; then
  if ! validate_version_chars "$version_raw"; then
    die "invalid RIG_VERSION: $version_raw"
  fi
  version=${version_raw#v}
  if [ -z "$version" ]; then
    die "invalid RIG_VERSION: $version_raw"
  fi
  tag="v$version"
fi

os=$(uname -s)
arch=$(uname -m)
case "$os:$arch" in
  Linux:x86_64|Linux:amd64) target=x86_64-unknown-linux-gnu ;;
  Linux:aarch64|Linux:arm64) target=aarch64-unknown-linux-gnu ;;
  Darwin:x86_64|Darwin:amd64) target=x86_64-apple-darwin ;;
  Darwin:aarch64|Darwin:arm64) target=aarch64-apple-darwin ;;
  *) die "unsupported platform: $os $arch" ;;
esac

command -v curl >/dev/null 2>&1 || die "missing required tool: curl"
command -v tar >/dev/null 2>&1 || die "missing required tool: tar"
if command -v sha256sum >/dev/null 2>&1; then
  sha_cmd=sha256sum
elif command -v shasum >/dev/null 2>&1; then
  sha_cmd=shasum
else
  die "missing required tool: sha256sum or shasum"
fi

if [ "$version_raw" = "latest" ]; then
  latest_url="https://github.com/DragonL57/rig/releases/latest"
  effective_url=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$latest_url") ||
    die "failed to resolve latest release from $latest_url"
  check_url=${effective_url:-$latest_url}
  url_path=${check_url%%[?]*}
  url_path=${url_path%%#*}
  url_path=${url_path%/}
  tag=${url_path##*/}
  case "$tag" in
    v?*) ;;
    *) die "no v<version> tag in resolved URL: $check_url" ;;
  esac
  version=${tag#v}
  if ! validate_version_chars "$version"; then
    die "no v<version> tag in resolved URL: $check_url"
  fi
fi

work_dir=$(mktemp -d "${TMPDIR:-/tmp}/rig-install.XXXXXX") ||
  die "failed to create temporary directory"
asset="rig-$version-$target.tar.gz"
asset_url="$download_base/$tag/$asset"
sums_url="$download_base/$tag/SHA256SUMS"

curl -fsSL -o "$work_dir/$asset" "$asset_url" ||
  die "failed to download $asset_url"
curl -fsSL -o "$work_dir/SHA256SUMS" "$sums_url" ||
  die "failed to download $sums_url"

expected_hash=
while IFS= read -r sum_line || [ -n "${sum_line:-}" ]; do
  sum_trimmed=${sum_line#"${sum_line%%[![:space:]]*}"}
  [ -n "$sum_trimmed" ] || continue
  sum_hash=${sum_trimmed%%[[:space:]]*}
  sum_rest=${sum_trimmed#"$sum_hash"}
  sum_rest=${sum_rest#"${sum_rest%%[![:space:]]*}"}
  sum_name=${sum_rest%%[[:space:]]*}
  sum_name=${sum_name#\*}
  if [ "$sum_name" = "$asset" ]; then
    expected_hash=$sum_hash
    break
  fi
done < "$work_dir/SHA256SUMS"

if [ -z "$expected_hash" ]; then
  die "no checksum entry for $asset in $sums_url"
fi

if [ "$sha_cmd" = "sha256sum" ]; then
  hash_output=$("$sha_cmd" "$work_dir/$asset") ||
    die "failed to compute checksum for $asset"
else
  hash_output=$("$sha_cmd" -a 256 "$work_dir/$asset") ||
    die "failed to compute checksum for $asset"
fi
actual_hash=${hash_output%%[[:space:]]*}

if [ "$actual_hash" != "$expected_hash" ]; then
  die "checksum mismatch for $asset: expected $expected_hash, got $actual_hash"
fi

tar -tzf "$work_dir/$asset" > "$work_dir/members.txt" ||
  die "failed to list tarball $asset"
while IFS= read -r member || [ -n "${member:-}" ]; do
  case "$member" in
    /*) die "unsafe tarball member (absolute path): $member" ;;
  esac
  case "/$member/" in
    */../*) die "unsafe tarball member (.. path segment): $member" ;;
  esac
done < "$work_dir/members.txt"

mkdir -p "$work_dir/extract" || die "failed to create extraction directory"
tar --no-same-owner -xzf "$work_dir/$asset" -C "$work_dir/extract" ||
  die "failed to extract tarball $asset"

package_dir="$work_dir/extract/rig-$version-$target"
[ -f "$package_dir/rig" ] || die "missing rig binary: $package_dir/rig"
[ -f "$package_dir/harness/contract.md" ] ||
  die "missing harness contract: $package_dir/harness/contract.md"

mkdir -p "$install_dir/bin" "$install_dir/share/rig" ||
  die "failed to create install directories under $install_dir"
stage_dir=$(mktemp -d "$install_dir/.rig-install.XXXXXX") ||
  die "failed to create staging directory under $install_dir"

cp "$package_dir/rig" "$stage_dir/rig" || die "failed to stage rig binary"
chmod 755 "$stage_dir/rig" || die "failed to make staged rig executable"
cp -R "$package_dir/harness" "$stage_dir/harness" || die "failed to stage harness"

binary_path="$install_dir/bin/rig"
mv -f "$stage_dir/rig" "$binary_path" || die "failed to install $binary_path"

harness_target="$install_dir/share/rig/harness"
harness_old="$install_dir/share/rig/harness.old"
if [ -e "$harness_old" ] || [ -L "$harness_old" ]; then
  rm -rf "$harness_old" || die "failed to remove stale $harness_old"
fi
had_old_harness=0
if [ -e "$harness_target" ] || [ -L "$harness_target" ]; then
  mv "$harness_target" "$harness_old" ||
    die "failed to move existing harness to $harness_old"
  had_old_harness=1
fi
if ! mv "$stage_dir/harness" "$harness_target"; then
  if [ "$had_old_harness" = "1" ]; then
    mv "$harness_old" "$harness_target" || true
  fi
  die "failed to install harness to $harness_target"
fi
if [ "$had_old_harness" = "1" ]; then
  rm -rf "$harness_old" || die "failed to remove $harness_old"
fi

printf 'installed rig %s to %s; harness at %s\n' "$version" "$binary_path" "$harness_target"

bin_dir="$install_dir/bin"
escaped_bin_dir=$(escape_dq "$bin_dir")
escaped_fish_bin_dir=$(escape_sq "$bin_dir")
modify_path=1
on_path=0
if printf ':%s:' "${PATH:-}" | grep -Fq -e ":$bin_dir:"; then
  on_path=1
  modify_path=0
fi
no_modify_path=${RIG_NO_MODIFY_PATH:-}
if [ -n "$no_modify_path" ] && [ "$no_modify_path" != "0" ]; then
  modify_path=0
fi

shell_name=${SHELL:-}
case "$shell_name" in
  *fish)
    path_line="fish_add_path '$escaped_fish_bin_dir'"
    ;;
  *)
    path_line="export PATH=\"$escaped_bin_dir:\$PATH\""
    ;;
esac

if [ "$modify_path" = "1" ]; then
  if [ -z "${HOME:-}" ]; then
    die "HOME is not set; cannot update shell config (set RIG_NO_MODIFY_PATH=1 and add $bin_dir to PATH)"
  fi
  case "$shell_name" in
    *zsh)
      config_file="$HOME/.zshrc"
      ;;
    *fish)
      config_file="$HOME/.config/fish/config.fish"
      mkdir -p "$HOME/.config/fish" ||
        die "failed to create $HOME/.config/fish"
      ;;
    *)
      if [ -f "$HOME/.bashrc" ]; then
        config_file="$HOME/.bashrc"
      else
        config_file="$HOME/.profile"
      fi
      ;;
  esac
  if ! line_in_file "$config_file" "$path_line"; then
    if [ -s "$config_file" ]; then
      printf '\n# rig\n%s\n' "$path_line" >> "$config_file" ||
        die "failed to update $config_file"
    else
      printf '# rig\n%s\n' "$path_line" >> "$config_file" ||
        die "failed to update $config_file"
    fi
    printf 'updated %s\n' "$config_file"
    printf 'open a new shell or run: source %s\n' "$config_file"
  else
    printf 'PATH entry already in %s; open a new shell or run: source %s\n' "$config_file" "$config_file"
  fi
elif [ "$on_path" = "1" ]; then
  printf 'PATH already contains %s\n' "$bin_dir"
else
  printf 'add this line to your shell config:\n%s\n' "$path_line"
fi
