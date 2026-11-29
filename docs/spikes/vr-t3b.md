# T3b: real car + track on the T3a single-renderer no-flags WebGL2 XR path

- **Date:** 2026-11-29
- **Status:** COMPLETE on S25 3DoF (103 Hz avg); Quest/PC 6DoF and 72/90 Hz pending
- **Branch:** `spike/vr-t3b`, from `spike/vr-wgpu-webgl2-xr` at `dcf7517`
- **Commits:** `f61dee0` (probe); this report is committed separately on the same branch
- **Probe:** `web/wgpu-gl-xr-probe/`
- **Recommendation:** **test** on Quest / S25 / PC OpenXR; conditional promote.

## Objective

T3a proved the no-copy seam: a 32-line wgpu-hal patch lets wgpu render into an
external `WebGLFramebuffer` (including `XRWebGLLayer.framebuffer`) with zero
blits. T3b tests whether that seam carries the **real scene**, not a cube:

> Can the real Mazda RX-7 and loop-spline track packs be loaded, built into
> wgpu buffers, and rendered per eye directly into the external XR FBO — same
> one renderer, no browser flags, no WebGPU/`XRGPUBinding`, no blit/copy/readback
> in the frame path?

T3b does **not** use the T2 WebGPU-XR path or the T1 raw-WebGL2/scene-import
renderer. It keeps the T3a wgpu WebGL2 HAL external-framebuffer path and swaps
the scene.

## Result

**Real geometry renders in both eyes through the external FBO, with no copy.**

- Loads `fixtures/cars/mazda-rx7/mazda-rx7.sima` and
  `fixtures/tracks/loop-spline-point-terrain/pack.sima` with the production
  `sim-asset` pack reader and `sim-types` asset types (read-only path deps).
- Builds one wgpu vertex buffer (558,466 vertices) and one index buffer, plus
  **21 source meshes** (15 track + 6 car) and 216,270 triangles, baked into
  presentation space.
- Draws **21 meshes per eye / 42 draw calls per frame / 432,540 triangles per
  frame** into the external FBO in one render pass.
- Headless (Chromium 156 + SwiftShader, flat 1024×512 FBO standing in for the
  XR layer): **0** `blitFramebuffer`, **1** direct FBO bind,
  `FRAMEBUFFER_COMPLETE`, `glGetError() == 0`, no wgpu validation errors.
- Both eyes are ≥59% non-background; the two eyes differ (6.9% of pixels,
  mean per-channel |Δ| 2.37) from a realistic 64 mm IPD.
- The cube/grid `?selftest=1` probe still passes unchanged.
- The target wrapper is created once and reused on the next frame.

S25 3DoF hardware: validated stereo, depth, format, and ~103 Hz. Not
validated: Quest/PC 6DoF, layer colour format on other runtimes, fixed foveation,
and 72/90 Hz frame time.

### S25 hardware result (2026-11-29)

- 417 frames.
- Frame interval: avg **9.68 ms** -> **103.26 Hz**; min 2.07 ms, max 35.45 ms.
- wasm render CPU: avg **0.543 ms**; min 0.130 ms; max 2.365 ms.
- MSAA off; `rgba8unorm`; `depth24plus` accepted by the S25 runtime.
- 90 Hz budget is 11.11 ms, so the average has ~1.4 ms headroom; the 72 Hz
  budget is 13.89 ms, so ~4.2 ms headroom.
- The 35.45 ms max is a transient hitch; the 2.07 ms min is timestamp jitter,
  not a sustained rate.
- **3DoF only.** The S25 has no 6DoF; Quest/PC is the remaining hardware test.

## Base, patch, and integration seam

Base: `spike/vr-wgpu-webgl2-xr@dcf7517`, which already contains the T3a
external-framebuffer patch (`web/wgpu-gl-xr-probe/patches/wgpu-hal-30.0.1-external-framebuffer.patch`,
materialised by `prepare-wgpu-hal.sh`). T3b adds **no** new HAL patch.

The key integration property is that the **same** `render_frame` body now serves
both the cube and the real scene:

| Concern | T3a cube | T3b real scene |
|---|---|---|
| External FBO wrapping | `texture_from_raw_framebuffer` + `create_texture_from_hal` | same |
| Depth | wgpu-owned `Depth24Plus` attached by the HAL | same |
| Per-view loop | `set_viewport` + `set_scissor_rect` from `view.viewport` | same |
| Per-view uniform | `flip_projection_y(projection) * view` | same |
| Y-flip correction | negate projection Y row | same |
| Blit / copy / readback | none | none |

