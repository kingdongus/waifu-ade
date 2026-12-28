#!/bin/sh
# Empties app/target with `cargo clean` once it outgrows a limit. Cargo never removes old output:
# every toolchain update, feature switch, dependency change, test and Clippy run adds copies, and a
# long-lived checkout grew to 50 GB against 2.5 GB for a fresh release build.
#
#   scripts/prune-target.sh [limit-gb]     (default: $PRUNE_TARGET_GB or 15)
#
# Does nothing while Waifu ADE runs from this target (app/target/bundle or app/target/release):
# the app loads its assets lazily from the bundle, so removing it draws blank art until a rebuild.
set -eu
REPO=$(cd "$(dirname "$0")/.." && pwd -P)
TARGET="$REPO/app/target"
LIMIT_GB=${1:-${PRUNE_TARGET_GB:-15}}
[ -d "$TARGET" ] || exit 0

KB=$(du -sk "$TARGET" | cut -f1)
[ "$KB" -gt $((LIMIT_GB * 1024 * 1024)) ] || exit 0
SIZE="app/target is $((KB / 1024 / 1024)) GB (limit $LIMIT_GB GB)"

if ps -axww -o comm= | grep -qF "$TARGET/"; then
  echo "$SIZE, but Waifu ADE is running from it: quit the app and run scripts/prune-target.sh" >&2
  exit 0
fi
echo "$SIZE: cargo clean"
cargo clean --manifest-path "$REPO/app/Cargo.toml"
