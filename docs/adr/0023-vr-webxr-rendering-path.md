# 0023. VR WebXR rendering path

- Status: Accepted
- Date: 2026-11-28
- Accepted: 2026-12-01
- Verified: 2026-12-04 (S25 Android Chrome and desktop WMR/PCVR; Quest-class
  FFR/target-rate/memory deferred under TD-0029)
- Released: 2026-12-04 (`9e57c0b`, PR #94)
- Deciders: architect, product owner (technical)
- Related: `docs/spikes/vr-study.md`, `docs/spikes/vr-wgpu-webgl2-xr.md`,
  `docs/spikes/vr-t3c.md`, `docs/spikes/vr-t3e.md`,
  `docs/adr/0024-vr-pwa-and-drive-integration.md`,
  `docs/adr/0026-pin-patched-wgpu-hal.md`, `web/drive/`, `docs/art-style.md` §10

## Context

The product owner wants a first VR slice: a seated cockpit hotlap/race on the
existing Mazda RX-7 and spline track, on PC and Quest-class Android via WebXR,
with 6DoF head tracking, wheel/pedals plus other supported inputs, and a 90 fps
target on WebGPU (WebGL2 fallback acceptable). The same Drive page must serve
single-player and multiplayer; there is no separate VR UI.

Lapster renders with Rust/wgpu 30.0.1 (`sim-render`), using the WebGPU backend
where available and WebGL2 as the fallback. The flat Drive page consumes the
wasm `DriveViewer`. Physics runs in a worker with a SAB snapshot, so VR latency
work does not require a physics rewrite.

The product owner requires a **no-flags** VR solution. WebGPU-XR is defined by
the Immersive Web WebXR/WebGPU Binding Editor's Draft, and is still flag-gated
or experimental on the target browsers. It is therefore not a production
baseline. WebGL2 + `XRWebGLLayer` works by default, but wgpu's `Surface` path
owns a private framebuffer and blits to the canvas; it cannot present directly
to the XR layer.

T2 confirmed the `Surface` no-go. T3a then found a narrower seam: wgpu-hal 30.0.1
already has `TextureInner::ExternalFramebuffer` and binds it directly in the
GLES render pass, but no public constructor. A small `#[cfg(webgl)]` constructor
(`texture_from_raw_framebuffer`) plus the existing `Device::as_hal` and
`create_texture_from_hal` paths lets the production renderer draw into
`XRWebGLLayer.framebuffer` with no CPU readback or intermediate copy. T3c/T3d
rendered the production car/track scene per eye, and T3e collapsed flat and XR
into one `DriveViewer` with a presentation seam. A desktop WMR smoke test
(Chrome 158, Samsung Odyssey via Oasis, Windows 11) confirmed 6DoF and stereo
with no errors. The release smoke also passed on Samsung S25 Android Chrome
(3DoF, smooth) and held ~90 fps on the PCVR path. Quest-class FFR on/off,
explicit target-rate, and GPU memory remain deferred under TD-0029.

## Decision

1. **Keep one Rust/wgpu renderer.** Do not fork gameplay or introduce a second
   long-term production renderer. The Drive page owns both the flat surface
   renderer and the external XR renderer through `RendererSet`; exactly one
   presentation is active at a time.
2. **Use the no-flags WebGL2 XR path.** Render per eye directly into
   `XRWebGLLayer.framebuffer` through the wgpu-hal external-framebuffer
   constructor. Start two-pass per-eye; do not assume multiview.
3. **Pin the wgpu-hal constructor.** The constructor is not upstream. Pin the
   `joegaffey/wgpu` fork at a v30.0.1-based revision and record the pin, rebase
   plan, and sibling-crate patches in ADR-0026 and `docs/tech-debt.md`.
4. **Keep presentation behind a seam.** The same Drive page selects flat WebGPU,
   flat WebGL2, or external XR without forking physics, race, or net code. The
   page must restore the pre-VR camera and visibility state on exit or failure.
5. **Do not use WebGPU-XR in production while it requires flags.** Keep the T2
   probe and upstream `xr_compatible` work as research. Revisit when the binding
   ships unflagged and wgpu exposes the adapter flag upstream.
6. **Do not claim 90 fps until measured.** Two-eye rendering has a hard budget
   (11.1 ms at 90 Hz, 13.9 ms at 72 Hz). Preserve direct-to-eye rendering and
   fixed foveation; measure the real Mazda + spline scene on the target devices.

## Consequences

### Positive

- The VR path works without browser flags on supported WebXR devices.
- Physics, race director, net protocol, asset packs, and art style stay shared.
- Rendering directly into the eye buffer preserves fixed foveation and avoids
  the intermediate-copy penalty.
- The same Drive page serves flat and XR; no separate VR product route.
- The decision is reversible: when WebGPU-XR is unflagged, the presenter seam
  can switch to the wgpu WebGPU-XR path.

### Negative / risks

- A pinned patched `wgpu-hal` is a maintenance and supply-chain burden.
- The dual viewer builds a second scene/eager external renderer, roughly
  doubling boot time and GPU memory before VR is entered.
- `Scene` is not `Clone`; the dual path depends on two deterministic,
  index-identical builds.
- `RendererSet` fans out an explicit method list; a new mutating renderer method
  can silently miss the external backend.
- WebGL2 XR performance is not the WebGPU target; PCVR held ~90 fps and the S25
  mobile path is smooth, but Quest-class FFR, target-rate behaviour, and GPU
  memory remain unmeasured.
- Multiview is not assumed; the runtime, adapter, and wgpu path must prove it.

## Alternatives considered

- **Commit to WebGPU-XR now.** Rejected: flag-gated, Editor's Draft, no reliable
  default baseline, and requires an upstream adapter flag.
- **Use the existing wgpu WebGL2 `Surface` for XR.** Rejected by T2: private
  framebuffer, blit to the canvas, no public no-copy seam.
- **Separate JS/WebGL2 production renderer.** Rejected as the default: duplicates
  shaders/materials and risks visual drift. It remains a product-cost fallback.
- **Native/OpenXR app.** Out of scope for the PWA-first study.

## Follow-up

- Quest-class FFR on/off, explicit 72/90 target-rate, depth-format, and GPU
  memory measurement remains a deferred follow-up (TD-0029); PCVR 6DoF/stereo
  and the S25 mobile path are verified for this release.
- Upstream the wgpu-hal external-framebuffer constructor or keep the pinned fork
  rebased on wgpu releases.
- Consider lazy external-renderer construction to remove the pre-VR memory and
  boot cost.
- Add per-backend fan-out coverage and a scene index-parity check.
- Keep `web/xr-lab` as a dev-only diagnostic and `web/wgpu-gl-xr-probe` as a
  source-only manual research rig; neither is part of the production Pages build.
- Revisit WebGPU-XR when the binding ships unflagged and `xr_compatible` is
  upstream.
