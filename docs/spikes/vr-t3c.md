# T3c: full production `sim-render` scene on the external XR framebuffer

- **Date:** 2026-11-29
- **Status:** COMPLETE headlessly; S25/Quest hardware pending
- **Branch:** `spike/vr-t3c`, from `spike/vr-t3b` at `7f5abf6`
- **Renderer seam:** `crates/sim-render/src/renderer.rs`
- **Page:** `web/wgpu-gl-xr-probe/drive.html` (`?selftest=1`)
- **Recommendation:** **test** on S25/Quest; the full scene is proven headlessly.

## Objective

T3b rendered real geometry with a flat neutral shader. T3c replaces that with
the **production `sim-render` renderer**: real car/track materials, textures,
shadows, sky, car shader, and production pipelines, rendered per eye directly
into `XRWebGLLayer.framebuffer` through the T3a no-copy external-FBO seam.

- No browser flags.
- No WebGPU / `XRGPUBinding`.
- No separate renderer.
- No blit, copy, or readback in the frame path.
- **Grass disabled.**

## Result

**The production Drive scene (real car + loop-spline track) renders in both
eyes through the external FBO, with no copy, the car ahead of the XR origin,
and grass off.**

- Scene: 571,238 vertices, 227,290 triangles, 18 textures, 42 source draws
  (track: 208,188 triangles / 18 draws; car: 19,102 triangles / 24 draws).
- Frame: **84 draws**, **454,578 triangles** (both eyes + shadow work;
  external/VR outline/toon off), `Rgba8Unorm`, `Depth32Float`,
  `sample_count=1` (MSAA off), grass off.
- **0 `blitFramebuffer`**, 2 direct external-FBO binds.
- `FRAMEBUFFER_COMPLETE`, `glGetError() == 0`, no wgpu validation errors.
- Both eyes non-empty; in chase the images differ (7.15% of pixels, mean
  per-channel |Δ| 3.17). Side/cockpit differ more; see the mode table.
- Same external target reused on the next frame.
- The flat camera is expressed in the same local-floor space as the XR head
  pose. The default chase preset is eye `[0, 1.4, 0]`, target
  `[0, 1.0, -6]`, with the production car 6 m ahead.
- External/VR outline/toon is **off by default**; the normal production
  `Renderer::render()` path still defaults to on.
- Four camera presets are available: **chase**, **side**, **cockpit**, and
  **bonnet**.
- The self-test asserts the production car is present and that no style-spike
  vegetation/`style-*` meshes are built.
- The T3b flat probe and cube/grid self-test remain available.

Not validated: a real headset XR session, hardware stereo/IPD, layer depth
acceptance, FFR, and 72/90 Hz. This is headless Chromium + SwiftShader.

## Toon/outline toggle

`Renderer` now has an `outline_enabled` flag (default `true`), with
`set_outline_enabled(bool)` and `outline_enabled()`. The track pass skips the
inverted-hull outline draw loop when it is off. `render_external` shares that
track pass, so it honours the same flag. `ExternalViewer::create` disables it
for the external/VR presentation; the production surface path is unchanged.
`ExternalViewer::toon()` exposes the state, and the external state string
includes `outline=on|off`.

## Camera modes

`ExternalViewer::set_camera_mode("chase" | "side" | "cockpit" | "bonnet")`
recomputes one rigid scene world -> XR local-floor transform plus the flat
self-test camera, then updates the renderer camera. `camera_mode()` and
`flat_camera()` expose the current state. The XR path uses the same transform,
so the flat preview and headset share a preset's framing.

| Mode | Car origin (local-floor) | Flat eye | Flat target | Notes |
|---|---|---|---|---|
| `chase` | `(0, 0, -6)` | `(0, 1.4, 0)` | `(0, 1.0, -6)` | Existing 6 m rear view. |
| `side` | `(-2.2, 0, -3.3)` | `(0, 1.4, 0)` | `(-2.2, 0.75, -3.3)` | Car closer; eye 2.2 m right of the car, looking at its right flank. |
| `cockpit` | `(0, 0, 0)` | `(-0.35, 1.10, 0.25)` | `(-0.35, 1.00, -20.0)` | Production cockpit shot; dashboard/gauges visible. |
| `bonnet` | `(0, 0, 0)` | `(0, 1.25, -0.14)` | `(0, 1.05, -20.0)` | Production bonnet shot; bonnet at the bottom of the view. |

