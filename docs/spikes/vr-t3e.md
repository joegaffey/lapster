# Spike: vr-t3e — one Drive viewer owning flat + external XR presentation

- **Date:** 2026-11-30
- **Status:** COMPLETE; desktop WMR, Samsung S25, and PCVR hardware passes
  (2026-11-30 and 2026-12-04); released to production as `9e57c0b` with
  deferred Quest-class performance items
- **Branch:** `spike/vr-t3e`, from `spike/vr-t3d` at `8cce148`
- **Renderer seam:** `crates/sim-render/src/presentation.rs`, `crates/sim-render/src/lib.rs`
- **Page:** `web/drive/main.ts`
- **Recommendation:** **promote** the T3e subset. Desktop WMR, S25, and PCVR
  smoke passes are green; Quest-class FFR, target-rate, and memory remain
  deferred follow-ups under TD-0029.

## Objective

T3d built a second `DriveViewer` (`create_external`) on a hidden WebGL2 canvas
and had the page mirror scene, remote/AI state, dial textures, cockpit shot, and
dial offsets from the flat viewer into it on every XR entry. That split ownership
meant two physics-adjacent scene objects, two rig/state copies, and a page-level
list of values that had to be copied manually.

T3e collapses this to **one `DriveViewer` that owns both render backends**:

- The viewer owns a `RendererSet` containing the flat surface renderer and the
  external GLES/XR renderer, with exactly one **active presentation** at a time.
- Mutating scene/display calls fan out to both renderers, so a single viewer
  state (camera, cockpit, dial offsets, grass, body/racing-line visibility,
  shadows, particles) drives both the flat and XR passes.
- The page keeps one viewer and a hidden WebGL2 canvas/context; entering VR
  switches presentation to external and `render_xr` targets the external
  backend. Leaving VR restores flat presentation and the pre-VR camera mode and
  racing-line visibility.
- The backends stay intentionally separate: flat still uses `Renderer::new`
  (WebGPU where available), XR still uses `Renderer::new_external` (WebGL2 +
  `XRWebGLLayer.framebuffer`). The spike only unifies ownership and state
  routing, not the renderers themselves.

## Interfaces tested

- `crates/sim-render/src/presentation.rs` (new):
  - `PresentationTarget::{Flat, External}` — active backend selector.
  - `RendererSet::{flat, external, dual, active, set_active, has_flat,
    has_external, device, external_mode, external_state}`.
  - `RendererSet::render` (flat only when flat is active; external is a no-op),
    `RendererSet::render_external` (encodes one XR frame into a caller-owned
    colour view).
  - Explicit shared-state fan-out methods: mesh visibility/model/texture/
    emissive/alpha, camera, particles, grass, debug/racing lines, outline,
    shadows/decals/tuning, baked region, time of day, MSAA.
  - `MeshSink` trait so the existing rig/decal helpers can target either a
    single `Renderer` (track/garage viewers) or a `RendererSet` (Drive).
  - `Deref<Target = Renderer>` for read-only getters, preferring the flat
    renderer and falling back to external.
- `DriveViewer` (`lib.rs`):
  - `create_dual(canvas, xr_canvas, ...)` — owns flat + external backends and
    starts on flat presentation.
  - `set_presentation("external" | "xr" | anything-else)` and `presentation()`
    (`"flat"` / `"external"`).
  - `has_external_renderer()` — page gate for the Enter VR button.
  - `render_xr(...)` now calls `RendererSet::render_external`; returns
    `external_state()`. `external_mode()`/`xr_state()` report the external
    backend.
  - `create` / `create_external` now route through the shared
    `create_internal(canvas, xr_canvas, ..., external, dual)`.
- `web/drive/main.ts`:
  - One `viewer = DriveViewer.create_dual(...)` when a hidden `xrCompatible`
    WebGL2 canvas is available; fall back to the flat `create` otherwise.
  - `xrCanvas`/`xrGl` are created once at boot; the page no longer creates a
    second `DriveViewer` on XR entry.
  - Enter VR saves camera mode + racing-line visibility, forces cockpit and
    hides the racing line, then switches presentation to external; exit and
    failure both restore the saved state and switch back to flat.
  - The old per-entry mirroring code (`createXrViewer`, `mirrorCurrentStatesTo`,
    `applyDialTexturesTo`, `copyDialOffsets`, `applyGrassSettingsTo`,
    `xrViewer`) is removed. Remote/AI rendering and dial/cockpit console helpers
    act on the single viewer.

## Proposed / implemented changes

