#!/usr/bin/env bash
# Materialise a pristine wgpu-hal 30.0.1 into vendor/ and apply the T3a/T3d
# patch. The vendored tree is gitignored; the patch is the committed artifact.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
VENDOR="$HERE/vendor/wgpu-hal"
VERSION="30.0.1"
DEVICE_MARKER="texture_from_raw_framebuffer"
# Marker introduced by the T3d depth-attachment skip. Keep this in sync with the
# patch so a stale vendor tree is rebuilt when the patch changes.
PATCH_MARKER="lapster T3d"
PATCH="$HERE/patches/wgpu-hal-$VERSION-external-framebuffer.patch"

if [[ -f "$VENDOR/src/gles/device.rs" ]] \
  && [[ -f "$VENDOR/src/gles/command.rs" ]] \
  && grep -q "$DEVICE_MARKER" "$VENDOR/src/gles/device.rs" \
  && grep -q "$PATCH_MARKER" "$VENDOR/src/gles/command.rs"; then
  exit 0
fi

find_registry() {
  find "${CARGO_HOME:-$HOME/.cargo}/registry/src" -maxdepth 2 -type d -name "wgpu-hal-$VERSION" 2>/dev/null | head -n1
}

SRC="$(find_registry || true)"
if [[ -z "$SRC" ]]; then
  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT
  mkdir -p "$TMP/src"
  : > "$TMP/src/lib.rs"
  cat > "$TMP/Cargo.toml" <<MANIFEST
[package]
name = "fetch-wgpu-hal"
version = "0.0.0"
edition = "2021"

[dependencies]
wgpu-hal = "=$VERSION"

[workspace]
MANIFEST
  cargo fetch --manifest-path "$TMP/Cargo.toml"
  SRC="$(find_registry || true)"
fi

if [[ -z "$SRC" ]]; then
  echo "wgpu-hal $VERSION source not found in the cargo registry" >&2
  exit 1
fi

rm -rf "$VENDOR"
mkdir -p "$(dirname "$VENDOR")"
cp -R "$SRC" "$VENDOR"
patch -p1 -d "$VENDOR" < "$PATCH"
echo "prepared $VENDOR (wgpu-hal $VERSION + T3a/T3d external-framebuffer patch)"
