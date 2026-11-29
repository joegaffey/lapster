# T3a: wgpu WebGL2 → `XRWebGLLayer` (no-flags single renderer)

- **Date:** 2026-11-29
- **Status:** COMPLETE (seam proven headlessly; hardware XR pending)
- **Branch:** `spike/vr-wgpu-webgl2-xr`, from `spike/vr-study` at `dcd355f`
- **Commits:** `1abf4b1` (probe + wgpu-hal patch), `0484428` (depth attachment)
- **Probe:** `web/wgpu-gl-xr-probe/`
- **Recommendation:** **test** on Quest Browser / PC OpenXR; conditional promote.

## Objective

Prove or disprove the **single-renderer, no-flags** VR path:

> Can a local wgpu 30.0.1 WebGL2 HAL patch render directly into
> `XRWebGLLayer.framebuffer` (per eye), with no CPU readback, intermediate copy,
> or blit?

T2 (`docs/spikes/vr-wgpu-probe.md`, Test A) concluded **no-go** after finding
that wgpu's WebGL2 *surface/present* path owns a private
renderbuffer/framebuffer and blits to the canvas default framebuffer. T3a
re-tests the narrower question against the wgpu-hal render-target path rather
than the `Surface` API.

## Result

**The no-copy seam exists and is proven headlessly.** wgpu-hal 30.0.1 already
contains an `ExternalFramebuffer` texture kind and binds it directly in the GLES
render pass. The only missing piece was a public constructor. A **32-line,
one-file patch** adds it; wgpu's public
`Device::as_hal::<wgpu_hal::gles::Api>()` and
`Device::create_texture_from_hal::<gles::Api>()` already ship in 30.0.1 and
complete the path.

Headless result (Chromium 156 + SwiftShader, flat offscreen FBO standing in for
the XR layer FBO):

- **0** `blitFramebuffer` calls during the render;
- **1** direct bind of the passed `WebGLFramebuffer`;
- FBO `FRAMEBUFFER_COMPLETE`, `glGetError() == 0`, no wgpu validation errors;
- two per-eye viewports in one render pass, read back with distinct tints;
- a wgpu-owned `Depth24Plus` depth texture attaches to the same external FBO,
  also with 0 blits;
- the target wrapper is created once and reused on the next frame.

Not validated: a real `immersive-vr` session, stereo/parallax, the real XR
layer's color format, fixed foveation, or 72/90 Hz frame time. This rig has no
XR runtime or headset; headless Chromium reports
`immersive-vr: not supported`.

## What T2 got right, and what T3a changes

T2's finding is correct **for the `Surface` path**:

- `wgpu-hal/src/gles/web.rs` `Surface::configure` creates a private GL texture
  and FBO (`~350-445`), and `Surface::present` binds the canvas default
  framebuffer and calls `gl.blitFramebuffer` from the private FBO
  (`~263-334`).
- There is no public API to point that `Surface` at
  `XRWebGLLayer.framebuffer`.

But wgpu-hal has a **second render-target path** that T2 did not exercise:

| Seam | Location (wgpu-hal 30.0.1) | Behaviour |
|---|---|---|
| `TextureInner::ExternalFramebuffer { inner: WebGlFramebuffer }` | `src/gles/mod.rs:432-438` | render target wraps a caller-owned GL FBO |
| `begin_render_pass` accepts one external color attachment | `src/gles/command.rs:517-545` | no surface, no swapchain |
| `set_attachment` binds it | `src/gles/queue.rs:182-188` | `gl.bind_external_framebuffer(FRAMEBUFFER, inner)` |
| `create_texture_view` | `src/gles/device.rs:1135` | clones the inner handle |
| `destroy_texture` | `src/gles/device.rs:1118` | **no-op** for external framebuffers; wgpu never deletes the XR layer |
| `wgpu::Device::as_hal` | `wgpu/src/api/device.rs:668` | already public |
| `wgpu::Device::create_texture_from_hal` | `wgpu/src/api/device.rs:341` | already public |
| `wgpu-core` raw-texture wrap | `wgpu-core/src/device/resource.rs:1244` | stores the HAL texture |

