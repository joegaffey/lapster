# Spike: vr-study

## Objective

Determine whether Lapster can deliver a first VR slice — a seated cockpit
hotlap/race on the existing Mazda RX-7 and spline track — on PC and Quest-class
Android through WebXR, with 6DoF head tracking, wheel/pedals and other supported
inputs, and a path to 90 fps on WebGPU with WebGL2 as the fallback. The study
must decide the rendering path before the first production slice, while keeping
the same Drive page for single-player and multiplayer and avoiding a separate VR
UI.

T1 (this spike) is a pure WebGL2 + WebXR lab in `web/xr-lab/`. It is deliberately
not wired into the production wgpu renderer. It proves the WebGL2 XR baseline and
gives the product owner a tryable page. The critical unknown — how the existing
Rust/wgpu renderer presents to XR eye textures — is deferred to T2.

## Requirements (product owner)

- First slice: seated cockpit hotlap/race on the existing Mazda + spline track.
- Targets: PC and Android (Quest-class) via WebXR.
- Seated with 6DoF; no extra comfort constraints yet.
- Wheel/pedals plus other supported inputs (Gamepad/WebHID where available).
- 90 fps target on WebGPU; WebGL2 fallback acceptable if necessary.
- UI later; no separate VR UI. Keep the same Drive page direction.
- Full cockpit later; a steering wheel will likely be needed soon.
- Single-player first, but the same Drive page serves single-player and
  multiplayer; do not architect multiplayer out.
- Exploratory study of the potential experience; PWA initially, production
  conversion only if successful.

### No-flags constraint (2026-11-29)

The product owner does not accept a VR solution that requires browser flags.
WebGPU-XR is therefore **not a production dependency**; it remains research until
the binding ships unflagged. The near-term no-flags path is WebGL2 +
`XRWebGLLayer`, which T1 implements.

T2 results that force this pivot:

- **wgpu WebGL2 → `XRWebGLLayer`: no-go.** wgpu's WebGL2 HAL surface owns a
  private renderbuffer/framebuffer and presents by blitting to the canvas default
  framebuffer; there is no public no-copy seam to the XR layer framebuffer.
- **wgpu WebGPU → `XRGPUBinding`: promising but not shippable.** wgpu 30.0.1
  already has two of the three primitives; only
  `RequestAdapterOptions::xr_compatible` is missing. But WebXR/WebGPU is an
  Editor's Draft and flag-gated in Chrome and Quest Browser.

Consequence: the first VR slice needs either a **separate WebGL2 XR presenter** or
a **wgpu WebGL2 HAL patch/fork**. That is a rendering-backend epic, not a small
fallback. The 90 fps WebGPU target is deferred.

## Prior art

- **WebXR + WebGL2** is the shipped baseline. `XRWebGLLayer` binds a WebGL
  framebuffer to an immersive session, and `XRView` supplies per-eye projection
  and view matrices. This is what T1 uses.
