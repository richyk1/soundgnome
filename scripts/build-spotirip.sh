#!/usr/bin/env bash
# Provision the pinned SpotiRip Lossless release binary into target/release.
#
# Go 1.27 is not installed on this host, so instead of compiling the submodule
# this fetches the release asset matching the version pinned in the submodule
# source, verifies its published sha256, and installs it atomically. Re-runs
# skip the download when the binary already matches.
set -euo pipefail
umask 022

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC="$ROOT/libs/SpotiRip-Lossless"
OUT="$ROOT/target/release"
BIN="$OUT/spotirip-lossless"

if [ ! -f "$SRC/cmd/spotirip-lossless/update.go" ]; then
  git -C "$ROOT" submodule update --init --recursive -- libs/SpotiRip-Lossless
fi
if [ ! -f "$SRC/cmd/spotirip-lossless/update.go" ]; then
  echo "SpotiRip Lossless submodule is missing: $SRC/cmd/spotirip-lossless/update.go" >&2
  exit 1
fi

version="$(sed -n 's/^const currentVersion = "\(.*\)"$/\1/p' "$SRC/cmd/spotirip-lossless/update.go" | head -n 1)"
if [ -z "$version" ]; then
  echo "Could not read currentVersion from $SRC/cmd/spotirip-lossless/update.go" >&2
  exit 1
fi

if [ -x "$BIN" ] && [ "$("$BIN" --version 2>/dev/null || true)" = "$version" ]; then
  echo "SpotiRip Lossless $version already built"
  exit 0
fi

arch="$(uname -m)"
if [ "$arch" != "x86_64" ]; then
  echo "SpotiRip Lossless release assets only exist for linux-amd64 (found $arch)" >&2
  exit 1
fi

asset="spotirip-lossless-linux-amd64.tar.gz"
url="https://github.com/mcbabel/SpotiRip-Lossless/releases/download/v${version}/${asset}"

tmp="$(mktemp -d)"
cleanup() {
  rm -rf -- "$tmp"
  rm -f -- "$BIN.tmp"
}
trap cleanup EXIT

curl -fSL --retry 3 -o "$tmp/$asset" "$url"
curl -fSL --retry 3 -o "$tmp/$asset.sha256" "$url.sha256"
(cd "$tmp" && sha256sum -c "$asset.sha256")
tar -xzf "$tmp/$asset" -C "$tmp"

mkdir -p "$OUT"
install -m 755 "$tmp/spotirip-lossless-linux-amd64/spotirip-lossless" "$BIN.tmp"

installed="$("$BIN.tmp" --version 2>/dev/null || true)"
if [ "$installed" != "$version" ]; then
  echo "Downloaded SpotiRip Lossless reports version '$installed', expected '$version'" >&2
  exit 1
fi

mv -f -- "$BIN.tmp" "$BIN"
if [ "$("$BIN" --version 2>/dev/null || true)" != "$version" ]; then
  echo "SpotiRip Lossless smoke check failed at $BIN" >&2
  exit 1
fi
echo "SpotiRip Lossless $version ready at $BIN"
