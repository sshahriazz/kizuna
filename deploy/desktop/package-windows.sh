#!/usr/bin/env bash
# Packs a built kizuna-desktop.exe into a per-user installer (NSIS) and a
# portable .zip. Runs in Git Bash on Windows (the release workflow), or
# anywhere with makensis.
#
#   deploy/desktop/package-windows.sh <kizuna-desktop.exe> <out-dir>
#
# Environment:
#   CHANNEL   dev | prod | local (default local)
#   VERSION   e.g. 0.1.0 or 0.1.0-dev.12 (default: Cargo's)
#   ARCH      x64 | arm64 (file-name suffix; default x64)
#   MAKENSIS  path to makensis (default: on PATH)
set -euo pipefail

binary=${1:?usage: package-windows.sh <exe> <out-dir>}
out=${2:?usage: package-windows.sh <exe> <out-dir>}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)

channel=${CHANNEL:-local}
version=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)}
arch=${ARCH:-x64}
makensis=${MAKENSIS:-makensis}

case $channel in
  dev) name="Kizuna Dev"; id="app.bitbound.kizuna.dev"; icons="$here/icons/dev" ;;
  prod | local) name="Kizuna"; id="app.bitbound.kizuna"; icons="$here/icons/prod" ;;
  *) echo "CHANNEL must be dev, prod or local, not '$channel'" >&2; exit 1 ;;
esac
file_name="${name// /-}-$version-windows-$arch"
mkdir -p "$out"
out=$(cd "$out" && pwd)
# Absolute: makensis resolves relative paths from the .nsi's folder.
binary="$(cd "$(dirname "$binary")" && pwd)/$(basename "$binary")"

# makensis wants Windows paths in Git Bash.
native() { if command -v cygpath >/dev/null; then cygpath -w "$1"; else echo "$1"; fi; }

"$makensis" -V2 \
  "-DNAME=$name" "-DID=$id" "-DVERSION=$version" \
  "-DBINARY=$(native "$binary")" "-DICON=$(native "$icons/windows.ico")" \
  "-DOUTFILE=$(native "$out/$file_name-setup.exe")" \
  "$(native "$here/kizuna.nsi")"
echo "$out/$file_name-setup.exe"

# Portable: unzip and run, nothing installed.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/$name"
cp "$binary" "$work/$name/kizuna-desktop.exe"
(cd "$work" && 7z a -tzip -bso0 "$out/$file_name-portable.zip" "$name")
echo "$out/$file_name-portable.zip"