The page defaults to **side**, shows Chase/Side/Cockpit/Bonnet buttons, and
calls `set_camera_mode` for camera-only changes so the flat preview and XR
framing stay in sync. For headless runs, `?camera=<mode>` selects the initial
preset. The car forward axis stays on local-floor `-Z` and the car stays at the
production spawn in scene space.

## Style-spike scene bug (fixed)

The first T3c headless pass was green but wrong on a headset:

- `ExternalViewer` built `Scene::build_style_spike_with_car(...)`, which creates
  the style-spike procedural trees and a style car at a style transform 24 m
  along the spawn forward.
- The flat camera came from `style_car_transform`, while the XR eye began at the
  local-floor origin, so on hardware the user saw procedural style trees and no
  car.

The fix keeps the same no-copy renderer and swaps the scene/camera source:

- Build the production Drive scene with `Scene::build_garage(...)`, passing the
  real car pack so the real Mazda RX-7 is attached at the production spawn
  (`garage::car_transform`, same as `DriveViewer`).
- No `build_style_spike*` call remains: no procedural vegetation is generated.
- Define a rigid `scene world -> XR local-floor` transform from the production
  car pose: car forward maps to world `-Z`, and the car origin lands at
  `(0, 0, -6)`. The renderer applies it to each eye's view matrix, so the XR
  origin is 6 m behind the car whatever the track's absolute spawn coordinate.
- The flat self-test camera is expressed in that same local-floor space, so the
  flat preview and the headset agree.

## Renderer seam

`crates/sim-render` now has:

- `Renderer::new_external(canvas, width, height, scene, gpu)` — adapter/surface
  discovery only; the surface is never configured or presented.
- `Renderer::render_external(color_view, width, height, views, use_grass)` —
  renders the production scene into a caller-owned external color view with a
  wgpu-owned depth attachment.
- `ExternalView { viewport, view_proj, eye, right, up }`.
- `PassStats` and `external_state()` for
  draws/triangles/format/depth/MSAA/grass/outline.
- `set_outline_enabled`/`outline_enabled`; the external wrapper defaults off.
- Per-eye camera uniforms; one shadow pass; first eye `Clear`, second `Load`.

The production `Surface`/present path and normal MSAA rendering are unchanged.

The wasm-facing wrapper is feature-gated:

- `sim-render` feature `xr-external` adds optional `wgpu-hal`.
- `#[cfg(feature = "xr-external")] ExternalViewer` parses the packs, builds the
  production Drive scene with `Scene::build_garage`, creates
  `Renderer::new_external`, disables grass, wraps the external
  `WebGlFramebuffer` via the T3a `texture_from_raw_framebuffer` constructor, and
  renders `ExternalView`s after mapping local-floor views into production scene
  space.
- The normal root `sim-render` build does not enable the feature, so the
  production wasm build is unchanged.
- The probe enables the feature and supplies the patched `wgpu-hal` through its
  own `[patch.crates-io]`.

`cargo check -p sim-render --features xr-external --target wasm32-unknown-unknown`
needs the probe's patched HAL via:

```bash
--config 'patch.crates-io.wgpu-hal.path="web/wgpu-gl-xr-probe/vendor/wgpu-hal"'
```

The probe build is the authoritative compile for the feature.

## Page

`web/wgpu-gl-xr-probe/drive.html` + `drive.ts`/`drive.js`:

- Defaults to the brighter **Mango MS7** (`67gp-mango-ms7`) car pack so the
  render is easy to judge, with the real **Mazda RX-7** still selectable. The
  track is the loop-spline pack.
- Control row: **Chase / Side / Cockpit / Bonnet** camera buttons (default
  **Side**) and a car selector. The stats panel and `#mode` pill show the active
  camera, car, and `toon=off`.
