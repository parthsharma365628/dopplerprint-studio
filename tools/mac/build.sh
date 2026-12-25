#!/bin/bash
# Builds Dopplerprint-Mac.zip for Apple silicon and Intel, on a Mac:
#   build.sh compile aarch64-apple-darwin; build.sh compile x86_64-apple-darwin; build.sh pack <out folder>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
usage() { sed -n '2,3s/^# *//p' "$0" >&2; exit 2; }
[ $# -eq 2 ] || usage
if [ "$1" = compile ]; then
  cd "$here/../.."
  MACOSX_DEPLOYMENT_TARGET=13.0 exec cargo build --release --locked -p dp-cli --target "$2"
fi
[ "$1" = pack ] || usage
mkdir -p "$2"; out=$(cd "$2" && pwd); cd "$here/../.."

app="$out/Dopplerprint.app"; res="$app/Contents/Resources"; plist="$app/Contents/Info.plist"
rm -rf "$app"
osacompile -s -o "$app" "$here/Dopplerprint.applescript"
lipo -create target/{aarch64,x86_64}-apple-darwin/release/dopplerprint -output "$res/dopplerprint"
chmod 755 "$res/dopplerprint"
cp LICENSE "$res/"

icons=$(mktemp -d)/applet.iconset; mkdir "$icons"
for s in 16 32 128 256 512; do
  sips -z $s $s "$here/icon.png" --out "$icons/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$here/icon.png" --out "$icons/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$res/applet.icns"
rm -f "$res/Assets.car"; plutil -remove CFBundleIconName "$plist" 2>/dev/null || true

set_key() { plutil -replace "$1" -string "$2" "$plist"; }
set_key CFBundleIdentifier io.github.parthsharma365628.dopplerprint-studio
set_key CFBundleName Dopplerprint
set_key CFBundleShortVersionString "$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
set_key LSMinimumSystemVersion 13.0

chmod a-w "$res/Scripts/main.scpt"  # an applet that saves its variables on quit would break its own signature
xattr -cr "$app"
# Signed without a certificate: Apple silicon runs nothing unsigned, and the first start still needs "Open Anyway".
codesign --force --sign - "$res/dopplerprint"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"
lipo "$res/dopplerprint" -verify_arch arm64 x86_64
for a in arm64 x86_64; do lipo -archs "$app/Contents/MacOS/"* | grep -q "$a"; done
ditto -c -k --keepParent "$app" "$out/Dopplerprint-Mac.zip"