So the T2 conclusion should be narrowed: **the Surface/present path is a no-go;
the HAL external-framebuffer render path is viable with a small patch.** This is
not a separate renderer and not a copy.

## Patch scope

`web/wgpu-gl-xr-probe/patches/wgpu-hal-30.0.1-external-framebuffer.patch`

- **32 added lines**, one file (`wgpu-hal/src/gles/device.rs`), `#[cfg(webgl)]`.
- Adds one constructor, `Device::texture_from_raw_framebuffer`:

```rust
#[cfg(webgl)]
pub unsafe fn texture_from_raw_framebuffer(
    &self,
    framebuffer: web_sys::WebGlFramebuffer,
    desc: &crate::TextureDescriptor,
) -> super::Texture {
    super::Texture {
        inner: super::TextureInner::ExternalFramebuffer { inner: framebuffer },
        drop_guard: None,
        mip_level_count: desc.mip_level_count,
        array_layer_count: desc.array_layer_count(),
        format: desc.format,
        format_desc: self.shared.describe_texture_format(desc.format),
        copy_size: desc.copy_extent(),
    }
}
```

- **No changes to `wgpu-core` or `wgpu`.** The existing
  `create_texture_from_hal` path boxes the HAL texture, and the existing render
  pass binds it.
- The patch does not touch the `Surface`/present code; it bypasses it.
- `prepare-wgpu-hal.sh` copies pristine `wgpu-hal 30.0.1` from the cargo
  registry into gitignored `vendor/wgpu-hal` and applies the patch. The probe
  `Cargo.toml` uses `[patch.crates-io] wgpu-hal = { path = "vendor/wgpu-hal" }`.
