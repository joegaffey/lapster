# 0023. VR WebXR rendering path

- Status: Proposed
- Date: 2026-11-28
- Deciders: architect, product owner (technical)
- Related: `docs/spikes/vr-study.md`, ADR draft `docs/spikes/vr-study-adr-0024.md`,
  `web/xr-lab/`, `docs/art-style.md` §10, ADR-0009 (spike subagent)
- Intended path: `docs/adr/0023-vr-webxr-rendering-path.md`

> Draft stored under `docs/spikes/` because `docs/adr/` is architect-owned in this
> repository's permission model. The architect moves this file to the intended path,
> updates `docs/adr/README.md`, and accepts/rejects it.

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

## Decision

Proposed:

1. Do not fork Lapster into a second production renderer. Keep the Rust/wgpu
   scene, materials, and gameplay as the single source of truth.
2. Adopt WebGL2 + `XRWebGLLayer` as the feasibility baseline and the default
   fallback for the first VR slice.
3. Gate the production rendering path on the T2 wgpu probe:
   - **Preferred:** wgpu WebGPU backend + `XRGPUBinding`, via a small, documented
     wgpu interop patch (pass `xrCompatible`, expose the `GPUDevice`, import the XR
     layer's color/depth `GPUTexture`s). Promote only if T2 renders stereo on Quest
     Browser 156 and desktop Chrome without validation errors.
   - **Fallback A:** wgpu WebGL2 backend rendering directly into the
     `XRWebGLLayer` framebuffer. This is only viable if wgpu exposes a supported
     seam; it must not require CPU readback or an intermediate copy.
   - **Fallback B:** a thin, explicitly-scoped JS/WebGL2 XR presenter for the first
     slice, sharing scene data and the same Drive page. This is a product-cost
     fallback, not a second long-term engine.
4. Put presentation behind a seam so the same Drive page selects flat WebGPU, flat
   WebGL2, or XR without forking physics, race, or net code.
5. Do not make "wait for upstream wgpu" a blocking dependency; track it.

## Consequences

### Positive

- The first slice can be validated on current Quest hardware without waiting for a
  WebGPU-XR standard.
- Physics, race director, net protocol, asset packs, and art style stay shared.
- Rendering directly into the eye buffer preserves fixed foveation and avoids the
  intermediate-buffer penalty that defeats FFR.
- The decision is reversible: the T2 probe can promote the preferred path or force
  the fallback without rewriting gameplay.

### Negative / risks

- WebGL2 XR integration with the wgpu renderer is not proven; wgpu's WebGL2
  backend targets the canvas default framebuffer, not an external XR framebuffer.
- A JS/WebGL2 presenter would duplicate shaders/materials and risk visual drift.
- A patched wgpu is a maintenance burden (pin, rebase, upstream churn).
- WebGPU-XR remains flag-gated/experimental on Quest and desktop Chrome.
- Two-eye rendering has a hard frame budget (11.1 ms at 90 Hz, 13.9 ms at 72 Hz);
  the flat 60 fps budget does not transfer.
- Multiview is not assumed; the runtime, adapter, and wgpu path must prove it.

## Alternatives considered

- **Commit to WebGPU-XR now.** Rejected: no default baseline, no wgpu path, and the
  spec is an Editor's Draft.
- **Patch wgpu as the only path.** Rejected until T2 shows the patch is small,
  stable, and performant.
- **Separate JS/WebGL2 production renderer.** Rejected as the default because it
  forks the renderer; retained only as a scoped fallback.
- **Native/OpenXR app.** Out of scope for the PWA-first exploratory study.

## Follow-up

- Run T2 (wgpu WebGPU-XR interop) and T2b (wgpu WebGL2 → XR framebuffer
  feasibility); record results in this ADR and `docs/spikes/vr-study.md`.
- If a wgpu fork is required, record it in `docs/tech-debt.md` with the pin and
  rebase plan before promotion.
- Measure per-eye budgets on the Mazda + spline track before promising 90 Hz.
- Revisit multiview only after a working two-pass per-eye path is measured.
- Update this ADR to Accepted/Rejected/Superseded through the strict workflow.
