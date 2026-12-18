#!/usr/bin/env bash
# Render the five headless scenes into ./screenshots (needs a debug build; see scripts/run.sh).
set -euo pipefail
cd "$(dirname "$0")/.."
RUNE_TARGET="${RUNE_TARGET_DIR:-$HOME/pc-agent/desktop/target}"
BIN="${KAWARIMI_BIN:-$RUNE_TARGET/debug/kawarimi-cam}"
if [ ! -x "$BIN" ]; then
  echo "binary not found at $BIN; build it first with: ./scripts/run.sh --help" >&2
  exit 1
fi
mkdir -p screenshots
for scene in live seal kawarimi setup clones; do
  "$BIN" --scene "$scene" --snap "screenshots/${scene}.png" >/dev/null
  echo "rendered screenshots/${scene}.png"
done