- Camera-only changes call `ExternalViewer::set_camera_mode`, so the flat
  preview and XR framing stay consistent. A car change ends any XR session,
  frees the old `ExternalViewer`, and rebuilds the scene from the selected pack.
- `ExternalViewer` with grass off and outline/toon off. Headless checks select
  the initial preset and car via `?camera=chase|side|cockpit|bonnet` and
  `?car=mango|mazda`.
- The self-test result includes `car`, `camera`, `carMatches`, `cameraMatches`,
  `outlineOff`, and `toon`, and the pass condition requires the selected car and
  camera plus outline off.
- Offscreen flat/FBO self-test for headless verification, using the same
  local-floor framing as the headset.
- `immersive-vr` path uses `XRWebGLLayer.framebuffer`, per-eye
  `getViewport(view)`, `projectionMatrix`, and `transform.inverse.matrix`.
- No WebGPU, no `XRGPUBinding`, no browser flags.

`web/scripts/build-pages.sh` now copies `drive.html`/`drive.js` and rewrites the
pkg version path, so the page is available on the dev preview.

## Files

- `crates/sim-render/src/renderer.rs` — external target, per-eye views, stats.
- `crates/sim-render/src/lib.rs` — feature-gated `ExternalViewer`.
- `crates/sim-render/Cargo.toml` — `xr-external` feature and optional `wgpu-hal`.
- `web/wgpu-gl-xr-probe/Cargo.toml` — `sim-render` path dep with the feature.
- `web/wgpu-gl-xr-probe/src/lib.rs` — link the sim-render wasm-bindgen exports.
- `web/wgpu-gl-xr-probe/drive.html` / `drive.ts` — full-render page.
- `web/wgpu-gl-xr-probe/build.sh` — builds `drive.js`.
- `web/wgpu-gl-xr-probe/scripts/headless-check.*` — `PAGE=drive.html` support.
- `web/scripts/build-pages.sh` — deploy the T3c page.
- `Cargo.lock` — `sim-render` optional `wgpu-hal` edge.

## Verification

| Command | Result |
|---|---|
| `cargo check -p sim-render` | **Pass** |
| `cargo check -p sim-render --features xr-external --target wasm32-unknown-unknown` with probe HAL config | **Pass** |
| `cargo test -p sim-render` | **Pass** — 135 tests |
| `cargo clippy -p sim-render --all-targets -- -D warnings` | **Pass** |
| `ESBUILD=... bash web/wgpu-gl-xr-probe/build.sh` | **Pass** — `drive.js` 22.9 KB |
| Headless `PAGE=drive.html ... selftest=1` chase/side/cockpit/bonnet | **Pass** (`passed: true`, car present, no style trees, outline off) |
| `cargo fmt --check`, `git diff --check` | **Pass** |
| S25 / Quest `immersive-vr`, hardware stereo, FFR, 72/90 Hz | **Not run** |

Headless evidence (abridged, chase):

```json
{
  "mode": "t3c-production-drive-scene",
  "renderInfo": "external-framebuffer=1024x512 format=Rgba8Unorm depth=Depth32Float msaa=1 grass=off outline=off draws=84 triangles=454578",
  "scene": {"vertices": 571238, "triangles": 227290, "textures": 18, "drawCalls": 42, "trackTriangles": 208188, "carTriangles": 19102},
  "flatCamera": {"eye": [0, 1.4, 0], "target": [0, 1, -6], "fovY": 1},
  "width": 1024,
  "height": 512,
  "cpuMs": 39.1,
  "blits": 0,
  "directBinds": 2,
  "leftOccupancy": 0.9986,
  "rightOccupancy": 0.9986,
  "diffFraction": 0.0715,
  "meanAbsDiff": 3.172,
  "complete": true,
  "glError": 0,
  "depthFormat": "Depth32Float",
  "externalMode": true,
  "grassOff": true,
  "grassShader": false,
  "grassTexture": false,
  "productionScene": true,
  "productionCar": true,
  "noStyleVegetation": true,
  "noStyleTrees": true,
  "draws": 84,
  "triangles": 454578,
  "nonEmptyBothEyes": true,
  "viewsDiffer": true,
  "passed": true
}
```

Per-mode headless results (`?selftest=1&camera=<mode>`):

