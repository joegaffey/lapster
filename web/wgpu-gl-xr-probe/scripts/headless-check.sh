#!/usr/bin/env bash
# Start a static server for this worktree and run the flat FBO check in headless
# Chromium/SwiftShader. No XR runtime is required.
#
#   headless-check.sh            # real car + track scene (?scene=1)
#   headless-check.sh selftest=1 # original cube/grid probe
#   PAGE=drive.html headless-check.sh selftest=1  # T3c production scene
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
PORT="${PORT:-8811}"
QUERY="${1:-scene=1}"
PAGE="${PAGE:-index.html}"
LOG="$(mktemp)"

python3 -m http.server "$PORT" --bind 127.0.0.1 >"$LOG" 2>&1 &
SERVER=$!
trap 'kill "$SERVER" 2>/dev/null || true; rm -f "$LOG"' EXIT
sleep 0.6

node "$HERE/headless-check.cjs" "http://127.0.0.1:$PORT/web/wgpu-gl-xr-probe/$PAGE?$QUERY"