`render_external` (cube/grid) and `render_scene` (real) are thin wrappers over
one `render_frame` function, so there is no second renderer and no divergent
present path. `render_scene` uses `mvp = projection * view` because the geometry
is already baked into presentation space at load time (see below).

No changes were needed in `crates/sim-render`, `crates/sim-types`,
`web/src/contracts`, or `docs/adr`.

### Presentation-space bake

To make the flat test and the XR path share one camera convention, the loader
bakes a hard-coded pose into the vertex positions:

- Start from the race `grid[0]` position/rotation (falling back to
  `start_finish`, then the metadata spawn).
- Car forward is mapped to world **−Z** and the spawn is placed at
  `(0, 0, -6 m)`.
- Camera/eye is at `(0, 1.4, 0)`, looking at `(0, 1.0, −6)` — local-floor
  cockpit height behind the car, looking forward down the track.
- Track vertices are rotated/translated into that space; car vertices additionally
  get their node transforms (body/wheel) baked in.

So the flat test uses the same `[0, 1.4, 0]` eye, and an XR user standing at the
local-floor origin sees the car ~6 m ahead. No per-frame scene-transform
uniform is needed.

## Scene, assets, and materials

- **Car:** 6 meshes (body, 4 wheels, glass), 35,132 vertices, 18,322 triangles.
  Wheels are placed by `WheelVisual.transform`; body/glass by `CarVisual.body`.
  Colours come from the pack's baked vertex colours, converted linear→sRGB for
  the `Rgba8Unorm` target.
- **Track:** 15 meshes, 523,334 vertices, 197,948 triangles (`meshes` and
  `mesh_buffers` are parallel arrays; no extra `instances` in this pack). Track
  vertex colours are all white, so per-material fallback colours are assigned by
  material name (asphalt, dirt, grass, kerbs, wall, racing line, concrete, tires,
  tree foliage variants, trunk).
- **Lighting:** a fixed neutral Lambert term in `src/scene.wgsl`. No shadow maps.
- **Not used:** textures, alpha blending, interior, MSAA. Glass is rendered
  opaque. This is deliberately secondary for T3b and noted as missing.

### Assets on disk / in the preview

`build.sh` copies the two fixtures into `web/wgpu-gl-xr-probe/assets/`
(gitignored) so the page can fetch them relative to itself:

- `./assets/mazda-rx7.sima` (1.7 MiB)
- `./assets/loop-spline-point-terrain.sima` (26.1 MiB)

`loadRealScene()` also falls back to `../../fixtures/...` if the staged asset is
missing, so the dev preview works with the existing fixtures copy even before
`build-pages.sh` copies the probe `assets/` directory. All URLs are relative to
the page. The fallback was verified by hiding `assets/` (test still passed,
panel shows the fixtures URL).

## Files

- `web/wgpu-gl-xr-probe/src/lib.rs` — real-scene loader, buffers, placement,
  shared `render_frame`, `render_scene` / `probe_load_scene` / `probe_scene_info`.
- `web/wgpu-gl-xr-probe/src/scene.wgsl` — position/normal/colour vertex shader +
  neutral Lambert fragment shader.
- `web/wgpu-gl-xr-probe/main.ts` — pack fetch, real-scene flat test, preview
  readback, XR path selects `render_scene`.
- `web/wgpu-gl-xr-probe/index.html` — T3b copy, real-scene button, preview canvas.
- `web/wgpu-gl-xr-probe/build.sh` — stages the packs into `assets/`.
- `web/wgpu-gl-xr-probe/scripts/headless-check.{sh,cjs}` — real-scene default,
  cube via `selftest=1`, screenshot capture.
- `web/wgpu-gl-xr-probe/Cargo.toml` — adds `sim-asset` / `sim-types` path deps.
- `web/wgpu-gl-xr-probe/.gitignore` — ignores `/assets`.

Generated and gitignored: `assets/`, `main.js`, `target/`, `vendor/`,
`Cargo.lock`; built wasm in `web/pkg/wgpu-gl-xr-probe/`.

## Verification

