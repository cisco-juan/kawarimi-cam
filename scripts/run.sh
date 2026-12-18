#!/usr/bin/env bash
# Run Kawarimi Cam, reusing the prebuilt Rune target directory on this machine when present.
set -euo pipefail
cd "$(dirname "$0")/.."
RUNE_TARGET="${RUNE_TARGET_DIR:-$HOME/pc-agent/desktop/target}"
if [ -d "$RUNE_TARGET" ]; then
  export CARGO_TARGET_DIR="$RUNE_TARGET"
fi
exec cargo run -p kawarimi-cam -- "$@"