- **WebXR + WebGPU** is defined by the Immersive Web **WebXR/WebGPU Binding**.
  A WebGPU-compatible session requests the `webgpu` feature; an `XRGPUBinding`
  is constructed from the `XRSession` and an `xrCompatible` `GPUDevice`; layers
  provide `GPUTexture` subimages per view. It is an Editor's Draft, not a final
  standard. See the [spec](https://immersive-web.github.io/webxr-webgpu-binding/),
  [explainer](https://github.com/immersive-web/WebXR-WebGPU-Binding/blob/main/explainer.md),
  and the official
  [WebGPU VR barebones sample](https://github.com/immersive-web/webxr-samples/blob/main/webgpu/vr-barebones.html)
  (which detects `'XRGPUBinding' in window` and requests
  `navigator.gpu.requestAdapter({ xrCompatible: true })`).
- **Quest Browser** added experimental WebGPU-in-WebXR in 146.0, space-warp
  layers in 149.1, experimental WebGPU foveation in 150.1, and experimental
  WebGPU composition layers in 152.1 behind `chrome://flags` → "webxr
  experiments". Browser 156.0 (2026-11-13) lists "Support for WebGPU in WebXR",
  but the release note does not say the flag is gone for every device/feature.
- **wgpu** documents WebGPU and WebGL2 wasm targets but no WebXR path. The
  community has demonstrated the missing interop: wgpu PR #9350 added
  `xr_compatible`, `Device::as_webgpu()`, and
  `create_texture_from_webgpu()`; it was closed unmerged for contribution-policy
  reasons, not for technical rejection. Issue #8329 asks for the same integration
  and remains open.
- **`three-rs-wasm`** is cited in the briefing as prior art that vendored/patched
  wgpu for XR-compatible adapters, a `GPUDevice`, and external `GPUTexture`
  handling. I could not locate that patch in the public
  [takahirox/three-rs-wasm](https://github.com/takahirox/three-rs-wasm) README
  within the T1 timebox; that README describes a WebGPU-only renderer with no XR
  path. Treat the vendoring claim as reported prior art to confirm in T2, and
  treat the wgpu gap as confirmed by wgpu's own tracker (below).
- **Rust bindings:** `web-sys` WebXR bindings are unstable and require
  `RUSTFLAGS=--cfg=web_sys_unstable_apis` (wasm-bindgen
  [unstable APIs guide](https://wasm-bindgen.github.io/wasm-bindgen/web-sys/unstable-apis.html),
  [`XrSystem` docs](https://docs.rs/web-sys/latest/web_sys/struct.XrSystem.html)).
  This affects any Rust-side XR integration, not the T1 JS lab.
- **External analysis assessed (2026-11-29):** a generic Gemini primer,
  "WebXR Development with Rust and Wgpu" (created 2026-11-05, shared 2026-11-29,
  <https://share.gemini.google/gC9wutib0vmR>), was reviewed against this spike. It
  confirms the split of responsibilities (JS XR session loop, WASM `wgpu` core,
  `wasm-bindgen` matrix bridge), mandatory stereo (two-pass or multiview),
  zero-copy typed arrays, preallocation, the 8-11 ms frame budget, and a
  track/vehicle/headset transform hierarchy. It is **not** a design input for the
  rendering path: it predates the no-flags constraint, assumes the wgpu-to-XR
  presentation seam is trivial (the T2 no-go), never names `XRGPUBinding`/
  `xrCompatible` or the Editor's Draft/flag status, and recommends WebGPU-only
  render bundles that the near-term WebGL2 presenter cannot use. Two corrections:
  `XRWebGLLayer.getFramebufferResolution()` is not a real API (use
  `framebufferWidth`/`framebufferHeight` + `getViewport`), and WebHID is a
  progressive enhancement for force feedback, not the primary wheel/pedal path.

## Research and citations

### WebXR/WebGPU binding

- The WebXR/WebGPU Binding is an Immersive Web **Editor's Draft**. The proposed
  W3C Immersive Web WG charter (2026-10) lists the module with expected
  completion **2028 Q4**:
  <https://www.w3.org/2026/10/proposed-immersive-web-wg-charter.html>.
- A WebGPU-compatible session must be created with the `webgpu` feature; the
  adapter must be requested with `xrCompatible: true`; the `XRGPUBinding`
  constructor rejects a WebGL-compatible session or a non-XR `GPUDevice`.
  Projection matrices use a **[0, 1]** depth range instead of WebGL's [-1, 1].
  Supported color formats include `rgba8unorm`, `bgra8unorm`, `rgba16float`.
- Chrome has shipped WebGPU-XR behind flags. The wgpu PR test notes cite
  `chrome://flags/#webxr-incubations`; Quest uses `chrome://flags` → "webxr
  experiments". Flags and feature names can change.

### Meta Quest Browser 156

- Release notes, 156.0, updated 2026-11-13:
  <https://developers.meta.com/vr/downloads/package/browser/156.0/>. It lists
  "Support for WebGPU in WebXR" and "Updated to Chromium Milestone 156".
- Earlier releases were explicitly experimental:
  [146.0](https://developers.meta.com/vr/downloads/package/browser/146.0/),
  [152.1](https://developers.meta.com/vr/downloads/package/browser/152.1/)
  ("enable 'webxr experiments' under chrome://flags").
- Independent analysis (BANGEO, 2026-11-18) notes that the 156.0 note does not
  confirm the flag is no longer required for every feature/device and recommends
  recording browser version, OS, device, and flag state:
  <https://www.bangeo.net/tech-articles/quest-browser-156-webgpu-webxr>.
- **Conclusion:** no reliable default WebGPU-XR baseline. Treat WebGPU-XR as
  conditional, not assumed.

### wgpu and Rust

- wgpu web platform docs: WebGPU and WebGL2 wasm support, no WebXR:
  <https://wgpu.rs/doc/wgpu/documentation/platforms/web/index.html>.
- wgpu issue #8329, "document how to integrate wgpu with a webxr app", open:
  <https://github.com/gfx-rs/wgpu/issues/8329>. Maintainers identify
  `GPURequestAdapterOptions.xrCompatible` as the only WebGPU-specific piece but
  note it is unclear how to expose it through wgpu.
- wgpu PR #9350, "Add WebGPU backend interop for WebXR integration", closed
  unmerged: <https://github.com/gfx-rs/wgpu/pull/9350>. It adds exactly the three
  primitives the XR path needs:
  1. `RequestAdapterOptions::xr_compatible`,
  2. `Device::as_webgpu()` for the `GPUDevice`,
  3. `Device::create_texture_from_webgpu()` for external `GPUTexture`s.
  A working demo is referenced at
  <https://github.com/renzora/wgpu-webxr-webgpu>.
- Lapster pins `wgpu = 30.0.1` with the `webgl`, `webgpu`, and `wgsl` features
  (`crates/sim-render/Cargo.toml`). Any interop patch must be rebased on that
  version or a deliberate upgrade.

### WebGL2 fallback baseline

- `XRWebGLLayer` is the only WebGL framebuffer layer currently supported:
  [MDN](https://developer.mozilla.org/en-US/docs/Web/API/XRWebGLLayer).
- `fixedFoveation` is a per-frame value in [0, 1] on `XRWebGLLayer`; `null` means
  unsupported: [MDN](https://developer.mozilla.org/en-US/docs/Web/API/XRWebGLLayer/fixedFoveation).
- WebXR Layers (W3C Working Draft, 2026-11-25) defines `XRProjectionLayer`,
  texture arrays/multiview, and `fixedFoveation`:
  <https://www.w3.org/TR/webxrlayers-1/>.
- Meta's FFR guidance is important for the architecture: FFR applies only when
  rendering to the **final** eye framebuffer. Rendering the scene to an
  intermediate buffer and post-processing into the final frame defeats FFR; so
  does switching render targets mid-frame. Render other targets first, then the
  eye buffer:
  <https://developers.meta.com/vr/documentation/web/webxr-ffr/>.

### PWA on Quest

- An installed immersive PWA should call `requestSession` right after load; the
  app-icon tap counts as user activation. Gate the call on
  `getDigitalGoodsService` so it runs only in the installed PWA, and keep an
  Enter VR button in a flat browser tab:
  <https://developers.meta.com/vr/documentation/web/pwa-webxr/>.
- Meta's PWA overview distinguishes `2D` and `immersive` app modes and uses
  Bubblewrap/Trusted Web Activity for Store packaging:
  <https://developers.meta.com/vr/documentation/web/pwa-overview/>.
- WebXR requires a secure context (HTTPS); `requestSession` requires user
  activation or app launch:
  [MDN permissions](https://developer.mozilla.org/en-US/docs/Web/API/WebXR_Device_API/Permissions_and_security),
  [MDN requestSession](https://developer.mozilla.org/en-US/docs/Web/API/XRSystem/requestSession).
- Quest Browser does not support `display: fullscreen` for PWA installability;
  Meta requires `display` to be `standalone` or `minimal-ui` and does not support
  other values: <https://developers.meta.com/vr/documentation/web/pwa-gs/>. The
  current shared manifest uses `standalone` but `orientation: any`; a VR entry
  should be landscape.
- Background execution/push/storage are constrained. Meta's release notes list
  Background Fetch as enabled and Push Notifications as experimental/not available
  to all users: <https://latest.developers.meta.com/horizon/release-notes/web/>.
  Do not design the VR slice around background execution or push.

### Performance

- 90 Hz = **11.1 ms** per frame; 72 Hz = **13.9 ms**; 120 Hz = 8.3 ms. These are
  whole-frame two-eye budgets, not per-eye budgets.
- `XRSession.supportedFrameRates`, `frameRate`, and
  `updateTargetFrameRate(rate)` are specified in the WebXR Device API
  (Candidate Recommendation Draft, 2026-11-09):
  <https://www.w3.org/TR/webxr/>. `updateTargetFrameRate` rejects a rate not in
  `supportedFrameRates` with `TypeError`.
- Meta's frame-rate guidance: Browser defaults to 90 fps on Quest 2 and 72 fps on
  Quest headsets; use `supportedFrameRates` and measure frame time:
  <https://developers.meta.com/vr/documentation/web/webxr-frames/>.
- Levers: direct-to-eye rendering, fixed foveation, per-eye resolution/scale,
  draw-call/triangle/texture budgets, and (later) WebXR Layers/space warp and
  multiview only if the runtime, adapter, and wgpu path support them.
- Avoid intermediate buffers if relying on FFR (see the FFR note above).

### Input

- Gamepad API is the portable path for wheel/pedals and other controllers on PC
  and Android: <https://developer.mozilla.org/en-US/docs/Web/API/Gamepad_API>.
  In XR, `XRInputSource.gamepad` exposes controller buttons/axes; wheel/pedals
  are not XR input sources and must come through the Gamepad API.
- WebHID can reach force feedback and raw reports, but it is a progressive
  enhancement: secure context + transient activation, Chromium-only on desktop in
  general, and Quest Browser support is **unverified**. Spec:
  <https://hid.spec.whatwg.org/>; Chrome guide:
  <https://developer.chrome.com/docs/capabilities/hid>.
- T1 detects `navigator.getGamepads` and `navigator.hid`; it does not map them.
  The T1 headless desktop run reported both available. Quest must be tested in T3.

## Architecture options

### A. WebGL2 XR baseline (T1)

JS/WebGL2 renders directly into `XRWebGLLayer`; `XRView` matrices drive per-eye
draws. Pros: works by default today; simplest correctness baseline; direct eye
buffer so FFR applies; no wgpu interop. Cons: not the production renderer, so it
validates the session/input/perf envelope but not the wgpu path. **T1 implements
this option.**

### B. WebGPU XR via `XRGPUBinding` (spec ED)

Request `immersive-vr` with the `webgpu` feature, an `xrCompatible` adapter, an
`XRGPUBinding`, and a projection layer of `GPUTexture` subimages. Pros: modern
API, aligns with the wgpu WebGPU backend, supports Layers/space warp and
per-layer foveation. Cons: Editor's Draft; flag-gated on Quest/Chrome; no
reliable default baseline; requires wgpu interop or a separate WebGPU renderer.

### C. wgpu WebGPU-XR integration (upstream)

Use wgpu's WebGPU backend and add the three missing primitives. Pros: keeps the
production scene/materials/renderer; smallest long-term conceptual divergence.
Cons: not upstream; PR #9350 closed; issue #8329 open. Requires a patch or an
upstream change plus a wgpu version bump/rebase.

### D. Patched/vendored wgpu

Fork or vendor wgpu with `xr_compatible`, `as_webgpu`, and external
`GPUTexture` import. Pros: reuses the production renderer and can be prototyped
behind a feature flag. Cons: maintenance burden (pin, rebase, security updates);
the patch is on a hot path; upstream may change the API; the briefing's
`three-rs-wasm` precedent still needs confirmation.

### E. JS/WebGL2 VR path (separate renderer)

Ship a JS/WebGL2 XR presenter as the VR renderer, sharing scene data but not the
wgpu pipeline. Pros: de-risks delivery; works today; can be scoped to XR-only.
Cons: second renderer, duplicate shaders/materials, visual drift, two performance
profiles. This is a product-cost fallback, not a default.

### F. wgpu WebGL2 backend → `XRWebGLLayer` framebuffer

Keep wgpu and its WebGL2 backend, but render into the XR layer framebuffer.
Pros: production renderer + shipped WebXR baseline, if it works. Cons:
uncertain. wgpu's WebGL2 backend targets the canvas default framebuffer; there is
no public surface for an external XR framebuffer. An offscreen → blit path would
defeat FFR and add a copy; CPU readback is unacceptable. **T2b must test this
before it can be chosen.**

### Option matrix

| Option | Works today | Keeps wgpu | 90 Hz plausible | Main risk |
|---|---|---|---|---|
| A. WebGL2 XR lab (T1) | Yes | No | Scene-dependent | Not production renderer |
| B. WebGPU XR (`XRGPUBinding`) | Flag-gated | No (unless C/D) | Yes, if supported | Experimental baseline |
| C. wgpu WebGPU-XR upstream | No | Yes | Yes | Not upstream |
| D. Patched/vendored wgpu | With patch | Yes | Yes | Maintenance |
| E. JS/WebGL2 VR path | Yes | No | Scene-dependent | Renderer fork |
| F. wgpu WebGL2 → XR fb | Unknown | Yes | Unknown | No public seam; FFR loss |

## T1 lab (what was built)

`web/xr-lab/` is a standalone page, pure WebGL2 + WebXR, with no production
imports. It is esbuild-bundled like the other lab pages.

- **Support detection:** `navigator.xr`, `immersive-vr` via
  `isSessionSupported`, secure context, standalone/fullscreen display mode,
  `getDigitalGoodsService` (installed-PWA hint), `navigator.gpu`,
  `'XRGPUBinding' in window`, Gamepad API, WebHID, and the WebGL2 renderer string.
- **Session:** Enter VR requests `immersive-vr` with required `local-floor` and
  optional `bounded-floor`, `hand-tracking`, `layers`, and the three
  fixed-foveation-level features. It calls `gl.makeXRCompatible()`, binds an
  `XRWebGLLayer`, requests a `local-floor` reference space, reads
  `supportedFrameRates`, tries `updateTargetFrameRate(90)`, and listens for
  `frameratechange`.
- **Seated scene:** floor grid at `y = 0`, a simple car massing around the driver
  (chassis, hood, dashboard, seat back, side pods, wheels), a placeholder steering
  wheel ring and column, controller cubes, and controller rays. The driver's head
  is tracked with 6DoF; leaning produces parallax against the static cockpit.
- **Diagnostics:** a flat 2D panel reports per-eye resolution, framebuffer size,
  callback frame time/Hz, head position and yaw/pitch, XR input sources, Gamepad
  API devices, supported/target/nominal frame rates, and fixed foveation. A
  "Probe WebGPU-XR" button reports `navigator.gpu`, `XRGPUBinding`, and whether
  `requestAdapter({ xrCompatible: true })` returns an adapter.
- **Fixed foveation:** a checkbox applies `fixedFoveation = 0.5` (or 0) live.
- **Exit VR:** the `Exit VR` button calls `session.end()`, restores the flat
  preview, and resets the session fields.
- **Flat fallback:** before entering XR, and after exit, the same scene renders
  from a fixed seated camera, so the lab is useful on PC and verifies WebGL2.
- **PWA:** the page links the shared manifest and exposes display-mode/PWA hints.
  It does not register the service worker or auto-enter; those are production
  Drive-page concerns (ADR-0024).

The 2D panel is intentionally flat-page only. It is not visible inside the
headset; use the desktop mirror, exit the session, or Chrome remote debugging.
This follows the product direction: no separate VR UI and no canvas overlay in XR.

## Test plan T1–T4

### T1 — WebGL2 XR baseline (this spike)

**Pass:** on Quest Browser and, where available, desktop Chrome + OpenXR: the page
loads; `immersive-vr` is reported supported on a real device; Enter VR enters a
seated `local-floor` session; both eyes render the cockpit/grid (no black eye, no
double image); head 6DoF parallax works; controller cubes/rays track; the panel
reports eye resolution, frame time, head pose, input sources, and supported rates;
`updateTargetFrameRate(90)` is accepted or the rejection is reported clearly; Exit
VR restores the flat preview. Record frame time and FFR on/off. Do not gate on
90 fps for this tiny scene.

### T2 — wgpu WebGPU-XR interop probe

**T2a (preferred):** patch/vendor wgpu 30.0.1 with `xr_compatible`,
`Device::as_webgpu()`, and `create_texture_from_webgpu()`. Render a minimal
wgpu triangle/cube into an `XRGPUBinding` projection layer on Quest Browser 156
(enable `chrome://flags` → "webxr experiments" and/or `#webxr-incubations`) and
desktop Chrome + OpenXR where available. **Pass:** `XRGPUBinding` is present;
`requestAdapter({xrCompatible:true})` returns an adapter; stereo renders into the
layer's color/depth textures with no validation errors; record per-eye viewport,
formats, frame time, and 72/90 rates.

**T2b (fallback):** determine whether wgpu's WebGL2 backend can bind the
`XRWebGLLayer` framebuffer, or whether a direct external-framebuffer seam exists.
**Pass:** the production renderer draws into the XR eye buffer without CPU
readback or an intermediate copy that defeats FFR. If FFR/copy is lost, treat as
fail for the 90 fps target.

### T3 — Drive integration spike

Integrate an XR presenter into the same Drive page; load the Mazda RX-7 and the
spline track; render per-eye (two-pass first, multiview later only if supported);
use the seated cockpit camera; map wheel/pedals via Gamepad API and XR controllers
via `XRInputSource.gamepad`; measure 72/90 Hz with FFR on/off. **Pass:** same
Drive page, no physics/race fork, stable seated 6DoF, measured frame time and a
go/no-go on 90 Hz for the chosen path. Single-player race must work.

### T4 — PWA and multiplayer compatibility

Install the Drive entry as a PWA (`standalone`, landscape); verify the installed
immersive app auto-enters `requestSession` (gated on `getDigitalGoodsService`),
while a flat tab keeps the Enter VR button; verify the same page joins a
multiplayer room with the existing relay protocol unchanged; verify XR input and
the absence of a separate VR UI. **Pass:** installed PWA enters XR; multiplayer
still works on the same page; no background/push/storage dependency; record
frame time and any Quest-specific limitations.

## Findings

### Research findings

1. **WebGPU-XR is not a safe default.** The binding is an Editor's Draft; the
   proposed WG charter targets 2028 Q4; Quest Browser 156 lists WebGPU-in-WebXR
   but the feature was experimental and flag-gated in recent releases, and Meta
   has not confirmed flag removal for every device/feature.
2. **wgpu has no WebXR path.** The three needed primitives are exactly those in
   the closed PR #9350 (`xr_compatible`, `as_webgpu`, external `GPUTexture`
   import). Upstream issue #8329 remains open. A patch/fork is required for the
   wgpu WebGPU-XR path.
3. **WebGL2 `XRWebGLLayer` is the only default baseline.** It is suitable for a
   first slice and for a fallback, but integrating it with the wgpu renderer is
   itself unproven (option F).
4. **FFR constrains the render graph.** Render directly to the eye buffer, do
   not post-process through an intermediate buffer, and do not switch render
   targets mid-frame if FFR is needed for 90 Hz.
5. **PWA auto-entry is possible but special-cased.** Installed immersive PWAs
   should call `requestSession` after load; gate on `getDigitalGoodsService` so a
   normal tab does not auto-enter. Quest does not support `display: fullscreen`;
   use `standalone`, landscape, HTTPS, and a service worker.
6. **Input is split.** Wheel/pedals come through the Gamepad API, XR controllers
   through `XRInputSource.gamepad`, and force feedback through WebHID only as a
   progressive enhancement. Quest WebHID support is unverified.
7. **Rust XR bindings are unstable.** `web-sys` requires
   `--cfg=web_sys_unstable_apis`; any Rust-side XR work must account for that.

### T1 local findings

- The xr-lab bundle compiles with esbuild (25.4 KB).
- A headless Chromium load via Playwright rendered the flat WebGL2 preview at
  ~60 Hz (16.66 ms) with ANGLE/Vulkan, populated the support panel, and produced
  no page errors. The only 404 was the icon in a temporary harness that did not
  copy `web/icons/`; the deployed tree has it.
- Headless Chromium reported `navigator.xr` present but `immersive-vr` not
  supported (no XR runtime attached), `navigator.gpu` present, `XRGPUBinding`
  absent, and `requestAdapter({ xrCompatible: true })` → `null`. This is exactly
  the "no reliable default WebGPU-XR baseline" expected in a non-XR environment.
- Gamepad API and WebHID were present on desktop Chromium. Quest behavior is T3.

### T1 hardware results (partial, 2026-11-29)

- **Desktop flat preview: pass** after the shader precision fix (`d3b0136`).
  No program-link error; the preview renders.
- **Samsung S25, Android Chrome immersive: enters VR, stable/smooth, but 3DoF.**
  Rotational tracking only; no positional tracking from this phone/viewer. The
  WebGL2 XR baseline, stereo session, recenter, and input detection are
  validated. Seated **6DoF is not available on this device**; it must be
  validated on PC/Quest-class hardware.
- **PC VR: pending.**
- **Wheel/pedals: pending.**
- **Installed PWA auto-entry: pending.**
- The 3DoF result is a device/runtime limitation, not a T1 failure. T1 remains
  open for the PC VR, wheel/pedals, PWA, and frame-time measurements.

## Risks

- **wgpu interop is the critical unknown.** If neither WebGPU-XR nor wgpu-WebGL2-
  XR can present the existing renderer, the first slice needs a scoped JS/WebGL2
  presenter (option E) or must pause.
- **Flag-gated WebGPU-XR.** A user-facing build cannot depend on `chrome://flags`
  or experimental Quest features. WebGPU-XR can be a measured enhancement, not the
  only path.
- **Performance.** Two-eye 90 Hz is 11.1 ms; the flat 60 fps budget does not
  transfer. FFR and direct-to-eye rendering are required. Per-eye resolution,
  draw calls, triangles, and texture bandwidth must be measured on the Mazda +
  spline track, not on the toy lab.
- **Renderer fork.** A JS/WebGL2 production presenter duplicates shaders/materials
  and risks visual drift from the wgpu renderer.
- **Input uncertainty.** Wheel/pedals over Gamepad on Quest Browser, force
  feedback over WebHID, and controller mapping all need hardware tests.
- **PWA/platform differences.** User activation, manifest/app mode, Store
  packaging, and landscape orientation differ between desktop Chrome and Quest.
  Background execution/push/storage must not be required.
- **No VR UI.** A cockpit/wheel will be needed soon. The DOM HUD cannot be reused
  in XR; the 3D cockpit/telemetry work is not sized here.
- **Multiview.** Do not assume it. Start two-pass per-eye; use multiview only if
  the runtime, adapter, and wgpu path support it.
- **Fragmentation.** Quest (OpenXR), desktop Chrome (OpenXR), and Vision Pro
  (Safari) differ; the study targets PC + Quest first.

## Go/no-go

| Decision | Status | Rationale |
|---|---|---|
| WebGL2 XR baseline (T1) | **GO** | Implemented, no flags; S25 3DoF; 6DoF pending PC/Quest |
| WebGPU-XR as a production path today | **NO-GO** | Product requires no flags; Editor's Draft; flag-gated |
| wgpu WebGPU-XR | **RESEARCH ONLY** | T2 probe works headlessly; not shippable while flag-gated |
| wgpu WebGL2 → XR framebuffer | **NO-GO** | T2 Test A: private framebuffer/blit; no public no-copy seam |
| Separate WebGL2 XR presenter | **GO — NEXT (T3)** | Only no-flags path; rendering-backend epic |
| Separate VR UI/page | **NO-GO** | Product direction: same Drive page, no separate UI |
| Single-player first, multiplayer-compatible | **GO** | Keep existing net/race paths; no XR-only net path |
| 90 fps WebGPU | **DEFERRED** | Wait for unflagged WebXR/WebGPU; near-term target is stable WebGL2 XR |

Overall: T1 is the no-flags WebGL2 baseline. T2 proved WebGPU-XR is flag-gated;
the product no-flags constraint rejects it. The next step is **T3**: a scoped
WebGL2 XR presenter for the real Mazda + spline track, behind the same Drive page.

## Interfaces tested

- WebXR: `navigator.xr`, `XRSystem.isSessionSupported`, `requestSession`,
  `XRSession` (`end`, `requestAnimationFrame`, `requestReferenceSpace`,
  `updateRenderState`, `inputSources`, `supportedFrameRates`, `frameRate`,
  `updateTargetFrameRate`, `frameratechange`), `XRFrame.getViewerPose`,
  `getPose`, `XRViewerPose.views`, `XRView.projectionMatrix`,
  `XRView.transform`, `XRWebGLLayer` (`framebuffer`,
  `framebufferWidth/Height`, `getViewport`, `fixedFoveation`),
  `XRInputSource` (`handedness`, `targetRayMode`, `profiles`, `gripSpace`,
  `targetRaySpace`, `gamepad`).
- WebGL2: context creation with `xrCompatible`, `makeXRCompatible`, framebuffer
  binding, per-view viewport, VAOs, depth/cull state.
- Capability detection: `navigator.gpu`, `requestAdapter({ xrCompatible: true })`,
  `'XRGPUBinding' in window`, Gamepad API, WebHID, display-mode,
  `getDigitalGoodsService`.
- No SAB/ABI, asset schema, race state, car tuning, or net protocol change.

## Proposed changes

- Branch: `spike/vr-study`
- Commits:
  - `d4fa7e6` — `spike(vr-study): add WebGL2 WebXR T1 lab`
  - `9a334e4` — `spike(vr-study): add VR feasibility report and ADR drafts`
  - this commit — XR frame-timing fix and report refresh
- Files:
  - `web/xr-lab/index.html` — flat page, panel, Enter/Exit/Probe controls.
  - `web/xr-lab/main.ts` — WebGL2 + WebXR lab; generated `main.js` is ignored.
  - `web/.gitignore` — ignores `xr-lab/main.js`.
  - `docs/spikes/vr-study.md` — this report.
  - `docs/adr/0023-vr-webxr-rendering-path.md` — Proposed ADR (rendering path).
  - `docs/adr/0024-vr-pwa-and-drive-integration.md` — Proposed ADR (PWA/Drive).
- Summary: a tryable WebGL2/WebXR seated-cockpit lab with support detection,
  frame-rate/foveation controls, controller/head-pose diagnostics, and a
  WebGPU-XR capability probe.

### Architect integration

The spike role and sandbox forbid editing `web/scripts/**` and `docs/adr/**`.
The architect applied these two build entries and moved the ADR drafts into
`docs/adr/` before deploying the dev preview.

`web/scripts/build-viewer.sh`, after the wheel-lab esbuild line (line ~68):

```diff
 npx esbuild web/wheel-lab/main.ts --bundle --format=esm --outfile=web/wheel-lab/main.js --external:../pkg/*
+npx esbuild web/xr-lab/main.ts --bundle --format=esm --outfile=web/xr-lab/main.js --external:../pkg/*
 npx esbuild web/audio-tune/main.ts --bundle --format=esm --outfile=web/audio-tune/main.js
```

`web/scripts/build-pages.sh`, the page loop (line ~37):

```diff
-for viewer in drive garage track-viewer track-editor track-import style-spike debug-viewer multiplayer wheel-lab audio-tune; do
+for viewer in drive garage track-viewer track-editor track-import style-spike debug-viewer multiplayer wheel-lab audio-tune xr-lab; do
```

Optional launcher entry (root `index.html`, under Tools):

```diff
+          <a class="tool-card" href="./web/xr-lab/">
+            <strong>XR Lab (T1)</strong>
+            <span>WebGL2 + WebXR seated-cockpit feasibility probe.</span>
+          </a>
```

### ADRs (Proposed)

`docs/adr/**` is architect-owned and denied to the spike. The architect moved the
drafts into the ADR directory and indexed them:

- `docs/adr/0023-vr-webxr-rendering-path.md` — Proposed.
- `docs/adr/0024-vr-pwa-and-drive-integration.md` — Proposed.

## Verification

| Command | Passed | Notes |
|---|---|---|
| `./web/node_modules/.bin/esbuild web/xr-lab/main.ts --bundle --format=esm --outfile=web/xr-lab/main.js --external:../pkg/*` | Yes | 25.4 KB; matches the proposed build entry |
| Headless Chromium load via Playwright (flat preview, panel, probe) | Yes | ~60 Hz preview, WebGL2 ANGLE/Vulkan; final run had no page errors (an earlier temp-harness run 404'd the icon) |
| `git diff --cached --check` (lab code) | Yes | No whitespace errors |
| `git diff --check` (docs) | Yes | No whitespace errors |
| `git diff --check origin/dev...HEAD` | Yes | No whitespace errors across the spike diff |
| `npm --prefix web test` | Yes | 136/136 unit tests pass; the lab is additive |
| `npm --prefix web run build:viewer` | Not run | Needs the architect build entry and a full Rust/wasm build; the architect runs the full gate |

T1 is a manual hardware test on Quest/PC; the headless run only proves the flat
WebGL2 path and capability panel. 90 Hz is not meaningful for the toy scene.

## Recommendation

**test T1; pivot to T3.**

T1 is the no-flags WebGL2 XR baseline and is safe to test externally. T2 proved
WebGPU-XR is flag-gated and wgpu's WebGL2 backend cannot target the XR
framebuffer. The product owner rejects flag-dependent VR, so WebGPU-XR is
research only for now.

Proceed to **T3**: a scoped WebGL2 XR presenter for the real Mazda + spline
track, behind the same Drive page, with shared physics/race/net/scene data and no
separate UI. Do not promote the T1 lab into production; it is the baseline proof.

## Debt

- New debt introduced by the spike: none in production paths. The lab is
  standalone and its generated bundle is ignored.
- Deliberate spike debt: duplicated toy geometry/shaders in the lab; the panel is
  a debug tool, not product UI; no PWA service-worker registration in the lab.
- If the project forks wgpu for T2, record the pin, patch, and rebase plan in
  `docs/tech-debt.md` before promotion.

## Open questions

1. Does wgpu 30.0.1 + a three-method interop patch render stereo on Quest Browser
   156 with the WebGPU-XR flag, and on desktop Chrome + OpenXR?
2. Can wgpu's WebGL2 backend target `XRWebGLLayer.framebuffer` without a copy? If
   not, is a scoped JS/WebGL2 presenter acceptable for the first slice?
3. What is the actual two-eye frame time for the Mazda + spline track on Quest 3
   (or the target device) at 72/90 Hz with FFR on/off?
4. Does Quest Browser expose wheel/pedals through the Gamepad API, and is WebHID
   force feedback available? If not, what is the fallback?
5. Does the installed immersive PWA auto-enter reliably via
   `getDigitalGoodsService` + `requestSession` on Quest, and how does it behave
   when the session is denied?
6. Should the Drive entry get its own manifest (`start_url` = Drive, landscape)
   or should the shared manifest be changed? Changing the shared manifest affects
   every page.
7. When is the 3D steering wheel/cockpit needed, and how much cockpit geometry
   fits the per-eye budget?
8. Is multiview available and worth it on the chosen path, or is two-pass per-eye
   the only supported option?

### Corrections to external analyses

- Do not use `XRWebGLLayer.getFramebufferResolution()`; it is not specified. Read
  `baseLayer.framebufferWidth`/`framebufferHeight` and per-view
  `getViewport(view)` (as T1 does).
- Treat WebHID as force-feedback enhancement only (Chromium-desktop-oriented,
  Quest unverified), not the primary wheel/pedal path. Gamepad API remains the
  portable path (`adr/0024` decision 3).

## Product-requirement traceability

| Requirement | Addressed by |
|---|---|
| Same Drive page, no separate VR page | ADR-0024 decision 1; T3 integrates into `web/drive/` |
| No separate VR UI | ADR-0024 decision 2; T1 panel is debug-only; cockpit/telemetry becomes 3D later |
| Single-player first, multiplayer-compatible | ADR-0024 decision 5; XR presenter consumes the same race/net state; T4 verifies |
| PWA initially, production only if successful | ADR-0024 decision 4; T1 detects PWA/standalone; T4 verifies install + auto-enter |
| 90 fps WebGPU target, WebGL2 fallback | ADR-0023; T2 measures wgpu WebGPU-XR; T3 measures 72/90 with FFR |
| Seated 6DoF | T1 lab uses `local-floor`; the S25/viewer is 3DoF; 6DoF must be validated on PC/Quest-class hardware |
| Wheel/pedals + other inputs | ADR-0024 decision 3; T1 detects Gamepad/WebHID; T3 maps them |
| Mazda + spline track first | T3 uses the existing Mazda and spline fixture; T1 is a toy scene only |

## T2 wgpu probe plan (next)

1. Branch `spike/vr-wgpu-probe` from `dev`; pin wgpu 30.0.1.
2. Apply the three-method interop patch locally (mirroring wgpu PR #9350):
   - `RequestAdapterOptions::xr_compatible` → `requestAdapter({ xrCompatible: true })`;
   - `Device::as_webgpu()` → the JS `GPUDevice` for `new XRGPUBinding(session, device)`;
   - `Device::create_texture_from_webgpu()` → wrap the XR subimage
     `GPUTexture` (color + depth) as wgpu render targets.
3. Minimal page: wgpu triangle/cube + grid; request `immersive-vr` with
   `requiredFeatures: ['webgpu', 'local-floor']`; create the binding and a
   projection layer (`getPreferredColorFormat()`, `depth24plus`); per view
   `getViewSubImage`, set the viewport, render, submit.
4. Run on Quest Browser 156 with `chrome://flags` → "webxr experiments" and
   `#webxr-incubations`; run on desktop Chrome + OpenXR if available.
5. Instrument: `XRGPUBinding` presence, adapter non-null, preferred format,
   per-eye viewport, validation errors, frame time, 72/90 rates, FFR.
6. T2b: inspect whether wgpu exposes the WebGL2 context/device or an external
   framebuffer seam. If not, prototype an offscreen → XR blit only to prove or
   disprove FFR/copy cost; CPU readback is out.
7. Exit: pass → update ADR-0023 to prefer wgpu WebGPU-XR with the patch and a
   rebase plan; fail → choose option E (scoped JS/WebGL2 presenter) or pause and
   report the cost to the product owner.

T2 result: the wgpu WebGL2 → XR path is a no-go (no public no-copy seam); the
wgpu WebGPU-XR path is technically promising but flag-gated. It is now research
only because the product requires a no-flags solution.

## T3 no-flags WebGL2 XR presenter (next)

1. Branch `spike/vr-webgl2-presenter` from `spike/vr-study` (after T1 hardware
   sign-off) or from `dev`.
2. Start from the T1 WebGL2 XR loop. Add the real Mazda + spline geometry and the
   existing scene/material data; do not build a parallel gameplay stack.
3. Put the presenter behind the same Drive-page seam: shared physics client,
   race director, net client, car/track state, and UI. No separate page or UI.
4. Render per eye directly into `XRWebGLLayer`; use `fixedFoveation`, measure
   72/90, and keep MSAA off where it blocks FFR.
5. Reuse the T1 input baseline: Gamepad for wheel/pedals, `XRInputSource` for
   controllers, WebHID only as a progressive enhancement.
6. Measure the real Mazda + spline per-eye frame time and visual parity against
   the flat wgpu renderer. Treat this as a rendering-backend epic, not a small
   fallback.
7. Exit: if the presenter meets the frame/quality bar, record it in ADR-0023 and
   plan the Drive integration. If not, report the cost and pause VR.

## Try it: dev preview

After the architect applies the build patch, pushes `spike/vr-study`, and
triggers the dev preview (`gh workflow run pages.yml -R joegaffey/lapster-dev -f
ref=spike/vr-study`), the page is:

**https://joegaffey.com/lapster-dev/web/xr-lab/**

The root preview is <https://joegaffey.com/lapster-dev/>; the optional launcher
tile is listed above.

### On Quest

1. Open the URL in Quest Browser over HTTPS. (If you want to test PWA detection,
   install the site to the library first; the page reports standalone/PWA and the
   `getDigitalGoodsService` hint.)
2. Check the Support panel: `navigator.xr`, `immersive-vr`, secure context,
   WebGPU, `XRGPUBinding`, Gamepad, WebHID.
3. Click **Enter VR**. You should be seated on `local-floor`: floor grid below, a
   simple car massing around you, dashboard ahead, placeholder wheel ring.
4. Move your head left/right/forward and lean — the cockpit/grid should show
   correct 6DoF parallax; controllers should appear as cubes with rays.
5. Confirm both eyes render (no black eye, no obvious double image).
6. Press **Exit VR** (or the system exit) — the flat preview returns.
7. In the flat panel, record supported rates, whether 90 was accepted, eye
   resolution, callback frame time, and input sources.
8. Toggle **Apply fixed foveation 0.5** off/on if you can compare.

Expect WebGPU/`XRGPUBinding` to be absent or flag-gated on a default Quest
Browser. That is a finding, not a failure of T1.

### On PC

1. Open the URL in Chromium. The flat preview should render the cockpit/grid at
   display refresh with no console errors.
2. Inspect the Support panel and **Probe WebGPU-XR**: `navigator.gpu`,
   `XRGPUBinding`, and whether `requestAdapter({ xrCompatible: true })` returns
   an adapter.
3. If a PC VR runtime (OpenXR) and headset are connected, **Enter VR** should
   work through the same page.
4. Use the panel for eye resolution/frame time/head pose/input; the panel is not
   visible in-headset.

## Sign-off

Spike sign-off (architect to complete)

- Spike: `spike/vr-study`
- Interfaces tested: WebXR Device API + `XRWebGLLayer` (WebGL2 baseline),
  `supportedFrameRates`/`updateTargetFrameRate`/`fixedFoveation`, Gamepad/WebHID
  detection, WebGPU/`XRGPUBinding` capability detection.
- Decision: T1 `test`; T2 research only (flag-gated); T3 WebGL2 XR presenter next
- Verification: esbuild + headless flat-preview run + `git diff --check`; full
  Rust/wasm gate and hardware T1 pending architect sign-off.
- Architect:
