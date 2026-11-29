# Spike: vr-wgpu-probe (T2)

- Status: Complete (headless verified; XR hardware pending)
- Date: 2026-11-29
- Branch: `spike/vr-wgpu-probe` (from `dev` at `498c6f6`)
- Code commit: `8e7abc4` (`spike(vr-wgpu-probe): add minimal wgpu WebXR presentation probe`)
- Related: `docs/spikes/vr-study.md` (T1/T2 plan),
  `docs/adr/0023-vr-webxr-rendering-path.md`,
  `docs/adr/0024-vr-pwa-and-drive-integration.md`,
  `web/xr-lab/` (T1 lab), `crates/sim-render/`

## Objective

Determine whether wgpu 30.0.1 can present stereo to WebXR on the current stack,
and whether the existing `sim-render` Mazda renderer can be reused. This is T2
from `docs/spikes/vr-study.md`:

- **Test A** — can the wgpu WebGL2 backend target `XRWebGLLayer.framebuffer`
  without a copy?
- **Test B** — can a wgpu-created WebGPU device be used with `XRGPUBinding`
  (the three primitives from wgpu PR #9350: `xr_compatible`,
  `Device::as_webgpu`, external `GPUTexture` import)?
- **T2b** — what would it take to render the real Mazda through the working path?

The probe is independent of `web/xr-lab/`, uses no production scene, and is not
wired into the production renderer.

## Headline result

**The critical unknown is much smaller than the T2 plan assumed.** wgpu 30.0.1
already ships two of the three PR #9350 primitives:

| Primitive | wgpu 30.0.1 status |
|---|---|
| `RequestAdapterOptions::xr_compatible` | **Missing** (one field + one mapping) |
| `Device::as_webgpu()` | **Present** (`src/api/device.rs:426`) |
| External `GPUTexture` import | **Present** as `Device::create_texture_from_webgpu_handle()` (`src/api/device.rs:403`) |
| `Texture::as_webgpu()` | **Present** (`src/api/texture.rs:76`) |
| Raw JS `xrCompatible` binding | **Present** in wgpu's vendored WebGPU bindings (`gen_GpuRequestAdapterOptions.rs:99-109`) |

So the interop patch is **one field and one mapping**, not a vendored fork of
three APIs. The probe validates the other two primitives end-to-end in headless
Chromium and is ready for the actual XR session on hardware.

## Environment / browser / headset / flag state

| Item | Value |
|---|---|
| Host | Linux dev server, no XR runtime, no headset |
| Browser used for verification | Playwright Chromium **156.0.8078.4** (headless) |
| WebGPU adapter in verification | SwiftShader (`google / swiftshader`) |
| WebGPU flags used | `--enable-unsafe-webgpu --enable-features=Vulkan` |
| `navigator.xr` | present |
| `immersive-vr` | **not supported** (no XR runtime) |
| `XRGPUBinding` | **absent** (no XR runtime/flags) |
| `XRWebGLLayer` | present |
| WebGL2 renderer | ANGLE/Vulkan, SwiftShader |
| Hardware XR | **not available on this rig** |
| Known hardware context | Samsung S25 + Android Chrome T1 is **3DoF only**; 6DoF is expected on PC/Quest-class |
| Quest / PC VR | manual, pending (see [Try it](#try-it)) |

No headset result is claimed here. The XR session, `XRGPUBinding`, per-eye
sub-image textures, and frame times must be confirmed on Quest Browser 156
(with the WebXR experiments/incubations flags) and desktop Chrome + OpenXR.

## What was built

`web/wgpu-xr-probe/` — a standalone Rust/wasm crate (not a root-workspace
member) plus a minimal page:

- `src/lib.rs` — wgpu 30.0.1 probe:
  - creates a BrowserWebGPU adapter/device and returns the raw JS `GPUDevice`
    from `Device::as_webgpu()`;
  - builds one triangle-list cube pipeline and one line-list grid pipeline in
    WGSL;
  - per XR view, wraps `XRWebGPUSubImage.colorTexture` / `depthStencilTexture`
    with `Device::create_texture_from_webgpu_handle()` and renders directly into
    them with the view's viewport and projection/view matrices;
  - a non-XR `probe_selftest()` that creates a wgpu texture, reads its raw
    `GPUTexture` via `Texture::as_webgpu()`, re-wraps it with
    `create_texture_from_webgpu_handle()`, clears it, and checks the validation
    error scope;
  - a `probe_webgl2_surface()` diagnostic for Test A.
- `main.ts` — WebXR glue: capability detection, `immersive-vr` request with
  `requiredFeatures: ['webgpu', 'local-floor']`, `new XRGPUBinding(session,
  device)`, `getPreferredColorFormat()`, `createProjectionLayer()`,
  `session.updateRenderState({ layers })`, per-frame `getViewSubImage()` and
  per-eye render calls, frame/CPU instrumentation.
- `index.html` — flat diagnostics panel (not visible in-headset).
- `build.sh` — cargo + wasm-bindgen + esbuild (does not touch production build
  scripts).
- `Cargo.toml` — pins `wgpu = "=30.0.1"` to match `crates/sim-render`;
  `wasm-bindgen = "=0.2.129"`, `js-sys = "=0.3.106"` to match the repo lock.

### The one missing primitive and the shim

`RequestAdapterOptions` in wgpu-types has no `xr_compatible` field, and
`backend/webgpu.rs::request_adapter` maps only power/fallback/surface options:

```rust
// wgpu-30.0.1/src/backend/webgpu.rs, request_adapter (lines ~1661-1700)
let mapped_options = webgpu_sys::GpuRequestAdapterOptions::new();
// ... power preference ...
let adapter_promise = gpu.request_adapter_with_options(&mapped_options);
```

The vendored bindings already contain `set_xr_compatible`, so the fix is only
wiring. The probe does **not** fork wgpu for the timebox; it uses a narrow
spike-only shim that adds `xrCompatible: true` only while the XR device is being
requested:

```ts
const gpuCtor = globalThis.GPU;
if (gpuCtor?.prototype?.requestAdapter) {
  const original = gpuCtor.prototype.requestAdapter;
  gpuCtor.prototype.requestAdapter = function (options = {}) {
    if (xrAdapterRequested) return original.call(this, { ...options, xrCompatible: true });
    return original.call(this, options);
  };
}
```

This is a probe harness, not a production design. Production should use the
one-field wgpu patch below (or a small fork/pin) because a global prototype shim
is fragile and can affect unrelated `requestAdapter` callers.

## Test A — wgpu WebGL2 backend + `XRWebGLLayer`

**Result: FAIL. There is no no-copy seam in wgpu 30.0.1.**

### Empirical

On headless Chromium (WebGPU and GL flags), the Probe panel reports:

```
Test A seam: webgl2=true sameContextAfterWgpu=true makeXRCompatible=true
  wgpu GL surface adapter: Gl · ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero) ...))
```

A JS-created `canvas.getContext('webgl2', { xrCompatible: true })` is reused by
wgpu's GL backend (same context object), and the context exposes
`makeXRCompatible()`. So acquiring an XR-compatible context is not the blocker.

### Exact failure (source)

wgpu's public surface API has no external-framebuffer target. The WebGL2 HAL
surface owns a private texture and framebuffer and presents by blitting to the
default framebuffer:

- `wgpu-hal-30.0.1/src/gles/web.rs::configure` creates an internal texture and
  `gl.create_framebuffer()`, attaching the texture as `COLOR_ATTACHMENT0`.
- `gles/web.rs::acquire_texture` returns a `Texture` wrapping that internal
  renderbuffer texture — never `XRWebGLLayer.framebuffer`.
- `gles/web.rs::present` binds `DRAW_FRAMEBUFFER = None` (the canvas default
  framebuffer) and blits the internal framebuffer to it (lines ~262-330).
- `gles/command.rs` can render to `TextureInner::ExternalFramebuffer` or
  `DefaultRenderbuffer`, but the web surface path constructs neither for normal
  surface rendering; `TextureInner::ExternalFramebuffer` is an internal native
  path (see `gles/mod.rs:435`) and is not reachable from the `wgpu` crate.
- `wgpu` exposes no `Surface`/`Texture` constructor that accepts an external
  framebuffer, and no accessor for the underlying `WebGL2RenderingContext`.

A hypothetical patch would have to make the WebGL2 surface treat the XR layer
framebuffer as its default renderbuffer, skip the present blit, suppress the
canvas resize, and add per-view viewports (`XRWebGLLayer.getViewport(view)`).
That is a `wgpu-hal` + `wgpu` change larger than the WebGPU-XR path, and even
then the present blit would be gone but the FFR/compositor integration would
still need work. **Treat option F (wgpu WebGL2 → XR framebuffer) as rejected for
30.0.1.** The T1 JS/WebGL2 lab remains the shipped baseline, but it is not the
production renderer.

## Test B — WebGPU `XRGPUBinding`

### Detection (page panel)

The page reports every required capability:

- `navigator.gpu` present/absent;
- `XRGPUBinding` present/absent;
- `requestAdapter({ xrCompatible: true })` → adapter/null, with adapter info;
- `immersive-vr` support via `isSessionSupported`;
- `XRWebGLLayer` and WebGL2 for the Test A baseline.

### Verified headlessly

With `--enable-unsafe-webgpu --enable-features=Vulkan`, the probe self-test
returns:

```json
{"backend":"BrowserWebGpu","adapter":"","device_as_webgpu":true,
 "texture_as_webgpu":true,"wrapped_texture":true,"validation_error":""}
```

This proves, on the pinned wgpu 30.0.1 and Chromium 156:

1. `Device::as_webgpu()` returns a usable raw `GPUDevice`
   (`[object GPUDevice]`).
2. `Texture::as_webgpu()` returns the raw `GPUTexture`.
3. `Device::create_texture_from_webgpu_handle()` wraps an external
   `GPUTexture`, and a render pass that clears the wrapped texture produces
   **no WebGPU validation error**.

The adapter-shim path was also verified headlessly (without an XR runtime):

```json
{"ok":true,"deviceType":"[object GPUDevice]","hasDevice":true,
 "shimCalls":2,"adapterInfo":"BrowserWebGpu · ",
 "deviceLabel":"wgpu-xr-probe device"}
```

`shimCalls: 2` is expected: wgpu's `new_instance_with_webgpu_detection()` probes
`requestAdapter` once, then the actual adapter request runs; both were forced to
`xrCompatible: true`.

### Not yet verified (hardware)

The following require a real XR runtime and are the remaining T2 unknowns:

- `requestSession('immersive-vr', { requiredFeatures: ['webgpu', 'local-floor'] })`
  succeeds;
- `new XRGPUBinding(session, device)` accepts the wgpu device;
- `binding.getPreferredColorFormat()` and `createProjectionLayer()` work;
- `binding.getViewSubImage(layer, view)` returns two sub-images;
- wrapping the sub-image color/depth textures and rendering per eye produces
  stereo with no validation errors;
- per-eye viewport, format, depth format acceptance;
- frame interval / CPU encode on the target device.

The page is instrumented for all of these; the diagnostics panel is flat-only,
so on a headset use the desktop mirror or Chrome remote debugging.

## T2b — can the real `sim-render` Mazda use this path?

**Yes, for the WebGPU-XR path, with a presentation-layer refactor.** The scene,
materials, shaders, and draw graph can be reused; the main work is separating
"surface presentation" from "scene rendering".

Inspection of `crates/sim-render/src/renderer.rs` (dev at `498c6f6`):

- `Renderer::render()` acquires a window surface texture, renders the whole
  scene once into `msaa_color_view` (if MSAA is on) and resolves to the surface
  view, then calls `queue.present(output)` (`renderer.rs:1341-1685`). There is
  **no post-processing pass** after the scene pass, which is good for FFR.
- The pass draws sky, meshes (including the Mazda), grass, particles, lines, and
  debug geometry with a single `camera_bind_group` (`renderer.rs:1460-1680`).
- The camera is `Camera { eye, target, fov_y }` (`camera.rs`); the uniform
  derives `view_proj` and the camera basis from it (`renderer.rs:2800-2870`).
  There is no raw view/projection matrix input.
- `DEPTH_FORMAT` is `Depth32Float` (`renderer.rs:18`); MSAA defaults to 4
  samples and can be changed with `set_msaa_samples()`.

Minimal adaptation:

1. **Inject the device/queue and target format.** Add an XR constructor or a
   seam that accepts an externally-created XR-compatible `wgpu::Device`/`Queue`
   and the layer's preferred color/depth formats, instead of creating a surface
   from a canvas.
2. **Generalize the scene pass target.** Split `render()` into a surface path
   and an XR path that takes external color/depth views (from
   `create_texture_from_webgpu_handle`), a per-eye viewport, and no
   `surface.present()`.
3. **Add raw XR camera input.** A per-eye `Camera` override that supplies
   `view_proj = projection * view`, the eye position, and right/up vectors from
   the `XRView`/pose. `camera_uniform()` already writes these fields.
4. **Render twice per frame (two-pass).** For each `XRView`, set the camera,
   set the viewport from `subImage.viewport`, and run the existing scene pass
   into that eye's sub-image. Multiview is not assumed.
5. **MSAA vs FFR.** The current MSAA path renders into an intermediate color
   texture and resolves to the final target. For fixed foveation, the runtime
   needs the final eye framebuffer; force `set_msaa_samples(1)` (or otherwise
   render directly to the eye texture) for XR and measure the quality/perf
   trade-off.
6. **Depth format.** Use the XR layer's depth texture through
   `create_texture_from_webgpu_handle`, and make the renderer depth format
   configurable; verify whether the runtime accepts `depth32float` or requires
   `depth24plus`.
7. **Wasm seam.** Expose a small `XrPresenter` wasm API: create the XR device,
   return the raw `GPUDevice` for `XRGPUBinding`, and accept per-eye
   color/depth handles, viewport, and matrices. The existing Drive page would
   drive the XR frame loop; physics/race/net remain untouched.

**Blocker for this spike:** no XR runtime/headset on this rig, so the real
Mazda was not rendered through XR. The blocker is hardware, not the wgpu API.
The second blocker for production is the missing `xr_compatible` field; the
one-field patch removes it.

**Product implication:** the WebGPU-XR path preserves the single renderer and
is the right long-term choice. Test A would require a wgpu-hal fork and would
lose the no-copy/FFR property, so it should stay rejected. If hardware
validation fails or the flag-gated baseline is unacceptable, the scoped
JS/WebGL2 presenter (option E in ADR-0023) remains the fallback, not a second
long-term engine.

## Per-eye frame times

**Not measured** — there is no XR runtime/headset on this rig, so any number
would be meaningless. The page instruments, once it runs on hardware:

- XR frame time (`XRSession.requestAnimationFrame` timestamp) and frame interval
  average/min/max + derived Hz;
- CPU time for `begin_frame` + both `render_view` calls + `end_frame`;
- per-eye CPU encode time;
- eye texture size and per-eye viewport.

This is CPU/JS timing only. WebXR does not expose a timestamp query for the
layer's texture here; GPU time must be inferred from frame interval and the
runtime's frame-rate behavior. On hardware, record the panel values at 72/90 Hz
with the scene as-is, then repeat with MSAA off for the FFR comparison.

## Try it

### Local (this rig)

```bash
# from the worktree root
ESBUILD=/home/joe/code/lapster/web/node_modules/.bin/esbuild \
  bash web/wgpu-xr-probe/build.sh
python3 -m http.server 8799 --bind 127.0.0.1
# open http://127.0.0.1:8799/web/wgpu-xr-probe/
```

The probe page loads without XR and reports capabilities; on this rig it shows
`XRGPUBinding: absent`, `immersive-vr: not supported`, and the WebGPU self-test
with the flags above.

### Dev preview (architect)

After the architect applies the build entries and deploys
`ref=spike/vr-wgpu-probe` (see [Proposed changes](#proposed-changes)), the URL is:

**https://joegaffey.com/lapster-dev/web/wgpu-xr-probe/**

### Quest Browser 156

1. Enable `chrome://flags` → "webxr experiments" and
   `chrome://flags/#webxr-incubations` (names/availability vary by build);
   restart the browser. `XRGPUBinding` must show **present**.
2. Open the URL over HTTPS. Check the panel: `navigator.gpu`, `XRGPUBinding`,
   `immersive-vr: supported`, `requestAdapter({xrCompatible:true}): adapter`,
   and the wgpu self-test.
3. Click **Enter VR**. Expect a colored cube at about 1.35 m and a floor grid in
   both eyes, with 6DoF head parallax.
4. Confirm no WebGPU validation errors and both eyes render (no black eye, no
   obvious double image).
5. Exit and record the frame panel (frame interval/Hz, CPU encode, eye texture
   and viewport, formats).
6. If it fails, record the exact error text from the panel/remote console and
   the browser version + flag state.

### Desktop Chrome + OpenXR

Same page; enable `#enable-unsafe-webgpu` and the WebXR incubations flag, with
an OpenXR runtime and headset. Record the same values.

## Proposed changes

### Files in this spike

- `web/wgpu-xr-probe/Cargo.toml` — standalone crate, pinned wgpu 30.0.1.
- `web/wgpu-xr-probe/src/lib.rs` — wgpu probe / interop / selftest.
- `web/wgpu-xr-probe/main.ts` — WebXR glue and instrumentation.
- `web/wgpu-xr-probe/index.html` — flat diagnostics page.
- `web/wgpu-xr-probe/build.sh` — isolated build.
- `web/wgpu-xr-probe/.gitignore` — generated `main.js`, `target/`, `Cargo.lock`.
- `docs/spikes/vr-wgpu-probe.md` — this report.

### wgpu one-field patch (proposed, not applied here)

Keep wgpu 30.0.1 and add the missing primitive:

```diff
--- a/wgpu-types/src/adapter.rs
+++ b/wgpu-types/src/adapter.rs
@@
 pub struct RequestAdapterOptions<S> {
     pub power_preference: PowerPreference,
     pub force_fallback_adapter: bool,
     pub compatible_surface: Option<S>,
     pub apply_limit_buckets: bool,
+    /// WebXR/WebGPU binding: request an XR-compatible adapter.
+    pub xr_compatible: bool,
 }
@@
         Self {
             power_preference: PowerPreference::default(),
             force_fallback_adapter: false,
             compatible_surface: None,
             apply_limit_buckets: false,
+            xr_compatible: false,
         }
```

```diff
--- a/wgpu/src/backend/webgpu.rs
+++ b/wgpu/src/backend/webgpu.rs
@@
         if let Some(mapped_pref) = mapped_power_preference {
             mapped_options.set_power_preference(mapped_pref);
         }
+        if options.xr_compatible {
+            mapped_options.set_xr_compatible(true);
+        }
```

No patch is needed for `Device::as_webgpu()`,
`Texture::as_webgpu()`, or `create_texture_from_webgpu_handle()`; they already
exist in 30.0.1. The patch must be rebased with the pin. `RequestAdapterOptions`
is `#[repr(C)]`, so adding a field changes its ABI; a fork/pin is a maintenance
cost to record in `docs/tech-debt.md`. Upstream issue #8329 can cite this
finding. A JavaScript prototype shim (used here) is acceptable for a spike but
not for production.

### Build entries (architect-owned)

`web/scripts/build-viewer.sh` (after the existing esbuild lines):

```diff
+npx esbuild web/wgpu-xr-probe/main.ts --bundle --format=esm --outfile=web/wgpu-xr-probe/main.js --external:../pkg/*
```

The wasm must also be built before esbuild. Proposed `package.json` script (or
an inline step in `build-viewer.sh`):

```diff
+  "build:xr-probe": "bash scripts/build-xr-probe.sh",
```

where `scripts/build-xr-probe.sh` runs the cargo + wasm-bindgen steps from
`web/wgpu-xr-probe/build.sh` and writes `web/pkg/wgpu-xr-probe/`. The spike
deliberately does not edit `web/scripts/**` or `package.json`.

`web/scripts/build-pages.sh` (page loop):

```diff
-for viewer in drive garage track-viewer track-editor track-import style-spike debug-viewer multiplayer wheel-lab audio-tune; do
+for viewer in drive garage track-viewer track-editor track-import style-spike debug-viewer multiplayer wheel-lab audio-tune wgpu-xr-probe; do
```

`cp -R web/pkg` already copies the probe wasm, and the existing page version
rewrite handles `../pkg/` paths.

### ADR-0023 update (proposed; `docs/adr/**` is architect-owned)

Replace the T2 assumptions with the observed state:

- **Context:** wgpu 30.0.1 already exposes `Device::as_webgpu()`,
  `Texture::as_webgpu()`, and `Device::create_texture_from_webgpu_handle()`;
  only `RequestAdapterOptions::xr_compatible` is missing. The interop patch is
  one field + one mapping, not three new APIs.
- **Decision 3, Preferred:** "wgpu WebGPU backend + `XRGPUBinding`, via the
  one-field `xr_compatible` patch (or a pinned fork). T2 headless results:
  device/texture interop and the shim-forced adapter path pass on Chromium 156;
  XR presentation is pending Quest/PC hardware. Promote only after stereo is
  observed on hardware."
- **Decision 3, Fallback A:** change from "only viable if wgpu exposes a
  supported seam" to "**rejected for 30.0.1**: no public no-copy seam; the
  WebGL2 HAL surface owns a private framebuffer and blits to the default
  framebuffer, so it cannot target `XRWebGLLayer.framebuffer` without a larger
  `wgpu-hal` fork and FFR loss."
- **Consequences:** add that the production path needs a presentation seam in
  `sim-render` (device injection, per-eye external targets, raw XR camera
  matrices, MSAA off for FFR), and that the JS/WebGL2 presenter remains the
  fallback if hardware flags are unacceptable.
- **Follow-up:** run T2b on the real Mazda on Quest/PC; record per-eye frame
  time and the 72/90 Hz decision; update the ADR to Accepted/Rejected through the
  strict workflow.

## Verification

| Command | Passed | Notes |
|---|---|---|
| `cargo build --release --target wasm32-unknown-unknown --manifest-path web/wgpu-xr-probe/Cargo.toml` | Yes | wgpu 30.0.1, ~11.8 s after dependencies |
| `web/wgpu-xr-probe/build.sh` (cargo + wasm-bindgen + esbuild) | Yes | wasm ~2.1 MB (unoptimized), `main.js` 13.9 KB |
| Headless Chromium load, capability panel | Yes | Chromium 156.0.8078.4; no page errors |
| Probe selftest, `--enable-unsafe-webgpu --enable-features=Vulkan` | Yes | `device_as_webgpu:true`, `texture_as_webgpu:true`, `wrapped_texture:true`, no validation error |
| Adapter shim path (`probe_init_xr` without XR) | Yes | returns `[object GPUDevice]`; `shimCalls:2` |
| Test A GL seam diagnostic | Yes | `sameContextAfterWgpu=true`, `makeXRCompatible=true`; no external-framebuffer API (source) |
| Baseline headless (no flags) | Expected | no WebGPU adapter; `requestAdapter({xrCompatible:true}) = null` |
| Actual XR session / stereo / frame time | **Not run** | no XR runtime/headset on this rig; manual Quest/PC |
| `git diff --check` | Yes | no whitespace errors |

## Findings

1. **wgpu 30.0.1 already contains 2/3 of the T2 interop primitives.** The
   remaining work is a one-field `xr_compatible` mapping; no vendored fork is
   required to prove the path.
2. **The external-texture primitive works.** `create_texture_from_webgpu_handle`
   wrapped a real JS `GPUTexture` and rendered to it with no validation error in
   headless Chromium 156/SwiftShader.
3. **The `xrCompatible` shim path works.** A shim-forced
   `requestAdapter({xrCompatible:true})` produced a wgpu device whose
   `as_webgpu()` is a real `GPUDevice`; this is the object `XRGPUBinding` needs.
4. **Test A has no no-copy seam.** wgpu's WebGL2 HAL surface presents through a
   private renderbuffer/framebuffer via a blit to the default framebuffer; there
   is no public API for `XRWebGLLayer.framebuffer`. Treat option F as rejected.
5. **`sim-render` is adaptable to WebGPU-XR.** The scene is a single pass with
   an MSAA resolve and no post-processing; a presentation seam (device/target
   injection, per-eye viewport and raw matrices, MSAA off for FFR) reuses the
   Mazda, materials, and draw graph.
6. **XR presentation remains a hardware test.** No headset/runtime here; the
   probe page is built and instrumented for the first real run.

## Risks

- WebXR/WebGPU (`XRGPUBinding`, `createProjectionLayer`, `getViewSubImage`) is
  an **Editor's Draft**; names/shapes can change. The probe follows the official
  barebones sample.
- **Flag-gated**: Quest Browser 156 lists WebGPU-in-WebXR but earlier releases
  required "webxr experiments"; a user-facing build cannot depend on
  `chrome://flags`.
- A global `requestAdapter` shim is spike-only and could affect unrelated
  callers; production should use the one-field wgpu patch.
- Raw texture descriptors must match the runtime's `GPUTexture`. The probe
  passes the runtime's width/height/layers and view descriptor; a mismatch
  produces validation errors, not memory unsafety.
- `#[repr(C)] RequestAdapterOptions` ABI changes with the patch; pin and rebase
  cost.
- MSAA/resolve may defeat FFR; XR should measure with MSAA off. The real Mazda
  frame budget at 72/90 Hz is still unknown.
- Depth format support varies; `depth24plus` is requested, `depth32float` is the
  renderer's native format. Verify on hardware.
- `getViewSubImage()`/`getViewDescriptor()` behavior may differ across UAs; the
  probe assumes the sample API.
- No XR UI: the diagnostics panel is flat-only, as required by the product
  direction.

## Recommendation

**test**

Apply the build entries, deploy `spike/vr-wgpu-probe` to the dev preview, and
run it on Quest Browser 156 (with the WebXR experiments/incubations flags) and
desktop Chrome + OpenXR. This is the only way to close T2. If stereo renders
with no validation errors, promote the one-field wgpu patch and the `sim-render`
presentation seam through the strict workflow and run T2b on the real Mazda
track. Do not commit a wgpu fork or production integration on headless evidence
alone. If the flags make WebGPU-XR unusable on target hardware, keep the T1
WebGL2 baseline and the scoped JS/WebGL2 presenter as the fallback.

## Open questions

1. Does Quest Browser 156 (and desktop Chrome + OpenXR) enter `immersive-vr`
   with `requiredFeatures: ['webgpu','local-floor']`, construct `XRGPUBinding`
   from the wgpu device, and render both eyes with no validation errors?
2. What are `getPreferredColorFormat()` and the accepted depth format on each
   target, and does `depth32float` work?
3. What is the per-eye frame time for the real Mazda + spline track at 72/90 Hz
   with MSAA off vs on, and does FFR help?
4. Is the flag state required on 156.0, and can it be enabled without
   `chrome://flags` for a user-facing build?
5. Should production use the one-field wgpu patch or wait for upstream #8329?
6. Is multiview/space-warp available on the target and worth the complexity, or
   is two-pass per-eye the only supported path?
7. Does `subImage.getViewDescriptor()` remain stable across Quest/Chrome
   versions, or must the probe derive the array layer itself?
8. What does `sim-render`'s MSAA path cost when forced off for FFR, and is the
   visual regression acceptable?

## Spike manifest

```json
{
  "spike": "vr-wgpu-probe",
  "status": "COMPLETE",
  "objective": "Determine whether wgpu 30.0.1 can present stereo to WebXR via XRGPUBinding and whether the existing sim-render Mazda renderer can be reused; test wgpu WebGL2 + XRWebGLLayer for a no-copy seam.",
  "interfaces_tested": [
    "crates/sim-render (wgpu 30.0.1; Renderer::render surface path, MSAA resolve, camera_uniform, Depth32Float)",
    "wgpu 30.0.1: RequestAdapterOptions, Device::as_webgpu, Texture::as_webgpu, Device::create_texture_from_webgpu_handle",
    "WebXR: navigator.xr.isSessionSupported, requestSession('immersive-vr', requiredFeatures ['webgpu','local-floor'])",
    "WebXR/WebGPU binding: XRGPUBinding, getPreferredColorFormat, createProjectionLayer, getViewSubImage, getViewDescriptor, updateRenderState({layers})",
    "WebXR/WebGL2 baseline: XRWebGLLayer, WebGL2 xrCompatible/makeXRCompatible",
    "web/xr-lab/main.ts (T1 lab; read-only reference)"
  ],
  "changes": {
    "branch": "spike/vr-wgpu-probe",
    "commits": ["8e7abc4", "7cac0ac"],
    "files": [
      "web/wgpu-xr-probe/Cargo.toml",
      "web/wgpu-xr-probe/src/lib.rs",
      "web/wgpu-xr-probe/main.ts",
      "web/wgpu-xr-probe/index.html",
      "web/wgpu-xr-probe/build.sh",
      "web/wgpu-xr-probe/.gitignore",
      "docs/spikes/vr-wgpu-probe.md"
    ],
    "summary": "Standalone wgpu 30.0.1 wasm probe that renders a cube+grid per XR view via XRGPUBinding, plus a non-XR interop self-test and Test A GL seam diagnostic. No production integration."
  },
  "verification": [
    { "cmd": "cargo build --release --target wasm32-unknown-unknown --manifest-path web/wgpu-xr-probe/Cargo.toml", "passed": true },
    { "cmd": "web/wgpu-xr-probe/build.sh (cargo + wasm-bindgen + esbuild)", "passed": true },
    { "cmd": "headless Chromium 156 load (capability panel)", "passed": true },
    { "cmd": "probe_selftest with --enable-unsafe-webgpu --enable-features=Vulkan", "passed": true },
    { "cmd": "probe_init_xr adapter-shim path (headless, no XR runtime)", "passed": true },
    { "cmd": "Test A wgpu GL surface seam diagnostic", "passed": true },
    { "cmd": "git diff --check origin/dev...HEAD", "passed": true },
    { "cmd": "actual XR session / stereo / frame time on hardware", "passed": false }
  ],
  "findings": [
    "wgpu 30.0.1 already ships Device::as_webgpu(), Texture::as_webgpu(), and Device::create_texture_from_webgpu_handle(); only RequestAdapterOptions::xr_compatible is missing.",
    "create_texture_from_webgpu_handle wrapped a JS GPUTexture and rendered to it with no WebGPU validation error in headless Chromium 156/SwiftShader.",
    "A narrow requestAdapter({xrCompatible:true}) shim produced a wgpu device whose as_webgpu() is a real GPUDevice; this is the object XRGPUBinding needs.",
    "Test A fails: wgpu's WebGL2 HAL surface owns a private renderbuffer/framebuffer and presents by blitting to the default framebuffer; no public no-copy seam to XRWebGLLayer.framebuffer.",
    "sim-render is adaptable to WebGPU-XR with a presentation refactor (device injection, per-eye external color/depth targets, raw XR matrices, MSAA off for FFR).",
    "Actual XR session, stereo, and frame times remain a hardware test; no XR runtime/headset on this rig."
  ],
  "risks": [
    "XRGPUBinding/WebXR-WebGPU is an Editor's Draft and may change.",
    "WebGPU-in-WebXR remains flag-gated on Quest/Chrome; a user-facing build cannot depend on chrome://flags.",
    "The JS requestAdapter shim is spike-only; production needs the one-field wgpu patch or a pinned fork.",
    "The one-field patch changes a #[repr(C)] struct ABI and needs a rebase plan.",
    "MSAA/intermediate buffers may defeat fixed foveation; XR should measure with MSAA off.",
    "Raw external-texture descriptor mismatches produce validation errors; depth format support varies."
  ],
  "recommendation": "test",
  "open_questions": [
    "Does Quest Browser 156 (and desktop Chrome + OpenXR) render stereo via XRGPUBinding with no validation errors?",
    "What are getPreferredColorFormat() and the accepted depth format on each target?",
    "What is the real Mazda + spline per-eye frame time at 72/90 Hz with MSAA off/on and FFR?",
    "Is the WebXR experiments/incubations flag required on 156.0 for a user-facing build?",
    "Should production take the one-field wgpu patch now or wait for upstream issue #8329?",
    "Is multiview/space-warp available and worth it, or is two-pass per-eye the only path?",
    "Does getViewDescriptor() remain stable across Quest/Chrome versions?",
    "What is the sim-render MSAA-off visual/perf trade-off for FFR?"
  ]
}
```

## Sign-off

Architect to complete after reviewing the diff and report.

- Spike: `spike/vr-wgpu-probe`
- Decision: pending
- Verification: headless Chromium 156 + wgpu selftest; hardware XR pending
- Architect:
