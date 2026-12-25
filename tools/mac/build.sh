#!/bin/bash
# Builds Dopplerprint-Mac.zip for Apple silicon and Intel. usage: tools/mac/build.sh <out folder>, on a Mac.
set -euo pipefail
mkdir -p "$1"; out=$(cd "$1" && pwd); here=$(cd "$(dirname "$0")" && pwd); cd "$here/../.."
export MACOSX_DEPLOYMENT_TARGET=13.0
targets=(aarch64-apple-darwin x86_64-apple-darwin); programs=()
for t in "${targets[@]}"; do
  cargo build --release --locked -p dp-cli --target "$t"
  programs+=("target/$t/release/dopplerprint")
done

app="$out/Dopplerprint.app"; res="$app/Contents/Resources"; plist="$app/Contents/Info.plist"
rm -rf "$app"
osacompile -s -o "$app" "$here/Dopplerprint.applescript"
lipo -create "${programs[@]}" -output "$res/dopplerprint"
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
