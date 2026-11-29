#!/usr/bin/env bash
# Start a static server for this worktree and run the flat FBO self-test in
# headless Chromium/SwiftShader. No XR runtime is required.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
PORT="${PORT:-8811}"
LOG="$(mktemp)"

python3 -m http.server "$PORT" --bind 127.0.0.1 >"$LOG" 2>&1 &
SERVER=$!
trap 'kill "$SERVER" 2>/dev/null || true; rm -f "$LOG"' EXIT
sleep 0.6

node "$HERE/headless-check.cjs" "http://127.0.0.1:$PORT/web/wgpu-gl-xr-probe/?selftest=1"
