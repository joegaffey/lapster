# 0023. VR WebXR rendering path

- Status: Proposed
- Date: 2026-11-28
- Deciders: architect, product owner (technical)
- Related: `docs/spikes/vr-study.md`, `docs/adr/0024-vr-pwa-and-drive-integration.md`,
  `web/xr-lab/`, `docs/art-style.md` §10, ADR-0009 (spike subagent)

## Context

The product owner wants a first VR slice: a seated cockpit hotlap/race on the
existing Mazda RX-7 and spline track, on PC and Quest-class Android via WebXR,
with 6DoF head tracking, wheel/pedals plus other supported inputs, and a 90 fps
target on WebGPU (WebGL2 fallback acceptable). The same Drive page must serve
single-player and multiplayer; there is no separate VR UI.

Lapster already renders with Rust/wgpu 30.0.1 (`sim-render`), using the WebGPU
backend where available and WebGL2 as the fallback. The flat Drive page consumes
the wasm `DriveViewer`. Physics runs in a worker with a SAB snapshot, so VR
latency work does not require a physics rewrite.

The critical unknown is presentation, not scene content:

- WebGL2 + `XRWebGLLayer` is the shipped WebXR baseline. It is the only path that
  works by default today on Quest Browser and desktop Chromium + OpenXR.
- WebGPU + WebXR is defined by the Immersive Web **WebXR/WebGPU Binding** Editor's
  Draft (`XRGPUBinding`, `xrCompatible` adapter, WebGPU-compatible session,
  per-view `GPUTexture` subimages). It is not a final standard; the proposed W3C
  Immersive Web WG charter lists expected completion in 2028 Q4.
- Quest Browser 156 (2026-11-13) lists "Support for WebGPU in WebXR", but earlier
  releases exposed it experimentally (146.0), and 152.1's composition layers were
  behind `chrome://flags` → "webxr experiments". Meta has not said the flag is
  gone; there is no reliable default WebGPU-XR baseline.
- wgpu has no public WebXR path: `RequestAdapterOptions` does not surface
  `xrCompatible`, `Device` does not expose the underlying JS `GPUDevice` needed by
  `new XRGPUBinding(session, device)`, and wgpu cannot wrap the XR compositor's
  external `GPUTexture`s as render targets. wgpu issue #8329 asks for exactly this
  and remains open. PR #9350 attempted `xr_compatible`, `Device::as_webgpu()`, and
  `create_texture_from_webgpu()` but was closed unmerged for contribution-policy
  reasons, not because the approach was rejected.

The T1 lab (`web/xr-lab/`, this spike) proves the WebGL2 XR baseline separately
from the production renderer. It does not establish that wgpu can present to XR.

## Product constraint (2026-11-29)

The product owner does not accept a VR solution that requires users to enable
browser flags. WebGPU-XR is therefore **not a production dependency**. It remains
research only until the WebXR/WebGPU binding ships unflagged on the target
browsers.

WebGL2 + `XRWebGLLayer` is the only no-flags baseline. T1 confirms it runs on the
S25 (3DoF) and the flat preview; 6DoF is still to be validated on PC/Quest-class
hardware.

T2 results that constrain this decision:

- **wgpu WebGL2 → `XRWebGLLayer`: no-go.** The wgpu WebGL2 HAL surface owns a
  private renderbuffer/framebuffer and presents by blitting to the canvas default
  framebuffer. There is no public no-copy seam to the XR layer framebuffer.
- **wgpu WebGPU → `XRGPUBinding`: technically promising, not shippable.**
  wgpu 30.0.1 already has `Device::as_webgpu()` and
  `create_texture_from_webgpu_handle()`; only `RequestAdapterOptions::xr_compatible`
  is missing. A shim/probe renders per-eye headlessly, but WebXR/WebGPU itself is
  Editor's Draft and flag-gated in Chrome and Quest Browser.

## Decision

Proposed:

1. **Do not use WebGPU-XR in production while it requires flags.** Keep the T2
   probe as research and revisit when the binding ships unflagged.
2. **Adopt WebGL2 + `XRWebGLLayer` as the near-term no-flags VR path.**
3. **Do not rely on the existing wgpu WebGL2 backend for XR.** T2 proves it
   cannot target the XR framebuffer without a copy or a fork. The implementation
   choice is:
   - **Preferred:** a separate, scoped WebGL2 XR presenter behind the same Drive
     page, sharing physics, race, net, scene data, and asset packs. Treat it as a
     rendering-backend epic, not a small fallback.
   - **Conditional:** a wgpu WebGL2 HAL patch/fork only if a supported no-copy
     framebuffer seam can be added. Record the pin, patch, and rebase plan in
     `docs/tech-debt.md` before promotion.
4. Put presentation behind a seam so the same Drive page selects flat WebGPU,
   flat WebGL2, or WebGL2 XR without forking gameplay or UI.
5. **Defer the 90 fps WebGPU target** until WebGPU-XR is unflagged and the wgpu
   interop patch is upstream or pinned. Near-term target is a stable WebGL2 XR
   frame rate (72/90 where the device supports it).

## Consequences

### Positive

- The VR path works without browser flags on supported WebXR devices.
- Physics, race director, net protocol, asset packs, and art style stay shared.
- WebGL2 XR can render directly into the eye buffer, preserving fixed foveation.
- The decision is reversible: when WebGPU-XR is unflagged, the presenter seam can
  switch to the wgpu WebGPU-XR path.

### Negative / risks

- A separate WebGL2 presenter duplicates shaders/materials and risks visual drift.
- A wgpu WebGL2 HAL patch/fork is a maintenance burden.
- WebGL2 XR performance is not the 90 fps WebGPU target; measure 72/90 on the
  Mazda + spline track.
- Two-eye rendering has a hard budget (11.1 ms at 90 Hz, 13.9 ms at 72 Hz); the
  flat 60 fps budget does not transfer.
- Multiview is not assumed; start two-pass per-eye.
- WebGPU-XR remains an Editor's Draft with no default browser.

## Alternatives considered

- **Commit to WebGPU-XR now.** Rejected: flag-gated; no default baseline; the
  product owner requires no flags.
- **Use the existing wgpu WebGL2 fallback for XR.** Rejected by T2: no public
  no-copy seam; a copy/readback would defeat FFR and the frame budget.
- **Patch wgpu WebGL2 HAL as the only path.** Conditional: only if a supported
  seam is possible; otherwise the separate presenter is the path.
- **Native/OpenXR app.** Out of scope for the PWA-first study.

## Follow-up

- T3: build the no-flags WebGL2 XR presenter for the Mazda + spline track, behind
  the same Drive page; measure 72/90 and fixed foveation.
- Record the WebGL2 presenter as a rendering-backend epic in the plan/debt.
- Keep the T2 probe as the future WebGPU-XR research artifact.
- Revisit WebGPU-XR when the binding ships unflagged and wgpu exposes
  `xr_compatible` upstream or a pinned patch is acceptable.
- Update this ADR to Accepted/Rejected/Superseded through the strict workflow.