| Mode | Flat eye | Flat target | L/R occupancy | Diff fraction | Mean abs diff | Draws | Triangles | Passed |
|---|---|---|---|---|---|---|---|---|
| `chase` | `(0, 1.4, 0)` | `(0, 1.0, -6)` | 0.999 / 0.999 | 0.072 | 3.17 | 84 | 454578 | yes |
| `side` | `(0, 1.4, 0)` | `(-2.2, 0.75, -3.3)` | 0.996 / 0.996 | 0.141 | 6.60 | 84 | 454578 | yes |
| `cockpit` | `(-0.35, 1.10, 0.25)` | `(-0.35, 1.00, -20.0)` | 0.918 / 0.913 | 0.134 | 12.46 | 84 | 454578 | yes |
| `bonnet` | `(0, 1.25, -0.14)` | `(0, 1.05, -20.0)` | 1.000 / 1.000 | 0.069 | 2.33 | 84 | 454578 | yes |

Each run: `blits=0`, `directBinds=2`, `FRAMEBUFFER_COMPLETE`, `glError=0`,
grass off, production car present, no style vegetation/trees. Screenshots:
`/tmp/lapster-t3c-{chase,side,cockpit,bonnet}.png` (validation readback only).
The only console warning was Chromium's `GPU stall due to ReadPixels`.

## Hardware steps

**https://joegaffey.com/lapster-dev/web/wgpu-gl-xr-probe/drive.html**

1. Open on S25 / Quest Browser / desktop Chrome + OpenXR. No WebGPU flag and no
   `XRGPUBinding` are required.
2. Confirm the panel shows the production scene counts, `grass=off`,
   `outline=off`, `external mode`, `Rgba8Unorm`, and `Depth32Float`.
3. Click **Enter VR**.
4. Confirm both eyes show the real car ahead on the production track with
   materials/textures/shadows, no style-spike procedural tree scene, no black
   eye, no obvious double image, and no validation errors.
5. Record: stereo/IPD, layer framebuffer size, `fixedFoveation`, whether depth is
   accepted, frame interval, CPU ms, and draws/triangles.
6. Repeat with FFR on/off at the headset refresh rate.
7. `?selftest=1` runs the flat full-scene FBO check;
   `?selftest=1&camera=side|cockpit|bonnet` exercises each preset.

Do not treat S25 3DoF as 6DoF validation.

## Risks

- **Hardware unknown:** real XR session, stereo, depth acceptance, colour
  format, FFR, and 72/90 Hz are not validated here.
- **Wasm size:** forcing the whole `sim-render` crate into the probe grows the
  wasm and load cost; T3b's small probe shares the same binary now.
- **No culling/LOD yet:** ~455k triangles/frame with both eyes, shadow, and
  the full scene after the outline pass is off; the headless CPU number is
  SwiftShader, not hardware.
- **No MSAA:** external FBO is sample_count 1; quality comes from the runtime or
  post-process AA.
- **Grass only is off:** production track foliage remains (no style-spike
  procedural vegetation); grass cost is not in this measurement.
- **Debug depth label fixed** to `Depth32Float`; earlier T3b text said
  `depth24plus`.
- **Feature-gated HAL check:** the root `sim-render` build does not include the
  external wrapper; the probe's patched HAL is required for the feature build.
- **Deployment:** `build-pages.sh` now copies the T3c page; verify the deployed
  `drive.js` path after the Pages build.

## Recommendation

**test.**

The full production renderer is proven headlessly through the no-copy external
FBO with grass off. The next gate is S25/Quest hardware: stereo, depth, FFR, and
frame time. Promotion should follow the strict workflow; the 32-line HAL patch
still needs an upstream/rebase plan.

## Open questions

1. Does the S25/Quest XR layer accept the production `Depth32Float` attachment?
2. Does the full scene render stereo correctly with the production camera
   matrices and the T3a Y-flip?
3. What are the per-eye frame times at 72/90 with FFR on/off?
4. What is the wasm load/memory cost of the full `sim-render` scene on mobile?
5. How much do trees/vegetation cost once grass is off?
6. Can the HAL constructor be upstreamed so the feature no longer needs the
   probe-local patch?

