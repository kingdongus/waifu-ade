#!/bin/sh
# Installs Herdr Companions from this checkout: the Herdr mod, and `waifu`
# on ~/.local/bin. Needs Node 24+, the Herdr app and herdr-core.
set -eu
root=$(cd "$(dirname "$0")" && pwd)
command -v node >/dev/null 2>&1 || { echo "waifu needs Node 24+ (node not found)" >&2; exit 1; }
major=$(node -p 'process.versions.node.split(".")[0]')
[ "$major" -ge 24 ] || { echo "waifu needs Node 24+, found $(node --version)" >&2; exit 1; }
"$root/bin/waifu" install
echo
"$root/bin/waifu" doctor || true
