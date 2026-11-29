#!/usr/bin/env bash
# Build the T3a/T3b wgpu WebGL2 -> XRWebGLLayer probe. Standalone: does not touch
# the root workspace, package.json, or web/scripts.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$ROOT/web/pkg/wgpu-gl-xr-probe"
export PATH="$HOME/.cargo/bin:$PATH"

bash "$HERE/prepare-wgpu-hal.sh"
cargo build --release --target wasm32-unknown-unknown --manifest-path "$HERE/Cargo.toml"

rm -rf "$OUT"
wasm-bindgen --target web --out-dir "$OUT" \
  "$HERE/target/wasm32-unknown-unknown/release/wgpu_gl_xr_probe.wasm"

ESBUILD="${ESBUILD:-$ROOT/web/node_modules/.bin/esbuild}"
if [[ ! -x "$ESBUILD" ]]; then
  ESBUILD="$(command -v esbuild || true)"
fi
if [[ -z "$ESBUILD" || ! -x "$ESBUILD" ]]; then
  echo "esbuild not found; set ESBUILD=/path/to/esbuild" >&2
  exit 1
fi

"$ESBUILD" "$HERE/main.ts" \
  --bundle --format=esm \
  --outfile="$HERE/main.js" \
  --external:../pkg/*

# T3c: full production-scene page (ExternalViewer).
"$ESBUILD" "$HERE/drive.ts" \
  --bundle --format=esm \
  --outfile="$HERE/drive.js" \
  --external:../pkg/*

# Stage the real packs next to the page so it can fetch them relative to itself.
# `assets/` is gitignored; the fixtures are the source of truth.
mkdir -p "$HERE/assets"
cp "$ROOT/fixtures/cars/mazda-rx7/mazda-rx7.sima" "$HERE/assets/mazda-rx7.sima"
cp "$ROOT/fixtures/cars/67gp-mango-ms7/67gp-mango-ms7.sima" \
  "$HERE/assets/67gp-mango-ms7.sima"
cp "$ROOT/fixtures/tracks/loop-spline-point-terrain/pack.sima" \
  "$HERE/assets/loop-spline-point-terrain.sima"

echo "Built $HERE/main.js, $HERE/drive.js and $OUT/"
echo "Staged assets: $(du -h "$HERE/assets/"*.sima | tr '\n' ' ')"