- Branch: `spike/vr-t3e` (base `spike/vr-t3d@8cce148`)
- Files:
  - `crates/sim-render/src/presentation.rs` (new, 421 lines) — `RendererSet`,
    `PresentationTarget`, `MeshSink`, fan-out macros.
  - `crates/sim-render/src/lib.rs` — `DriveViewer.renderer` becomes
    `renderers: RendererSet`; new `create_dual`, `set_presentation`,
    `presentation`, `has_external_renderer`; `render_xr` targets the external
    backend; `create`/`create_external` share `create_internal`; helpers take
    `impl MeshSink`.
  - `web/drive/main.ts` — one dual viewer, hidden WebGL2 XR context, presentation
    switch on enter/exit, cockpit + racing-line save/restore, single console
    cockpit/dial API, removal of the mirroring viewer.
- Diff: `crates/sim-render/src/lib.rs` +264/−145; `web/drive/main.ts`
  +118/−295; `presentation.rs` +421. No contract, CI, agent-config, or shared
  build config changes.

## Verification

| Command | Result | Source |
|---|---|---|
| `cargo fmt --check` | **Pass** | re-run by spike |
| `cargo test -p sim-render` | **Pass** — 137 passed, 0 failed | re-run by spike |
| `cargo clippy -p sim-render --all-targets -- -D warnings` | **Pass** (only the pre-existing workspace `rust-version` manifest warning) | re-run by spike |
| `cargo check -p sim-render --target wasm32-unknown-unknown --features xr-external` | **Pass** | re-run by spike |
| `npm --prefix web test` | **Pass** — 136 passed | architect |
| `npm --prefix web run build:viewer` (`PATH` with web `node_modules/.bin`) | **Pass** | architect |
| Local fake-XR browser test | **Pass** | architect |

The fake-XR browser test observed: boot the dual viewer, enter XR, presentation
becomes `external`, cockpit mode, racing line hidden, a 4208×1600 XR layer,
console dial offset applied, and exit restores flat presentation / chase /
racing line. This is a fake/mock XR path — **not hardware validation**.

Note: the spike worktree has no `web/node_modules`, so the spike re-ran only the
Rust checks. Web unit tests/build/browser results above are the architect's
runs.

## Findings

- A single `DriveViewer` can own both backends; no second viewer or page-level
  state mirroring is needed for the Drive page.
- Shared mutating calls fan out to both renderers, so the XR pass draws the same
  cockpit, dial textures/offsets, grass, shadows, particles, and visibility as
  the flat pass.
- The active presentation gates the flat draw (`RendererSet::render` returns
  `Ok(())` while external is active); this replaces the T3d `set_render_paused`
  hook as the primary mechanism, though the page still pauses flat presentation
  explicitly.
- Enter/exit and enter-failure paths restore the pre-VR camera mode and racing
  line visibility; the page no longer needs to re-seed cockpit/dial/grass state
  on every XR entry.
- Both scenes are built deterministically from the same inputs, so mesh indices
  match and the flat `CarRig`s drive both backends.
- `render_xr` encodes into the external backend owned by the same viewer; the
  external target is created against the external device.
- `RendererSet` keeps the flat and external backends otherwise independent:
  flat still uses WebGPU where available, XR still uses the WebGL2 external
  framebuffer path.

## Hardware smoke result (2026-11-30)

Product-owner test on the dev preview:

- Chrome 158, Windows 11, Samsung Odyssey (Windows Mixed Reality) via the Oasis
  driver.
- 6DoF head tracking confirmed.
- Stereo confirmed correct; no black eye or double image reported.
- No console or validation errors noted.

Not measured or recorded: frame time, target 72/90 Hz, FFR, depth/format
acceptance, memory/boot cost, and Quest/Android behavior. The dev preview at
the time was serving `spike/vr-t3e1` (which includes T3e); this smoke test does
not distinguish T3e from T3e1. T3e1 also carries unrelated race/track/editor
changes, so this is a smoke pass, not a clean T3e performance sign-off.

## Hardware verification (2026-12-04)

Product-owner test on the dev preview after the T3e.1 and companion batches:

- **Samsung S25, Android Chrome:** enters VR, stereo, stable/smooth, 3DoF only
  (device limitation). The DOM FPS HUD is flat-only by design, so no in-headset
  FPS readout was expected or available.
- **Desktop Chrome + Samsung Odyssey via Oasis, Windows 11:** 6DoF and stereo
  confirmed; the session held ~90 fps. No console or wgpu/WebGL validation
  errors were reported.
- Not measured and deferred under TD-0029: fixed foveation on/off, an explicit
  72/90 `updateTargetFrameRate` request, depth-format logging, and Quest-class
  GPU memory. Drive still pins `fixedFoveation = 1.0` and does not request a
  target rate.

## Risks

- **Hardware validation is partial.** Desktop WMR smoke passed (6DoF, stereo,
  no errors), but Quest/mobile, layer depth acceptance, FFR, frame time,
  memory, and 72/90 Hz are still unmeasured.
