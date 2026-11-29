#!/usr/bin/env bash
# Build the T2 wgpu WebXR probe. Standalone: does not touch the root workspace
# or the production build scripts.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CRATE="$ROOT/web/wgpu-xr-probe"
OUT="$ROOT/web/pkg/wgpu-xr-probe"
export PATH="$HOME/.cargo/bin:$PATH"

cargo build --release --target wasm32-unknown-unknown --manifest-path "$CRATE/Cargo.toml"

rm -rf "$OUT"
wasm-bindgen --target web --out-dir "$OUT" \
  "$CRATE/target/wasm32-unknown-unknown/release/wgpu_xr_probe.wasm"

ESBUILD="${ESBUILD:-$ROOT/web/node_modules/.bin/esbuild}"
if [[ ! -x "$ESBUILD" ]]; then
  ESBUILD="$(command -v esbuild || true)"
fi
if [[ -z "$ESBUILD" || ! -x "$ESBUILD" ]]; then
  echo "esbuild not found; run npm --prefix web install or set ESBUILD" >&2
  exit 1
fi

"$ESBUILD" "$CRATE/main.ts" \
  --bundle --format=esm \
  --outfile="$CRATE/main.js" \
  --external:../pkg/*

echo "Built $CRATE/main.js and $OUT/"