## Spike manifest

```json
{
  "spike": "vr-t3c",
  "status": "COMPLETE",
  "objective": "Render the production Drive scene (real car at the track spawn plus loop-spline track) per eye into XRWebGLLayer.framebuffer through the T3a external-FBO seam, with the car ahead of the XR origin, grass disabled, outline/toon off, and chase/side/cockpit/bonnet presets.",
  "interfaces_tested": [
    "sim-render Renderer::new_external/render_external, ExternalView, PassStats",
    "Renderer::set_outline_enabled/outline_enabled and external_state outline field",
    "feature-gated ExternalViewer, set_camera_mode/camera_mode/toon/flat_camera",
    "T3a texture_from_raw_framebuffer, ExternalViewer::create and render",
    "WebGL2 external FBO, wgpu-owned Depth32Float, Rgba8Unorm, sample_count=1",
    "XRWebGLLayer/framebuffer, getViewport, projectionMatrix, transform.inverse.matrix"
  ],
  "changes": {
    "branch": "spike/vr-t3c",
    "base": "spike/vr-t3b@7f5abf6",
    "files": [
      "crates/sim-render/src/renderer.rs",
      "crates/sim-render/src/lib.rs",
      "crates/sim-render/Cargo.toml",
      "web/wgpu-gl-xr-probe/Cargo.toml",
      "web/wgpu-gl-xr-probe/src/lib.rs",
      "web/wgpu-gl-xr-probe/drive.html",
      "web/wgpu-gl-xr-probe/drive.ts",
      "web/wgpu-gl-xr-probe/build.sh",
      "web/wgpu-gl-xr-probe/scripts/headless-check.sh",
      "web/wgpu-gl-xr-probe/scripts/headless-check.cjs",
      "web/scripts/build-pages.sh",
      "docs/spikes/vr-t3c.md",
      "Cargo.lock"
    ]
  },
  "verification": [
    {"cmd": "cargo check -p sim-render", "passed": true},
    {"cmd": "cargo check -p sim-render --features xr-external --target wasm32-unknown-unknown (probe HAL config)", "passed": true},
    {"cmd": "cargo test -p sim-render", "passed": true},
    {"cmd": "cargo clippy -p sim-render --all-targets -- -D warnings", "passed": true},
    {"cmd": "probe build.sh", "passed": true},
    {"cmd": "headless PAGE=drive.html selftest=1 (chase/side/cockpit/bonnet)", "passed": true},
    {"cmd": "S25/Quest immersive-vr, FFR, 72/90", "passed": false}
  ],
  "findings": [
    "The production Drive scene renders through the external XR FBO with 0 blits and both eyes distinct.",
    "T3c now uses Scene::build_garage with the real car at the production spawn; no build_style_spike* call remains.",
    "A rigid scene->local-floor transform puts the car 6 m ahead of the XR origin and the flat self-test uses the same framing.",
    "The self-test asserts the production car is present and that no style-spike vegetation/style-* meshes exist.",
    "Grass can be disabled independently; external mode uses Rgba8Unorm, Depth32Float, sample_count=1.",
    "The feature-gated ExternalViewer keeps the normal sim-render/root build unchanged.",
    "External/VR outline/toon is off by default; the production surface path still defaults on.",
    "Camera presets chase/side/cockpit/bonnet all pass the headless flat FBO check with 0 blits.",
    "The full scene is 571238 verts/227290 tris/18 textures/84 draws/454578 tris per frame headlessly with outline off."
  ],
  "risks": [
    "No headset XR run; depth/stereo/FFR/frame time unvalidated.",
    "Wasm size and mobile load cost increased.",
    "No culling/LOD; ~455k tris/frame with both eyes and shadows after outline is off.",
    "No MSAA; FFR/quality trade-off remains."
  ],
  "recommendation": "test",
  "open_questions": [
    "Does the XR layer accept Depth32Float?",
    "What is the S25/Quest full-scene frame time at 72/90 with FFR?",
    "What is the wasm load/memory cost on mobile?",
    "Can the HAL constructor be upstreamed?"
  ]
}
```