- **Eager dual build.** `create_dual` builds a second full `Scene` and the
  external renderer even before VR is entered (and even where `navigator.xr`
  exists but immersive VR is unsupported). Boot time and GPU memory roughly
  double; dial/mesh textures uploaded through fan-out further duplicate on both
  backends.
- **`Scene` is not `Clone`.** The dual path calls `Scene::build_garage` twice.
  Correctness depends on both builds being deterministic and index-identical;
  any future nondeterminism in scene construction would desynchronise mesh
  indices.
- **`render_xr` does not set the active presentation.** The page must call
  `set_presentation("external")` before encoding XR frames; a caller that only
  calls `render_xr` will still report/fan-out flat as active.
- **Explicit fan-out list.** `RendererSet` forwards a hand-written subset of
  renderer methods. Any future mutating `Renderer` method must be added to
  `RendererSet` (and, where relevant, `MeshSink`) or the backends will drift.
- **`resize` fans flat dimensions to the external config.** Harmless before the
  first XR frame because `render_external` receives explicit width/height and
  per-eye viewports, but the external config's stored size can differ from the
  XR layer size.
- **Stringly presentation API.** `set_presentation` accepts a string; unknown
  values silently select flat.
- **Fallback disables VR silently.** If the dual build fails, the page falls back
  to a flat-only viewer and hides/disables Enter VR; the reason is only in the
  console.

## Debt

- New debt introduced by this spike:
  - Second eager `Scene` build and doubled boot/GPU memory in dual mode; no lazy
    external-renderer construction.
  - `Scene` non-`Clone` workaround (two deterministic builds, index parity
    assumed).
  - Explicit method-by-method fan-out in `RendererSet`; easy to miss a new
    mutating method.
  - Presentation selection is decoupled from `render_xr`; callers must set it.
  - External config size is overwritten by flat `resize`.
  - Spike-only string API and hidden `xrCanvas`/`xrGl` lifecycle in the page.

## Recommendation

**conditional promote.**

The single-owner seam is implemented and verified headlessly plus a desktop WMR
smoke pass (Chrome 158 + Samsung Odyssey/Oasis, Windows 11: 6DoF, stereo, no
errors). Promotion should go through the strict workflow; this branch must not
be merged directly. Keep Quest/mobile, frame time, FFR, depth acceptance, and
memory as pre-main gates, or accept them explicitly in `docs/tech-debt.md`.

## Open questions

1. Does the dual viewer boot and enter XR correctly on Quest / S25 with the real
   `XRWebGLLayer` and 4208×1600-class layers? Desktop WMR (Chrome 158 + Samsung
   Odyssey/Oasis, Windows 11) passed with 6DoF and stereo; Quest/mobile remains
   open.
2. What is the real boot-time and GPU-memory cost of the eager second scene and
   duplicated textures on Quest-class hardware?
3. Should the external renderer be built lazily on first XR entry to avoid the
   pre-VR cost?
4. Can `Scene` be made cloneable (or the external renderer take a shared scene)
   to remove the two-build index-parity assumption?
5. Does fan-out keep every required mutating state in sync during multiplayer/AI
   remote updates, or are there state mutations that still only reach flat?
6. Is the `render_xr`-without-`set_presentation` coupling worth tightening
   (e.g. `render_xr` implies external presentation) before promotion?

## Sign-off

Spike sign-off
- Spike: `spike/vr-t3e`
- Interfaces tested: `RendererSet`/`PresentationTarget`/`MeshSink`;
  `DriveViewer::create_dual`, `set_presentation`, `presentation`,
  `has_external_renderer`, `render_xr`; `web/drive/main.ts` dual-viewer XR
  lifecycle.
- Decision: **conditional promote** the T3e subset after the desktop WMR smoke
  pass. T3d remains the prior hardware-verified branch; T3e is headlessly
  verified plus a desktop WMR smoke pass (Chrome 158 + Samsung Odyssey/Oasis,
  Windows 11: 6DoF, stereo, no errors). Quest/mobile, frame time, FFR, depth
  acceptance, and memory remain pre-main gates.
- Verification: architect re-ran `cargo fmt --check`,
  `cargo test -p sim-render` (137 passed),
  `cargo clippy -p sim-render --all-targets -- -D warnings`, the wasm
  `xr-external` check, `npm --prefix web test` (136 passed), the viewer build,
  and the local fake-XR browser test (dual viewer, external presentation,
  cockpit/racing restore, 4208×1600 layer, console dial offset). Product owner
  smoke-tested the dev preview on Chrome 158 + Samsung Odyssey (Oasis) on
  Windows 11: 6DoF, stereo, no errors.
- Architect: architect (approved for test-share)

