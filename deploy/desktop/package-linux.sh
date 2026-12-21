#!/usr/bin/env bash
# Packs a built kizuna-desktop (Wayland and X11 in one binary) into a .deb
# (Debian, Ubuntu) and an AppImage (any distribution).
#
#   deploy/desktop/package-linux.sh <binary> <out-dir>
#
# Environment:
#   CHANNEL       dev | prod | local (default local)
#   VERSION       e.g. 0.1.0 or 0.1.0-dev.12 (default: Cargo's)
#   ARCH          x86_64 (default: uname -m)
#   APPIMAGETOOL  path to appimagetool; unset = no AppImage
set -euo pipefail

binary=${1:?usage: package-linux.sh <binary> <out-dir>}
out=${2:?usage: package-linux.sh <binary> <out-dir>}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)

channel=${CHANNEL:-local}
version=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)}
arch=${ARCH:-$(uname -m)}

case $channel in
  dev) name="Kizuna Dev"; id="app.bitbound.kizuna.dev"; command="kizuna-desktop-dev"; package="kizuna-desktop-dev"; icons="$here/icons/dev" ;;
  prod | local) name="Kizuna"; id="app.bitbound.kizuna"; command="kizuna-desktop"; package="kizuna-desktop"; icons="$here/icons/prod" ;;
  *) echo "CHANNEL must be dev, prod or local, not '$channel'" >&2; exit 1 ;;
esac
case $arch in
  x86_64) deb_arch=amd64 ;;
  aarch64 | arm64) deb_arch=arm64 ;;
  *) echo "unknown ARCH '$arch'" >&2; exit 1 ;;
esac
file_name="${name// /-}-$version-linux-$arch"
# Debian versions sort "~" before anything: 0.1.0~dev.12 < 0.1.0.
deb_version=${version/-/\~}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

desktop_entry() { # exec icon
  cat <<DESKTOP
[Desktop Entry]
Type=Application
Name=$name
GenericName=Team chat
Comment=Deep bonds, instant conversations
Exec=$1 %U
Icon=$2
Terminal=false
Categories=Network;Chat;InstantMessaging;
MimeType=x-scheme-handler/kizuna;
StartupWMClass=$id
DESKTOP
}

# ── .deb ──────────────────────────────────────────────────────────────────
pkg="$work/deb"
install -Dm755 "$binary" "$pkg/usr/bin/$command"
for size in 128 256 512; do
  install -Dm644 "$icons/linux-$size.png" "$pkg/usr/share/icons/hicolor/${size}x$size/apps/$id.png"
done
mkdir -p "$pkg/usr/share/applications" "$pkg/DEBIAN"
desktop_entry "$command" "$id" >"$pkg/usr/share/applications/$id.desktop"
size_kb=$(du -sk "$pkg/usr" | cut -f1)
cat >"$pkg/DEBIAN/control" <<CONTROL
Package: $package
Version: $deb_version
Architecture: $deb_arch
Maintainer: Kizuna <noreply@bitbound.app>
Installed-Size: $size_kb
Depends: libc6 (>= 2.35), libfontconfig1, libfreetype6, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libxcb1, libvulkan1
Section: net
Priority: optional
Description: $name desktop client
 Team chat: channels, threads, direct messages. Runs on Wayland and X11.
CONTROL
# xz: every dpkg reads it (zstd needs Debian 12 or Ubuntu 21.10+).
dpkg-deb -Zxz --root-owner-group --build "$pkg" "$out/$file_name.deb" >/dev/null
echo "$out/$file_name.deb"

# ── AppImage ──────────────────────────────────────────────────────────────
if [[ -n ${APPIMAGETOOL:-} ]]; then
  dir="$work/$name.AppDir"
  install -Dm755 "$binary" "$dir/usr/bin/$command"
  install -Dm644 "$icons/linux-256.png" "$dir/$id.png"
  desktop_entry "$command" "$id" >"$dir/$id.desktop"
  ln -s "usr/bin/$command" "$dir/AppRun"
  # Runs without FUSE (CI containers): the tool unpacks itself.
  APPIMAGE_EXTRACT_AND_RUN=1 ARCH=$arch "$APPIMAGETOOL" --no-appstream "$dir" \
    "$out/$file_name.AppImage" >/dev/null
  echo "$out/$file_name.AppImage"
fi
