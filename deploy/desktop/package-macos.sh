#!/usr/bin/env bash
# Packs a built kizuna-desktop into "Kizuna.app" (or "Kizuna Dev.app") inside a
# .dmg with an Applications shortcut. macOS tools only (sips, iconutil,
# codesign, hdiutil).
#
#   deploy/desktop/package-macos.sh <binary> <out-dir>
#
# Environment:
#   CHANNEL       dev | prod | local (default local; names and icon follow it)
#   VERSION       shown version, e.g. 0.1.0 or 0.1.0-dev.12 (default: Cargo's)
#   BUILD         CFBundleVersion, a number (default 1)
#   ARCH          file-name suffix (default: this Mac's, arm64 or x86_64)
#   MACOS_SIGNING_IDENTITY  a Developer ID to sign with; unset = ad-hoc
#                 (testers then allow it once in Privacy & Security)
set -euo pipefail

binary=${1:?usage: package-macos.sh <binary> <out-dir>}
out=${2:?usage: package-macos.sh <binary> <out-dir>}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)

channel=${CHANNEL:-local}
version=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)}
build=${BUILD:-1}
arch=${ARCH:-$(uname -m)}
short_version=${version%%-*} # CFBundleShortVersionString: numbers only

case $channel in
  dev) name="Kizuna Dev"; id="app.bitbound.kizuna.dev"; icons="$here/icons/dev"; scheme="kizuna-dev" ;;
  prod | local) name="Kizuna"; id="app.bitbound.kizuna"; icons="$here/icons/prod"; scheme="kizuna" ;;
  *) echo "CHANNEL must be dev, prod or local, not '$channel'" >&2; exit 1 ;;
esac
file_name="${name// /-}-$version-macos-$arch"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/stage/$name.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$out"

cp "$binary" "$app/Contents/MacOS/kizuna-desktop"
chmod 755 "$app/Contents/MacOS/kizuna-desktop"

# The icon: every size macOS asks for, from the 1024-px master (make_icons.py).
set_dir="$work/AppIcon.iconset"
mkdir -p "$set_dir"
for size in 16 32 128 256 512; do
  sips -z $size $size "$icons/macos.png" --out "$set_dir/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z $double $double "$icons/macos.png" --out "$set_dir/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$set_dir" -o "$app/Contents/Resources/AppIcon.icns"

cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleDisplayName</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>$id</string>
  <key>CFBundleExecutable</key><string>kizuna-desktop</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$short_version</string>
  <key>CFBundleVersion</key><string>$build</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.social-networking</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>LSFileQuarantineEnabled</key><true/>
  <!-- Invite links ($scheme://<server>/invite/<code>) open the app (G78). Kizuna Dev has its
       own scheme, so the two apps never take each other's links. Only macOS registers one:
       it hands links to the running app instead of starting a second copy. -->
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>$id.invite</string>
      <key>CFBundleURLSchemes</key><array><string>$scheme</string></array>
    </dict>
  </array>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist" >/dev/null

# Apple Silicon refuses to run unsigned code: ad-hoc at least.
if [[ -n ${MACOS_SIGNING_IDENTITY:-} ]]; then
  codesign --force --options runtime --timestamp --sign "$MACOS_SIGNING_IDENTITY" "$app"
else
  codesign --force --sign - "$app"
fi
codesign --verify --strict "$app"

ln -s /Applications "$work/stage/Applications"
rm -f "$out/$file_name.dmg"
hdiutil create -quiet -volname "$name" -srcfolder "$work/stage" -fs HFS+ -format UDZO \
  "$out/$file_name.dmg"
echo "$out/$file_name.dmg"
