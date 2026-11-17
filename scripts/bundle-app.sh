#!/bin/sh
# Builds the Rust client in release mode with precompiled Metal shaders and lays out
# "Waifu ADE.app" (unsigned): the binary, Info.plist, an icon, and the assets the app
# draws (mod/companion/{portraits,walks,icons,fonts}, app/assets) under Contents/Resources.
#
#   scripts/bundle-app.sh [out-dir]        (default: app/target/bundle)
#
# Needs full Xcode for `xcrun metal` (the release build is --no-default-features: no runtime
# shaders), Zig 0.17 for libghostty-vt ($ZIG or zig on PATH), and `iconutil` for the icon.
# Signing and notarisation are the owner's step afterwards: codesign --deep -s "ID" "Waifu ADE.app"
set -eu
REPO=$(cd "$(dirname "$0")/.." && pwd)
OUT=${1:-"$REPO/app/target/bundle"}
APP="$OUT/Waifu ADE.app"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$REPO/app/crates/companions/Cargo.toml" | head -1)

# BUNDLE_NO_BUILD=1 lays out whatever app/target/release/waifu-ade already is (a local check without Xcode).
if [ -z "${BUNDLE_NO_BUILD:-}" ]; then
  cargo build --manifest-path "$REPO/app/Cargo.toml" -p companions --release --locked --no-default-features
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/mod/companion" "$APP/Contents/Resources/app"
cp "$REPO/app/target/release/waifu-ade" "$APP/Contents/MacOS/waifu-ade"
sed "s/VERSION/$VERSION/g" "$REPO/app/bundle/Info.plist" > "$APP/Contents/Info.plist"
for d in portraits walks icons fonts; do cp -R "$REPO/mod/companion/$d" "$APP/Contents/Resources/mod/companion/$d"; done
cp -R "$REPO/app/assets" "$APP/Contents/Resources/app/assets"

# The icon: the quest-journal menu icon at every size the iconset wants (sips resamples pixel art).
ICON_SRC="$REPO/mod/companion/icons/menu/02_quest_journal_32.png"
if command -v iconutil >/dev/null 2>&1 && command -v sips >/dev/null 2>&1; then
  SET="$OUT/WaifuADE.iconset"; rm -rf "$SET"; mkdir -p "$SET"
  for s in 16 32 128 256 512; do
    sips -z $s $s "$ICON_SRC" --out "$SET/icon_${s}x${s}.png" >/dev/null
    sips -z $((s*2)) $((s*2)) "$ICON_SRC" --out "$SET/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$SET" -o "$APP/Contents/Resources/WaifuADE.icns"
  rm -rf "$SET"
fi
echo "built $APP ($VERSION, $(du -sh "$APP" | cut -f1))"