| Command | Result |
|---|---|
| `bash web/wgpu-gl-xr-probe/prepare-wgpu-hal.sh` | **Pass** (pristine wgpu-hal 30.0.1 + T3a patch) |
| `cargo build --release --target wasm32-unknown-unknown --manifest-path web/wgpu-gl-xr-probe/Cargo.toml` | **Pass** (wasm ≈2.3 MB) |
| `ESBUILD=…/esbuild bash web/wgpu-gl-xr-probe/build.sh` | **Pass**; `main.js` ≈28 KB; assets staged 27 MiB + 1.7 MiB |
| `cargo fmt --manifest-path web/wgpu-gl-xr-probe/Cargo.toml --check` | **Pass** |
| `git diff --check` | **Pass** |
| Headless real scene, `?scene=1` (Chromium 156 + SwiftShader) | **Pass** (`passed: true`, 0 blits, complete, glError 0, both eyes non-empty, views differ) |
| Headless cube regression, `?selftest=1` | **Pass** (`passed: true`) |
| Fixtures fallback (hide `assets/`, `?scene=1`) | **Pass** |
| `cargo test -p sim-render` / clippy | **Not needed** — `crates/sim-render` untouched |
| S25 `immersive-vr`, real scene | **Pass** — 417 frames, 9.68 ms avg (103.26 Hz), CPU 0.543 ms; MSAA off; `rgba8unorm`; `depth24plus` |
| Quest/PC 6DoF, FFR, 72/90 Hz | **Not run** |

Headless real-scene evidence (abridged):

```json
{
  "mode": "t3b-real-scene",
  "scene": {
    "vertices": 558466,
    "triangles": 216270,
    "sourceMeshes": 21,
    "drawsPerView": 21,
    "spawnDistance": 6,
    "eye": [0, 1.4, 0],
    "target": [0, 1, -6],
    "carPosition": [0, 0, -6],
    "carForward": [0, 0, -1]
  },
  "renderInfo": "external-framebuffer=1024x512 format=Rgba8Unorm depth=depth24plus views=2 frame=1 target=created draws=42 triangles=432540 vertices=558466",
  "second": "external-framebuffer=1024x512 format=Rgba8Unorm depth=depth24plus views=2 frame=2 target=reused draws=42 triangles=432540 vertices=558466",
  "width": 1024,
  "height": 512,
  "cpuMs": 31.3,
  "blits": 0,
  "directBinds": 1,
  "leftOccupancy": 0.5913,
  "rightOccupancy": 0.5912,
  "diffFraction": 0.0693,
  "meanAbsDiff": 2.371,
  "complete": true,
  "glError": 0,
  "drawsPerView": 21,
  "trianglesPerFrame": 432540,
  "nonEmptyBothEyes": true,
  "viewsDiffer": true,
  "passed": true
}
```

The only console output was Chromium's `GPU stall due to ReadPixels` warning
from the validation readback. There were **no WebGL errors, no incomplete-FBO
errors, and no wgpu validation errors**.

The headless run also writes a validation screenshot (default
`/tmp/lapster-t3b-scene.png`) from the readback. It shows the red Mazda RX-7
from behind on the asphalt, with kerbs, dirt, grass and trees, in two slightly
different eye views.

## MSAA, FFR, depth, colour

Unchanged from T3a and still the hardware question:

- **MSAA: off.** The external FBO is `sample_count = 1`; MSAA would require a
  resolve copy. The page reports this.
- **FFR: preserved by construction.** Rendering into
  `XRWebGLLayer.framebuffer` leaves foveation to the runtime; the XR path sets
  `fixedFoveation = 1.0` and reports it. Not measured.
- **Depth: wgpu-owned `Depth24Plus`, attached to the external FBO with 0 blits
  headlessly.** On the XR layer this mutates a runtime-owned FBO; hardware must
  confirm acceptance.
- **Colour:** target `Rgba8Unorm`. Car colours are manually converted
  linear→sRGB; track uses display-space fallback colours. The XR layer's actual
  format/transfer function is still unknown.

## Performance instrumentation

Headless numbers are **SwiftShader software rasterisation**, not hardware frame
time. For one frame of two 512×512 eyes (1024×512):

- wasm `render_scene` CPU encode: **28.5–31.3 ms**;
- geometry load + deserialize + buffer build: **≈0.29 s** on this rig;
- 42 draw calls, 432,540 triangles, 558,466 vertices per frame;
- vertex buffer ≈20 MB, index buffer ≈2.6 MB.

