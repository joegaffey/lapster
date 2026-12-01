# 0026. Pin a patched wgpu-hal for WebXR external framebuffers

- Status: Accepted
- Date: 2026-12-01
- Deciders: architect, product owner (technical)
- Related: ADR-0023, `docs/spikes/vr-wgpu-webgl2-xr.md`,
  `docs/tech-debt.md`, `Cargo.toml`, `web/wgpu-gl-xr-probe/Cargo.toml`

## Context

ADR-0023 chooses the no-flags WebGL2 XR path: render per eye directly into
`XRWebGLLayer.framebuffer` through wgpu-hal's existing external-framebuffer
render target.

wgpu-hal 30.0.1 already contains `TextureInner::ExternalFramebuffer`, binds it
directly in the GLES render pass, and has the public `Device::as_hal` /
`create_texture_from_hal` paths. The only missing piece is a public constructor
for an externally-owned `WebGLFramebuffer`. The T3a spike patch adds
`texture_from_raw_framebuffer` and skips binding a depth/stencil view when the
target is an opaque XR framebuffer.

A local generated vendor tree was used during the spike, but it was gitignored
and had to be materialised by a script before any cargo command. That is not
acceptable for a clean checkout or CI. Patching only `wgpu-hal` from the full
wgpu git workspace also pulled sibling path dependencies (`naga`, `naga-types`,
`wgpu-types`, `wgpu-naga-bridge`) from git, producing two incompatible type
sets against crates.io `wgpu-core`.

## Decision

1. Pin `joegaffey/wgpu` at
   `f88df0398388e59fcdc00d6e3956450d7a2a6932`, a branch based on wgpu tag
   `v30.0.1`, in the root and probe `[patch.crates-io]` sections.
2. Patch `wgpu-hal` and its sibling workspace crates (`naga`, `naga-types`,
   `wgpu-types`, `wgpu-naga-bridge`) to the same revision so the build has one
   consistent type set. `wgpu` and `wgpu-core` remain the crates.io releases.
3. Do not require a generated vendor tree or `prepare-wgpu-hal.sh` in the normal
   build. The committed patch file and `prepare-wgpu-hal.sh` remain a manual
   fallback if the fork is unavailable.
4. Treat the pin as temporary. Upstream the constructor when practical, then
   remove the fork and the sibling patches.

## Consequences

### Positive

- Clean checkouts and CI resolve the patched crate directly from the pinned
  revision; no untracked vendor step.
- The XR renderer stays on the production wgpu/wgpu-hal stack.
- The exact revision makes builds reproducible and auditable.

### Negative / risks

- The build depends on a public GitHub fork; deleting or force-pushing the
  branch breaks builds until the pin is updated.
- Sibling crates are also built from the fork, so the patch scope is wider than
  the one constructor.
- Rebasing the fork on each wgpu release is manual work.
- The constructor is `unsafe` and assumes the framebuffer belongs to the wgpu
  device's WebGL context and matches the texture descriptor.

## Alternatives considered

- **Gitignored generated vendor tree.** Rejected: clean builds and CI fail
  before the script runs.
- **Commit the vendored wgpu-hal source.** Rejected: large, hard to audit, and
  easy to drift from crates.io.
- **Patch only `wgpu-hal`.** Rejected: duplicate `wgpu-types`/`naga` type sets.
- **Separate JS/WebGL2 renderer.** Rejected by ADR-0023 as the default.

## Follow-up

- Open an upstream wgpu issue/PR for the external-framebuffer constructor.
- Rebase the fork on wgpu releases and update the pin deliberately.
- Re-evaluate the sibling patches if wgpu publishes a cleaner interop API.
- Remove the fork once the constructor is released upstream.
