#!/bin/sh
# Runs `herdr-app check` on mod/companion with the pinned Herdr release
# (reference/README.md), the way CI does. macOS arm64 only (Linux is out of
# scope). Downloads the release tarball, verifies its SHA-256, and runs the
# app binary from a temp folder: nothing is installed.
#
#   scripts/ci-herdr-check.sh            pinned download (CI)
#   HERDR_APP=herdr-app scripts/ci-herdr-check.sh   use an installed app instead
set -eu

VERSION=0.1.14
SHA256=0da6ca214214389ca39e05fdf6523fd6e4be423a4be7dfd39b677d68a410fa8b
URL="https://releases.herdr.dev/app/$VERSION/herdr-app-macos-aarch64.tar.gz"

root=$(cd "$(dirname "$0")/.." && pwd)
mod="$root/mod/companion"

if [ -n "${HERDR_APP:-}" ]; then
  app="$HERDR_APP"
else
  [ "$(uname -s)-$(uname -m)" = "Darwin-arm64" ] || { echo "ci-herdr-check: needs macOS on Apple Silicon" >&2; exit 2; }
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  curl -fsSL "$URL" -o "$tmp/app.tar.gz"
  got=$(shasum -a 256 "$tmp/app.tar.gz" | cut -d' ' -f1)
  [ "$got" = "$SHA256" ] || { echo "ci-herdr-check: checksum mismatch for $URL ($got)" >&2; exit 1; }
  tar -xzf "$tmp/app.tar.gz" -C "$tmp"
  app="$tmp/Herdr.app/Contents/MacOS/Herdr"
fi

"$app" --version
"$app" check "$mod"

# The first render with empty props only draws "No companion here.". Check
# again with demo props so the dialogue frame, pages and portrait are built.
demo=$(mktemp -d)
cp -R "$mod/." "$demo/"
sed -i '' -e 's/import { props, terminals,/import { props as realProps, terminals,/' \
  -e 's#^const fileKey = #const props = () => ({ terminal: "t1", character: "mimi", mode: "chat", spawn: "ci", tab: "tb1", ...(realProps() ?? {}) });\nconst fileKey = #' \
  "$demo/main.js"
grep -q 'realProps' "$demo/main.js" || { echo "ci-herdr-check: demo props patch no longer applies" >&2; exit 1; }
"$app" check "$demo"
node "$root/scripts/check-hub.ts" "$app"
node "$root/scripts/check-hub.ts" "$app" --terrain-only
rm -rf "$demo"