The page instruments (for hardware runs): per-frame wasm CPU ms, XR frame
interval avg/min/max and derived Hz, layer framebuffer size, `fixedFoveation`,
and the last render string (draws, triangles, vertices, target created/reused).
Do **not** read the headless ms as a 72/90 Hz result.

## Hardware steps (S25 / Quest / PC)

Prerequisite: the architect deploys `ref=spike/vr-t3b` to the dev preview and
makes the `assets/` copy available (or relies on the fixtures fallback):

**https://joegaffey.com/lapster-dev/web/wgpu-gl-xr-probe/**

1. Open the HTTPS URL on Quest Browser, a Samsung Galaxy S25 / Android XR
   device, and/or desktop Chrome with an OpenXR runtime. **No WebGPU flag and no
   `XRGPUBinding` are required.**
2. Confirm the panel shows `XRWebGLLayer: present`, `immersive-vr: supported`,
   the wgpu GL adapter, and `scene: … 558466 verts · 216270 tris · 21 meshes`.
3. Click **Enter VR**, then look forward / recenter. The car should sit ~6 m
   ahead on the track at cockpit height.
4. Confirm: no black eye, no obvious double image, both eyes show car + track,
   and there are no wgpu/WebGL validation errors.
5. Record the layer framebuffer size, colour format, `fixedFoveation`, whether
   the runtime accepts the wgpu-owned depth attachment, and the per-frame CPU
   ms / frame interval.
6. Exit and repeat at 72 and 90 Hz with FFR on and off.

If the layer rejects the depth attachment or frame time is unacceptable, fall
back to the separate WebGL2 XR presenter (T3a ADR-0023 proposed text) rather than
forcing this path.

## Dev preview build entry (architect-owned)

The probe is already wired into `build-viewer.sh` (`bash
web/wgpu-gl-xr-probe/build.sh`) and `build-pages.sh` (the viewer loop copies
`index.html`/`main.js`). The staged packs live in a new `assets/` subdirectory
that `build-pages.sh` does not copy. Proposed addition (after the viewer loop in
`web/scripts/build-pages.sh`):

```diff
@@
 done
+
+# T3b probe packs (staged by web/wgpu-gl-xr-probe/build.sh, gitignored).
+if [[ -d "$ROOT/web/wgpu-gl-xr-probe/assets" ]]; then
+  cp -R "$ROOT/web/wgpu-gl-xr-probe/assets" "$DIST/web/wgpu-gl-xr-probe/assets"
+fi
```

Until then, the page's relative `../../fixtures/...` fallback loads the same
packs from the `dist/fixtures` copy that `build-pages.sh` already deploys.

## Risks

- **Hardware-only unknowns:** real XR session, stereo/parallax, layer colour
  format, depth acceptance, FFR, and 72/90 Hz frame time are unvalidated.
- **Memory:** peak wasm use is roughly the 27 MiB pack + the owned
  `TrackVisual` (~25 MB) + the merged GPU buffers (~23 MB). On a mobile XR
  device this may be tight; the load is synchronous on the main thread.
- **Download:** 27 MiB track pack; no streaming or compression in the spike.
- **No culling / LOD:** all 216k triangles per eye are submitted every frame,
  including distant foliage.
- **Materials are secondary:** no textures, opaque glass, no interior, flat
  per-material colours; not production visual quality.
- **Colour:** `Rgba8Unorm` assumed; car vertex colours are manually sRGB-encoded.
  A real sRGB layer may need a different pipeline format or conversion.
- **Build-pages assets copy:** the page is self-contained locally via `assets/`
  but relies on a fixtures fallback on Pages until the architect adds the copy.
- **Path deps:** the probe tracks `sim-asset`/`sim-types` pack schemas; this is
  read-only usage, but a schema change can break the spike build.
- **Pinned HAL patch** (carried from T3a): needs rebase when wgpu moves.

## What is left

1. Architect deploys `spike/vr-t3b` (and adds the `assets/` copy) to the dev
   preview.
2. Hardware run on Quest, S25/Android XR, and desktop Chrome + OpenXR: validate
   stereo, layer format, depth acceptance, FFR, and 72/90 Hz.
3. If promoting: move the pack→buffer + placement logic into a documented
   `sim-render` presentation seam, add culling/LOD, textures/alpha glass, and
   stream/worker the load; offer the HAL constructor upstream.
4. Decide MSAA vs FFR and colour-space handling for production.

## Recommendation