- The variant and render path are already upstream. The constructor is the
  obvious missing API; propose it to wgpu (issue #8329 scope) before committing
  to a pinned fork.

Resolved dependency set in the probe build: `wgpu 30.0.1`,
`wgpu-hal 30.0.1` (patched), `wgpu-core 30.0.2`, `wgpu-types 30.0.2`,
`naga 30.0.2`, `glow 0.17.0`, `web-sys 0.3.106`,
`wasm-bindgen 0.2.129`.

## Probe design

`web/wgpu-gl-xr-probe/` is a standalone crate (deliberately not a workspace
member):

- `src/lib.rs` — device/scene, external-FBO wrapper, per-eye render.
- `src/probe.wgsl` — cube + grid vertex colour shader.
- `main.ts` — WebGL2/XR glue, flat self-test, instrumentation.
- `index.html` — flat diagnostics page.
- `patches/` + `prepare-wgpu-hal.sh` — the local HAL patch.
- `scripts/headless-check.{sh,cjs}` — headless flat-seam test.
- `build.sh` — cargo + wasm-bindgen + esbuild; does not touch shared build
  scripts or `package.json`.

Scene: a world-space cube ~1.6 m in front of a local-floor eye at y=1.6, plus a
floor grid. The probe uses one render pass and per view:

- `set_viewport(x, y, w, h)` and `set_scissor_rect(...)` from
  `XRView.viewport`;
- a per-view uniform with `mvp` and tint;
- per-view `projectionMatrix` and `transform.inverse.matrix` from WebXR.

`flip_projection_y` negates the projection Y row because wgpu's GLES backend
applies naga's `ADJUST_COORDINATE_SPACE` Y flip to every render target. A GL
framebuffer already uses bottom-left origin, so the flip must be cancelled.
The flat self-test's row profile confirmed the floor grid lands in the lower
quarter after the correction (`upright: true`).

Flat self-test: a 1024×512 RGBA8 texture + FBO created on the same canvas
context wgpu uses; two 512×512 viewports with red/blue tints; readback of the
two centre pixels; a row-occupancy profile; and GL prototype wrappers that count
`blitFramebuffer` and direct binds of the passed FBO. The XR path calls the same
`render_external(layer.framebuffer, ...)` wasm function.

## Verification

| Command | Result |
|---|---|
| `bash web/wgpu-gl-xr-probe/prepare-wgpu-hal.sh` (copy + apply patch) | **Pass** |
| `patch -p1 --dry-run` against pristine `wgpu-hal 30.0.1` | **Pass** |
| `cargo build --release --target wasm32-unknown-unknown --manifest-path web/wgpu-gl-xr-probe/Cargo.toml` | **Pass** |
| `bash web/wgpu-gl-xr-probe/build.sh` (wasm-bindgen + esbuild) | **Pass**; wasm ≈2.15 MB, `main.js` ≈15.0 KB |
| `cargo fmt --check` (probe) | **Pass** |
| Headless Chromium 156.0.8078.4 + SwiftShader, `?selftest=1` | **Pass** (`passed: true`) |
| `git diff --check` | **Pass** |
| Actual `immersive-vr`, stereo, FFR, 72/90 Hz frame time | **Not run** — no XR runtime/headset |

Headless evidence (abridged):

```json
{
  "passed": true,
  "blits": 0,
  "directBinds": 1,
  "complete": true,
  "glError": 0,
  "left": [242, 11, 5, 255],
  "right": [24, 11, 51, 255],
  "leftTinted": true,
  "rightTinted": true,
  "bottomOccupancy": 0.0261,
  "topOccupancy": 0.0,
  "upright": true,
  "depthFormat": "depth24plus",
  "info": "external-framebuffer=1024x512 format=Rgba8Unorm depth=Depth24Plus views=2 frame=1 target=created",
  "second": "external-framebuffer=1024x512 format=Rgba8Unorm depth=Depth24Plus views=2 frame=2 target=reused"
}
```

The only console output was Chromium's `GPU stall due to ReadPixels`
performance warning from the validation readback. There were **no WebGL
errors, no incomplete-FBO errors, and no wgpu validation errors**.

## Stereo and per-eye

- Two viewports are rendered in **one** render pass into one external FBO, with
  per-view uniforms and viewport/scissor. The flat test reads distinct left/right
  tints, confirming the second viewport is not overwriting the first.
- Actual stereo (IPD, parallax, convergence) is not validated; it needs a real
  headset and `getViewerPose`.
- The XR path passes `view.projectionMatrix` and
  `view.transform.inverse.matrix` per view; `view.viewport` is used verbatim.
  Hardware must confirm viewport origin/orientation and the Y-flip correction.
- Multiview is not used. T3a is explicitly two-pass per eye; the patch does not
  add multiview.

## MSAA, FFR, depth, and colour constraints

- **MSAA: unavailable on the no-copy path.** The external FBO is
  `sample_count = 1`. Adding MSAA means a wgpu-owned multisampled colour target
  plus a resolve into the XR FBO, which is a copy. The probe reports this in the
  panel; production should choose between MSAA (copy) and FFR (no copy), or use a
  post-process AA.
- **FFR: preserved by construction.** Rendering directly into
  `XRWebGLLayer.framebuffer` leaves foveation to the runtime. The XR path sets
  `layer.fixedFoveation = 1.0` and reports it. Not measured on hardware.
- **Depth: promising, hardware-unvalidated.** The probe creates a wgpu-owned
  `Depth24Plus` texture and passes it as the render-pass depth attachment. The
  existing HAL `BindAttachment` path attaches it to the bound external FBO
  (`gl.framebufferTexture2D(FRAMEBUFFER, DEPTH_ATTACHMENT, ...)`), and the flat
  test stays complete with no blits. On the XR layer this **mutates a
  runtime-owned FBO**; the runtime may reject or ignore the replacement, or may
  use a combined depth-stencil attachment. This is the main hardware question.
  If it fails, options are an offscreen depth pass (copy) or a HAL extension for
  an external depth handle; neither is proven.
- **Colour: `Rgba8Unorm` assumed.** The XR layer's colour format and transfer
  function are implementation-defined. If the layer is sRGB, colours may need
  `Rgba8UnormSrgb` or a manual conversion. Hardware must record the actual layer
  format.
- **No copy/readback** is performed by the render path. The self-test's
  `readPixels` is validation-only, after the measurement.

## Frame time

No XR runtime/headset is present, so no 72/90 Hz number exists. The headless
`render_external` CPU encode time was ~9–14 ms for two 512×512 eyes at
1024×512 on **SwiftShader**; this is a software-rasteriser sanity number, not a
frame-time result.

The XR page instruments, once it runs on hardware:

- XR frame interval average/min/max and derived Hz;
- wasm CPU encode time per frame;
- layer framebuffer size and fixed foveation;
- MSAA-off / depth-on configuration.

On hardware, record at 72 and 90 Hz with FFR on and off. The 11.1 ms (90 Hz) /
13.9 ms (72 Hz) budgets include both eyes and the compositor, not just the
encode time.

## Validation errors

None. Flat run:

- `gl.checkFramebufferStatus(FRAMEBUFFER) == FRAMEBUFFER_COMPLETE`
- `gl.getError() == 0`
- no wgpu validation errors
- only Chromium's readback GPU-stall performance warning

Hardware validation errors are unknown and are the next gate.

## Try it

### Local (this rig)

```bash
# from the spike worktree root
ESBUILD=/home/joe/code/lapster/web/node_modules/.bin/esbuild \
  bash web/wgpu-gl-xr-probe/build.sh
python3 -m http.server 8811 --bind 127.0.0.1
# open:
#   http://127.0.0.1:8811/web/wgpu-gl-xr-probe/
#   http://127.0.0.1:8811/web/wgpu-gl-xr-probe/?selftest=1
```

Headless flat test:

```bash
PLAYWRIGHT_PATH=/home/joe/code/lapster/web/node_modules/playwright \
  bash web/wgpu-gl-xr-probe/scripts/headless-check.sh
```

### Dev preview (architect-owned build entries)

The probe is standalone. It is not wired into `web/scripts/build-viewer.sh` or
`web/scripts/build-pages.sh` because those are architect-owned. Proposed
entries:

```diff
--- a/web/scripts/build-viewer.sh
+++ b/web/scripts/build-viewer.sh
@@
+# T3a spike probe (standalone crate; builds wasm + page)
+bash web/wgpu-gl-xr-probe/build.sh
```

```diff
--- a/web/scripts/build-pages.sh
+++ b/web/scripts/build-pages.sh
@@
-for viewer in drive garage track-viewer track-editor track-import style-spike debug-viewer multiplayer wheel-lab audio-tune; do
+for viewer in drive garage track-viewer track-editor track-import style-spike debug-viewer multiplayer wheel-lab audio-tune wgpu-gl-xr-probe; do
```

After those entries and a deploy of `ref=spike/vr-wgpu-webgl2-xr`, the URL is:

**https://joegaffey.com/lapster-dev/web/wgpu-gl-xr-probe/**

### Quest / PC XR

1. Open the HTTPS URL on Quest Browser (or desktop Chrome + OpenXR) with an
   XR runtime. No WebGPU flag and no `XRGPUBinding` are required.
2. Confirm the panel shows `XRWebGLLayer: present`,
   `immersive-vr: supported`, and the wgpu GL adapter.
3. Click **Enter VR**. The page requests `immersive-vr` with `local-floor`,
   calls `makeXRCompatible()`, creates `XRWebGLLayer` on the same GL context,
   and renders the cube + grid per eye.
4. Confirm no black eye, no obvious double image, no validation errors, and the
   panel's frame interval/CPU numbers.
5. Record the layer framebuffer size, colour format, fixed foveation, and
   whether the depth attachment is accepted.
6. Exit and record 72/90 Hz frame interval with FFR on/off.

## Proposed ADR-0023 update

`docs/adr/**` is architect-owned; this is the proposed text, not an applied
edit. It refines the no-flags rewrite already under discussion.

**Context — replace the T2 WebGL2 conclusion with:**

> **wgpu WebGL2 → `XRWebGLLayer`: the Surface path is a no-go; the HAL
> external-framebuffer render path is viable.** wgpu's WebGL2 `Surface` owns a
> private FBO and presents with a blit, so it cannot target the XR layer. But
> wgpu-hal 30.0.1 already has
> `TextureInner::ExternalFramebuffer`, binds it directly in the render pass, and
> never deletes it. T3a proved a 32-line `texture_from_raw_framebuffer`
> constructor, combined with the existing public `Device::as_hal` /
> `Device::create_texture_from_hal`, renders into an arbitrary
> `WebGLFramebuffer` with zero blits and zero copies. Hardware XR, depth
> acceptance, and frame time remain to be validated.

**Decision 3 — keep the separate presenter as the safe default, but make the
wgpu patch a proven candidate:**

> - **Preferred (safe, no flags):** a separate, scoped WebGL2 XR presenter
>   behind the same Drive page, sharing physics/race/net/scene/asset data.
> - **Candidate (single renderer, no flags):** a pinned wgpu-hal 30.0.1 patch
>   exposing the existing external-framebuffer path. T3a proves the no-copy
>   colour seam headlessly; promote only after Quest/PC XR validates stereo,
>   layer colour format, depth attachment, FFR, and 72/90 Hz frame time.
> - **Rejected:** wgpu WebGL2 `Surface` → `XRWebGLLayer` (blit/copy).
> - **Research only:** WebGPU-XR / `XRGPUBinding` while flag-gated.

**Consequences — add:**

> - The no-copy path cannot use MSAA without a resolve copy; FFR and MSAA
>   quality trade directly against each other.
> - Depth can be supplied by a wgpu-owned texture attached to the external FBO
>   (headless proof), but the XR layer is runtime-owned; hardware must confirm
>   the runtime accepts the replacement depth attachment.
> - The patch pins wgpu-hal 30.0.1 and needs a rebase plan, but it is 32 lines
>   and does not change the `Surface`/present code or any public wgpu ABI.

**Follow-up — replace T2b with:**

> - T3a hardware run: Quest Browser 156 and desktop Chrome + OpenXR; verify
>   stereo, layer colour format, depth attachment, FFR, and 72/90 Hz.
> - Propose `texture_from_raw_framebuffer` upstream to wgpu (the variant and
>   render path already exist). If accepted, drop the pin; otherwise record the
>   pin/rebase plan in `docs/tech-debt.md`.
> - If hardware rejects the depth attachment or frame time is unacceptable, keep
>   the separate WebGL2 presenter as the no-flags path.

## Risks

- **Hardware-only unknowns:** layer colour format/transfer function, depth
  attachment acceptance, per-eye viewport orientation, FFR behaviour, and
  frame time are not validated.
- **Runtime-owned FBO mutation:** attaching a wgpu depth texture changes the XR
  layer's depth attachment. The runtime may use a combined depth-stencil
  attachment or recreate the FBO; the probe must be re-run on hardware.
- **Pinned patch:** wgpu-hal 30.0.1 must be rebased when wgpu moves; the
  `wgpu-core`/`wgpu-types` resolution is already 30.0.2. No ABI change, but it
  is still a fork.
- **MSAA loss:** the no-copy path is `sample_count = 1`; quality must come from
  post-process AA or be accepted.
- **Colour mismatch:** `Rgba8Unorm` may not match the layer's sRGB/linear
  format.
- **Headless performance is not representative:** SwiftShader CPU encode is a
  sanity check only.
- **Unwired build:** the dev preview requires architect-owned build entries;
  the probe is not in CI yet.
- **UA variance:** `XRWebGLLayer` framebuffer format, viewport conventions, and
  `getViewerPose` behaviour may differ across Quest/Chrome versions.

## Open questions

1. Does Quest Browser 156 / desktop Chrome + OpenXR enter `immersive-vr` with
   `XRWebGLLayer` on the wgpu-created GL context and render both eyes with no
   validation errors?
2. Does the XR layer accept a wgpu-owned `Depth24Plus` depth attachment, or must
   depth be handled by an offscreen pass or a HAL extension?
3. What is the layer's colour format/transfer function, and is `Rgba8Unorm`
   correct?
4. Does wgpu's `ADJUST_COORDINATE_SPACE` Y-flip require the proposed
   `flip_projection_y` on hardware, and are `view.viewport` origins correct?
5. Does the runtime recreate `layer.framebuffer` per frame or per session? The
   probe handles FBO identity changes, but the cost differs.
6. Is `fixedFoveation` honoured through the external-FBO render path?
7. What are the per-eye frame times for the real Mazda + spline scene at 72/90
   Hz with MSAA off and FFR on/off?
8. Can the constructor be upstreamed to wgpu, avoiding a pinned fork?
9. Does the WebGL2 `xrCompatible` context + wgpu surface reuse remain stable
   across browser versions?

## Recommendation

**test.**

The no-copy, no-flags seam is proven headlessly at the level T2 left open. The
next step is hardware validation, not more headless work:

1. Architect adds the build entries and deploys
   `ref=spike/vr-wgpu-webgl2-xr` to the dev preview.
2. Run the XR page on Quest Browser 156 and desktop Chrome + OpenXR.
3. Confirm stereo, layer colour format, depth attachment, FFR, and 72/90 Hz.
4. If it passes, promote the 32-line HAL patch + a `sim-render` presentation
   seam through the strict workflow, with a pin/rebase plan in
   `docs/tech-debt.md`.
5. If the depth attachment or frame time fails, keep the separate WebGL2 XR
   presenter as the no-flags path and record the result in ADR-0023.

Do **not** merge this spike branch directly. Promotion must go through the
strict workflow, and the patch should be offered upstream first.

## Spike manifest

```json
{
  "spike": "vr-wgpu-webgl2-xr",
  "status": "COMPLETE",
  "objective": "Determine whether a local wgpu 30.0.1 WebGL2 HAL patch can render per-eye into XRWebGLLayer.framebuffer without a copy or blit, proving the single-renderer no-flags path.",
  "interfaces_tested": [
    "wgpu 30.0.1: Instance/Adapter/Device/Queue, RenderPass set_viewport/set_scissor_rect, Device::as_hal::<wgpu_hal::gles::Api>, Device::create_texture_from_hal, TextureUses::UNINITIALIZED",
    "wgpu-hal 30.0.1: TextureInner::ExternalFramebuffer, set_attachment bind_external_framebuffer, destroy_texture no-op, patched Device::texture_from_raw_framebuffer",
    "WebGL2: xrCompatible context, external WebGLFramebuffer color attachment, wgpu-owned Depth24Plus depth attachment, FRAMEBUFFER_COMPLETE, glGetError, readPixels",
    "WebXR: navigator.xr.isSessionSupported('immersive-vr'), XRWebGLLayer, gl.makeXRCompatible, view.viewport, view.projectionMatrix, view.transform.inverse.matrix, layer.framebuffer, layer.fixedFoveation",
    "web/wgpu-xr-probe (T2) and web/xr-lab (T1) as read-only references"
  ],
  "changes": {
    "branch": "spike/vr-wgpu-webgl2-xr",
    "base": "spike/vr-study@dcd355f",
    "commits": ["1abf4b1", "0484428"],
    "files": [
      "web/wgpu-gl-xr-probe/Cargo.toml",
      "web/wgpu-gl-xr-probe/src/lib.rs",
      "web/wgpu-gl-xr-probe/src/probe.wgsl",
      "web/wgpu-gl-xr-probe/main.ts",
      "web/wgpu-gl-xr-probe/index.html",
      "web/wgpu-gl-xr-probe/build.sh",
      "web/wgpu-gl-xr-probe/prepare-wgpu-hal.sh",
      "web/wgpu-gl-xr-probe/patches/wgpu-hal-30.0.1-external-framebuffer.patch",
      "web/wgpu-gl-xr-probe/scripts/headless-check.sh",
      "web/wgpu-gl-xr-probe/scripts/headless-check.cjs",
      "web/wgpu-gl-xr-probe/.gitignore",
      "docs/spikes/vr-wgpu-webgl2-xr.md"
    ],
    "summary": "Standalone wgpu 30.0.1 WebGL2 wasm probe that wraps an external WebGLFramebuffer (including XRWebGLLayer.framebuffer) with a 32-line wgpu-hal patch and renders per-eye viewports with no blit or copy; headless flat FBO self-test passes."
  },
  "verification": [
    { "cmd": "bash web/wgpu-gl-xr-probe/prepare-wgpu-hal.sh", "passed": true },
    { "cmd": "patch -p1 --dry-run against pristine wgpu-hal 30.0.1", "passed": true },
    { "cmd": "cargo build --release --target wasm32-unknown-unknown --manifest-path web/wgpu-gl-xr-probe/Cargo.toml", "passed": true },
    { "cmd": "bash web/wgpu-gl-xr-probe/build.sh", "passed": true },
    { "cmd": "cargo fmt --check (probe)", "passed": true },
    { "cmd": "headless Chromium 156 + SwiftShader ?selftest=1", "passed": true },
    { "cmd": "git diff --check", "passed": true },
    { "cmd": "actual immersive-vr / stereo / FFR / 72-90 Hz frame time", "passed": false }
  ],
  "findings": [
    "wgpu-hal 30.0.1 already has a no-copy ExternalFramebuffer render path that binds the caller's WebGLFramebuffer directly and never deletes it.",
    "The only missing API is a constructor; a 32-line texture_from_raw_framebuffer patch exposes it.",
    "wgpu::Device::as_hal and Device::create_texture_from_hal are already public in wgpu 30.0.1, so no wgpu-core/wgpu changes are needed.",
    "Headless flat FBO test: 0 blits, 1 direct FBO bind, FRAMEBUFFER_COMPLETE, glGetError 0, no wgpu validation errors; left/right viewports read back with distinct tints.",
    "A wgpu-owned Depth24Plus texture attaches to the external FBO with 0 blits in the headless test; the XR layer acceptance is unvalidated.",
    "The Surface/present path T2 rejected is a different path; the T2 no-go conclusion should be narrowed to that path.",
    "Actual immersive-vr, stereo, layer colour format, FFR, and frame time remain hardware tests."
  ],
  "risks": [
    "No XR runtime/headset on this rig; the XR code path is unexecuted on hardware.",
    "Attaching a wgpu depth texture mutates the runtime-owned XR layer FBO; the runtime may reject or use a combined depth-stencil attachment.",
    "The no-copy path cannot use MSAA without a resolve copy.",
    "Layer colour format/sRGB and viewport orientation may differ across UAs.",
    "The patch pins wgpu-hal 30.0.1 and needs a rebase plan; wgpu-core/wgpu-types already resolve to 30.0.2.",
    "Headless SwiftShader CPU encode time is not representative of Quest/PC frame time.",
    "Dev preview requires architect-owned build entries; the probe is not in CI."
  ],
  "recommendation": "test",
  "open_questions": [
    "Does Quest Browser 156 / desktop Chrome + OpenXR enter immersive-vr with XRWebGLLayer on the wgpu GL context and render stereo without validation errors?",
    "Does the XR layer accept a wgpu-owned Depth24Plus depth attachment?",
    "What is the layer colour format/transfer function, and is Rgba8Unorm correct?",
    "Is the proposed flip_projection_y correction and viewport orientation correct on hardware?",
    "Does the runtime recreate layer.framebuffer per frame or per session?",
    "Is fixedFoveation honoured through the external-FBO path?",
    "What are the real Mazda + spline per-eye frame times at 72/90 Hz with MSAA off and FFR on/off?",
    "Can the constructor be upstreamed to wgpu to avoid a pinned fork?",
    "Does xrCompatible context + wgpu surface reuse remain stable across browser versions?"
  ]
}
```