Release sign-off (2026-12-04)
- Spike: `spike/vr-t3e` and T3e.1
- Decision: **promote for release**. The cumulative batch is on `dev`; the
  remaining work is the release gate and the `dev` -> `main` PR.
- Verification: product owner passed the dev preview on S25 Android Chrome
  (3DoF, smooth) and desktop Chrome + Samsung Odyssey via Oasis on Windows 11
  (6DoF, stereo, ~90 fps); no console or validation errors were reported.
- Deferred: TD-0029 keeps fixed foveation on/off, explicit target-rate, depth
  format, and Quest-class GPU memory as follow-ups; no Quest hardware is
  required for this release.
- Architect: architect

## Spike manifest

```json
{
  "spike": "vr-t3e",
  "status": "COMPLETE",
  "objective": "Collapse Drive VR to one viewer that owns both the flat surface renderer and the external XR renderer, with a single presentation switch, shared fanned-out scene/display state, and cockpit/racing-line save/restore, removing the page-level second viewer and state mirroring.",
  "interfaces_tested": [
    "sim-render presentation::RendererSet/PresentationTarget/MeshSink",
    "sim-render DriveViewer::create_dual",
    "sim-render DriveViewer::set_presentation/presentation/has_external_renderer",
    "sim-render DriveViewer::render_xr against the external backend",
    "web/drive/main.ts single dual viewer, hidden WebGL2 XR canvas, enter/exit/fallback presentation lifecycle"
  ],
  "changes": {
    "branch": "spike/vr-t3e",
    "base": "spike/vr-t3d@8cce148",
    "files": [
      "crates/sim-render/src/presentation.rs",
      "crates/sim-render/src/lib.rs",
      "web/drive/main.ts",
      "docs/spikes/vr-t3e.md"
    ],
    "summary": "One DriveViewer owns a RendererSet (flat + external) and fans out shared state; the page builds one dual viewer, switches presentation on XR enter/exit, and restores cockpit/racing-line state."
  },
  "verification": [
    {"cmd": "cargo fmt --check", "passed": true},
    {"cmd": "cargo test -p sim-render", "passed": true},
    {"cmd": "cargo clippy -p sim-render --all-targets -- -D warnings", "passed": true},
    {"cmd": "cargo check -p sim-render --target wasm32-unknown-unknown --features xr-external", "passed": true},
    {"cmd": "npm --prefix web test", "passed": true},
    {"cmd": "npm --prefix web run build:viewer", "passed": true},
    {"cmd": "local fake-XR browser test (enter XR, external presentation, 4208x1600 layer, exit restore)", "passed": true},
    {"cmd": "dev-preview hardware smoke: Chrome 158 + Samsung Odyssey (Oasis) on Windows 11; 6DoF, stereo, no errors", "passed": true},
    {"cmd": "Quest/mobile, frame time, FFR, depth acceptance, memory", "passed": false}
  ],
  "findings": [
    "One viewer can own both backends; no second viewer or page-level state mirroring is needed.",
    "Fan-out keeps cockpit camera, dial textures/offsets, grass, shadows, particles and visibility in sync across flat and XR.",
    "RendererSet::render gates flat drawing while external presentation is active.",
    "Enter, exit and enter-failure all restore the pre-VR camera mode and racing-line visibility.",
    "Both scenes are deterministic builds so mesh indices match and flat CarRigs drive both backends.",
    "render_xr encodes into the same viewer's external backend; external target uses the external device."
  ],
  "risks": [
    "Hardware validation is partial: desktop WMR smoke passed (6DoF, stereo, no errors); Quest/mobile, depth/FFR, frame time, and memory remain unmeasured.",
    "Dual mode eagerly builds a second Scene and external renderer, roughly doubling boot cost and GPU memory before VR.",
    "Scene is not Clone; two deterministic build_garage results must stay index-identical.",
    "render_xr does not set the active presentation; the page must call set_presentation(\"external\").",
    "RendererSet fans out an explicit method list; future mutating Renderer methods must be added.",
    "resize fans flat dimensions into the external config (harmless before the first XR frame).",
    "set_presentation is stringly typed; unknown values select flat.",
    "Dual-build failure silently falls back to flat-only and disables VR."
  ],
  "recommendation": "conditional promote",
  "open_questions": [
    "Desktop WMR passed (Chrome 158 + Samsung Odyssey/Oasis, 6DoF, stereo); does the dual viewer enter XR correctly on Quest/S25 with real layers?",
    "What is the real boot-time/GPU-memory cost of the eager second scene on Quest-class hardware?",
    "Should the external renderer be built lazily on first XR entry?",
    "Can Scene be made cloneable or shared to remove the two-build index-parity assumption?",
    "Are any remote/AI state mutations still only reaching the flat backend?",
    "Should render_xr imply external presentation to remove the caller coupling?"
  ]
}
```