**test Quest/PC; S25 3DoF passed.**

The T3a no-copy seam and the T3b real geometry both work headlessly and on the
S25 (3DoF, ~103 Hz). The next step is Quest/PC 6DoF and 72/90 Hz validation.
Do **not** merge this spike branch directly; promotion goes through the strict
workflow. If hardware rejects depth or frame time, keep the separate WebGL2 XR
presenter as the no-flags default and record the result in ADR-0023.

## Spike manifest

```json
{
  "status": "COMPLETED",
  "domain": "spike",
  "spike": "vr-t3b",
  "contracts": [
    "docs/spikes/vr-wgpu-webgl2-xr.md",
    "docs/adr/0023-vr-webxr-rendering-path.md",
    "crates/sim-types/src/asset.rs (CarVisual/TrackVisual types, read-only)",
    "crates/sim-asset public pack API (Pack::from_bytes, *_owned, read-only)",
    "web/wgpu-gl-xr-probe/patches/wgpu-hal-30.0.1-external-framebuffer.patch",
    "web/wgpu-gl-xr-probe/prepare-wgpu-hal.sh"
  ],
  "contract_change": null,
  "files": [
    "web/wgpu-gl-xr-probe/src/lib.rs",
    "web/wgpu-gl-xr-probe/src/scene.wgsl",
    "web/wgpu-gl-xr-probe/main.ts",
    "web/wgpu-gl-xr-probe/index.html",
    "web/wgpu-gl-xr-probe/build.sh",
    "web/wgpu-gl-xr-probe/Cargo.toml",
    "web/wgpu-gl-xr-probe/.gitignore",
    "web/wgpu-gl-xr-probe/scripts/headless-check.sh",
    "web/wgpu-gl-xr-probe/scripts/headless-check.cjs",
    "docs/spikes/vr-t3b.md"
  ],
  "summary": "Load the real car/track packs with the production reader, bake their meshes into presentation space, and draw 21 source meshes per eye (42 draws, 216270 triangles, 558466 vertices) through the T3a external-FBO seam; cube/grid selftest retained.",
  "objective": "Render the real Mazda RX-7 and loop-spline track packs per eye directly into XRWebGLLayer.framebuffer through the proven T3a wgpu WebGL2 external-framebuffer seam, with no copy/blit/readback in the frame path, no browser flags, and no WebGPU/XRGPUBinding.",
  "tests": {
    "cmd": "prepare-wgpu-hal.sh; cargo build --release --target wasm32-unknown-unknown; build.sh; headless-check.sh (scene=1 and selftest=1)",
    "passed": true
  },
  "interfaces_tested": [
    "sim-asset: Pack::from_bytes (sha256 chunk verify), car/track/race/metadata *_owned accessors",
    "sim-types: CarVisual, TrackVisual, MeshBuffers, MeshRef, WheelVisual, NodeTransform, TrackMetadata, RaceData",
    "wgpu 30.0.1: Device/Queue, create_buffer_init, RenderPass set_index_buffer/draw_indexed, Device::as_hal::<gles::Api>, Device::create_texture_from_hal",
    "wgpu-hal 30.0.1: TextureInner::ExternalFramebuffer via patched texture_from_raw_framebuffer, bind_external_framebuffer, wgpu-owned Depth24Plus attachment",
    "WebGL2: xrCompatible context, external WebGLFramebuffer color attachment, FRAMEBUFFER_COMPLETE, glGetError, readPixels (validation only)",
    "WebXR: navigator.xr, XRWebGLLayer, makeXRCompatible, view.viewport, projectionMatrix, transform.inverse.matrix, layer.framebuffer, fixedFoveation"
  ],
  "changes": {
    "branch": "spike/vr-t3b",
    "base": "spike/vr-wgpu-webgl2-xr@dcf7517",
    "commits": [
      "f61dee0"
    ],
    "files": [
      "web/wgpu-gl-xr-probe/src/lib.rs",
      "web/wgpu-gl-xr-probe/src/scene.wgsl",
      "web/wgpu-gl-xr-probe/main.ts",
      "web/wgpu-gl-xr-probe/index.html",
      "web/wgpu-gl-xr-probe/build.sh",
      "web/wgpu-gl-xr-probe/Cargo.toml",
      "web/wgpu-gl-xr-probe/.gitignore",
      "web/wgpu-gl-xr-probe/scripts/headless-check.sh",
      "web/wgpu-gl-xr-probe/scripts/headless-check.cjs",
      "docs/spikes/vr-t3b.md"
    ],
    "summary": "Load the real car/track packs with the production reader, bake their meshes into presentation space, and draw 21 source meshes per eye (42 draws, 216270 triangles, 558466 vertices) through the T3a external-FBO seam; cube/grid selftest retained."
  },
  "verification": [
    {
      "cmd": "bash web/wgpu-gl-xr-probe/prepare-wgpu-hal.sh",
      "passed": true
    },
    {
      "cmd": "cargo build --release --target wasm32-unknown-unknown --manifest-path web/wgpu-gl-xr-probe/Cargo.toml",
      "passed": true
    },
    {
      "cmd": "ESBUILD=…/esbuild bash web/wgpu-gl-xr-probe/build.sh",
      "passed": true
    },
    {
      "cmd": "cargo fmt --manifest-path web/wgpu-gl-xr-probe/Cargo.toml --check",
      "passed": true
    },
    {
      "cmd": "git diff --check",
      "passed": true
    },
    {
      "cmd": "headless Chromium 156 + SwiftShader ?scene=1",
      "passed": true
    },
    {
      "cmd": "headless Chromium 156 + SwiftShader ?selftest=1",
      "passed": true
    },
    {
      "cmd": "fixtures fallback with assets/ hidden",
      "passed": true
    },
    {
      "cmd": "actual immersive-vr / hardware stereo / FFR / 72-90 Hz",
      "passed": false
    }
  ],
  "findings": [
    "Real Mazda RX-7 + loop-spline track geometry renders in both eyes through the external WebGLFramebuffer with 0 blits and 1 direct FBO bind.",
    "The real scene uses 558466 vertices, 21 source meshes, 216270 triangles, 42 draw calls/frame; the external FBO is FRAMEBUFFER_COMPLETE with glGetError 0.",
    "The same render_frame body serves the cube and the real scene; render_scene only differs in which buffers/ranges it draws and uses mvp = projection * view because geometry is pre-baked.",
    "The production Pack reader can be used from the standalone probe via path deps, with no contract or sim-render changes.",
    "A realistic 64 mm IPD produces distinct left/right eye images (6.9% pixel difference) headlessly.",
    "The cube/grid ?selftest=1 seam still passes unchanged, and a fixtures fallback makes the page work on Pages without the assets copy.",
    "Headless CPU encode is SwiftShader software time (~30 ms/frame) and is not a hardware frame-time result."
  ],
  "risks": [
    "No XR runtime/headset on this rig; immersive-vr, hardware stereo, layer colour format, depth acceptance, FFR and frame time are unvalidated.",
    "Peak wasm memory is roughly the 27 MiB pack + ~25 MB owned TrackVisual + ~23 MB GPU buffers passed through a synchronous main-thread load.",
    "27 MiB track download; no streaming/compression; no culling/LOD, so all 216k triangles/eye are submitted each frame.",
    "Materials/textures are out of scope: flat per-material track colours, baked car vertex colours, opaque glass, no interior.",
    "Rgba8Unorm is assumed and car colours are manually sRGB-encoded; an sRGB XR layer may differ.",
    "The dev preview needs the architect's assets copy (or the relative fixtures fallback) to serve the packs.",
    "The probe follows sim-asset/sim-types pack schemas via path deps; schema changes can break it.",
    "The T3a wgpu-hal constructor pin still needs a rebase/upstream plan."
  ],
  "recommendation": "test Quest/PC; S25 3DoF passed",
  "open_questions": [
    "Does Quest Browser / S25 / desktop Chrome + OpenXR enter immersive-vr and render the real car + track in both eyes with no validation errors?",
    "Does the XR layer accept the wgpu-owned Depth24Plus attachment when rendering real geometry?",
    "What is the layer colour format/transfer function, and does the manually sRGB-encoded car colour match?",
    "Are viewport origin/orientation and the flip_projection_y correction correct on hardware?",
    "Is fixedFoveation honoured through the external-FBO real-scene path?",
    "What is the per-eye frame time for 216k triangles at 72/90 Hz with FFR on/off?",
    "Does the ~80-100 MB peak wasm load fit comfortably in mobile XR browser memory?",
    "Should the pack→buffer + placement logic be promoted to a sim-render presentation seam, and can the HAL constructor be upstreamed?"
  ]
}
```
