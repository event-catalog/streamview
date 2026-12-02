#!/bin/sh
# Installs streamview: downloads the program for this computer from a GitHub release.
#
#   curl -fsSL https://github.com/event-catalog/streamview/releases/latest/download/install.sh | sh
#
# You can set these variables:
#   STREAMVIEW_VERSION       the version to install, for example 0.1.0. Default: the latest release.
#   STREAMVIEW_INSTALL_DIR   the directory for the program. Default: $HOME/.local/bin
#   STREAMVIEW_REPO          the GitHub repository. Default: event-catalog/streamview
set -eu

# All the work is in a function, so that a download that stops in the middle runs nothing.
main() {
  repo="${STREAMVIEW_REPO:-event-catalog/streamview}"
  version="${STREAMVIEW_VERSION:-latest}"
  dir="${STREAMVIEW_INSTALL_DIR:-$HOME/.local/bin}"

  case "$(uname -s)" in
    Darwin) os="apple-darwin" ;;
    Linux) os="unknown-linux-musl" ;;
    *) fail "this script installs streamview on macOS and Linux only. On other systems, use Docker." ;;
  esac
  case "$(uname -m)" in
    arm64 | aarch64) arch="aarch64" ;;
    x86_64 | amd64) arch="x86_64" ;;
    *) fail "there is no streamview program for this processor: $(uname -m)" ;;
  esac
  target="$arch-$os"
  file="streamview-$target.tar.gz"

  if [ -n "${STREAMVIEW_DOWNLOAD_BASE:-}" ]; then
    base="$STREAMVIEW_DOWNLOAD_BASE"              # for tests
  elif [ "$version" = "latest" ]; then
    base="https://github.com/$repo/releases/latest/download"
  else
    base="https://github.com/$repo/releases/download/v${version#v}"
  fi

  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT

  say "Downloading $file"
  fetch "$base/$file" "$work/$file" || fail "cannot download $base/$file"
  fetch "$base/checksums.txt" "$work/checksums.txt" || fail "cannot download $base/checksums.txt"

  # Do not install a file that is different from the file of the release.
  want="$(grep " $file\$" "$work/checksums.txt" | cut -d ' ' -f 1)"
  [ -n "$want" ] || fail "checksums.txt has no line for $file"
  if command -v sha256sum >/dev/null 2>&1; then
    have="$(sha256sum "$work/$file" | cut -d ' ' -f 1)"
  elif command -v shasum >/dev/null 2>&1; then
    have="$(shasum -a 256 "$work/$file" | cut -d ' ' -f 1)"
  else
    fail "cannot check the download: install sha256sum or shasum"
  fi
  [ "$want" = "$have" ] || fail "the checksum of $file is wrong. Expected $want, got $have"

  tar -xzf "$work/$file" -C "$work"
  mkdir -p "$dir"
  mv "$work/streamview" "$dir/streamview"
  chmod 755 "$dir/streamview"

  say "Installed $("$dir/streamview" --version) in $dir"
  # `streamview update` runs this script. The person then knows the remainder.
  [ -z "${STREAMVIEW_QUIET:-}" ] || return 0
  case ":$PATH:" in
    *":$dir:"*) ;;
    *)
      say ""
      say "$dir is not on your path. Add this line to the configuration file of your shell:"
      say "  export PATH=\"$dir:\$PATH\""
      ;;
  esac
  say ""
  say "To start, run:  streamview demo"
  say "The commands 'streamview kafka' and 'streamview nats' also need Node.js."
}

say() { printf '%s\n' "$1"; }
fail() { printf 'install.sh: %s\n' "$1" >&2; exit 1; }
fetch() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then
    wget -q "$1" -O "$2"
  else
    fail "install curl or wget"
  fi
}

main "$@"
