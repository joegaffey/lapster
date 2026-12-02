# Spike: grass-near-tufts

Status: COMPLETE locally; interactive LAN preview running.
Date: 2026-12-02.
Branch: `spike/grass-near-tufts` (local; not pushed).

## Objective

After Phase A showed no visual gain and a large performance/pop cost, try the
cheaper direction:

- sparse near-camera tufts instead of a wide 3D grass carpet,
- camera-relative fade instead of the stale grass-field center,
- per-chunk frustum/distance culling and earlier pre-generation.

## Changes

- `crates/sim-render/src/grass.rs`
  - Radius: 90 → 75 m active, 110 → 90 m drop.
  - Move threshold: 12 → 8 m.
  - Density: 40 → 14 blades/m².
  - Blades per clump: 8 → 5.
  - Runtime draw distance defaults to 54 m, clamped 20–75 m, with a shared
    chunk-radius constant.
- `crates/sim-render/src/grass.wgsl`
  - Grass fade is camera-relative: `distance(base.xz, camera_pos.xz)`.
  - Fade start/end now come from the runtime distance uniform
    (`fade_start = 0.6 × distance`).
  - The fade no longer jumps when the grass field recenters.
- `crates/sim-render/src/renderer.rs`
  - Chunk fade 450 → 650 ms.
  - Grass draw loop culls chunks beyond the runtime distance + chunk radius
    and outside the camera frustum, using each surface/XR eye position and a
    conservative sphere.
  - `encode_track_pass` receives the view-projection and eye per view.
  - Added correct WebGPU 0..1 near-plane extraction.
- `crates/sim-render/src/track.wgsl`
  - Imported terrain grass is tinted toward the blade ground colour.
  - The additive blue rim light was removed entirely. Cars, terrain, props,
    and tree trunks no longer receive it; the green foliage rim remains.
  - The racing/rubbered line now uses 0.55 base alpha and a world-noise
    smoothstep across its width, matching the dirt/grass edge treatment.
- `crates/sim-render/src/scene.rs`
  - Racing-line meshes are marked, use the transparent pass, and cast no
    shadows.
- Public render API
  - `set_grass_distance(20..75)`, existing `set_grass_density(0..1)`.
- `web/src/ui/assists.ts`
  - Graphics sliders: Grass distance (20–75 m, default 54) and Grass amount
    (0–100%, default 100).
  - Settings persist and reset through the existing settings storage.

A browser test covers the grass sliders and reset state. No Phase A
terrain-normal work.

## Interactive feedback

Vite dev server:

- Local: `http://127.0.0.1:3000/web/drive/`
- LAN: `http://192.168.1.32:3000/web/drive/`
- PID: `/tmp/opencode/grass-near-tufts-vite.pid`
- Log: `/tmp/opencode/grass-near-tufts-vite.log`
- Config: `/tmp/opencode/grass-phase-a-vite.config.mjs`
- COOP/COEP headers enabled for SharedArrayBuffer.

The grass shader is still off by default. Enable it with:

```js
__driveViewer.set_grass_shader_enabled(true)
```

The same controls are available in **Menu -> Settings -> Graphics**:

- Grass distance: 20–75 m, default 54 m.
- Grass amount: 0–100%, default 100%.

The render API can also be driven directly:

```js
__driveViewer.set_grass_distance(45)
__driveViewer.set_grass_density(0.6)
```

## Verification

| Command | Result |
|---|---|
| `cargo test -p sim-render` | Pass |
| `cargo clippy -p sim-render --all-targets -- -D warnings` | Pass |
| `cargo check -p sim-render --target wasm32-unknown-unknown --features xr-external` | Pass |
| `npm --prefix web test` | Pass, 136 tests |
| `npm --prefix web run test:viewer -- tests/grass.spec.ts` | Pass |
| `npm --prefix web run build:viewer` | Pass |
| `git diff --check` | Pass |
| Vite `GET /web/drive/` | 200 |
| Page boot | Ready, no error, `crossOriginIsolated=true` on localhost |

No laptop FPS measurement was captured by the architect. The theoretical GPU
load is substantially lower: ~2.8× fewer blades per m², 0.69× the active
radius area, and a 54 m fade instead of 86 m, plus chunk culling.

## Findings

- The camera-relative fade removes the 12 m field-recenter fade jump.
- The chunk fade is longer and chunks are pre-generated to 75 m while culling
  at 54 m + chunk radius, which should reduce late/edge pop.
- The grass look is sparser; this is intentional. It needs the product owner’s
  visual judgement.
- The blue rim light was the main source of the muted/light scene: it was added
  to every non-flat mesh, including terrain and tree trunks. Removing it makes
  trunks read brown again and removes the blue-grey wash from the ground. The
  car-only version was also dropped because its only visible effect was a
  slightly desaturated car edge. The green foliage rim is unchanged.
- The sliders make the performance/visual tradeoff directly testable without a
  rebuild. The current LAN preview uses 45 m / 60% for comparison.
- The Vite page works with the real Drive scene and SharedArrayBuffer on
  localhost. LAN IP testing is not cross-origin isolated because COOP/COEP are
  ignored on an insecure non-localhost origin.

## Risks

- Sparse near-camera grass may read as patchy at chase-camera distances.
- Culling can still pop if the conservative sphere or fade distance is wrong.
- The active 75 m / cull 65 m gap adds CPU generation for chunks that are not
  drawn; tune if CPU becomes the limit.
- The grass palette and terrain tint are still hand-tuned; a data-derived tint
  from the terrain grass texture is the next robustness step.
- No measured Chromebook/Quest frame time; no production promotion yet.

## Recommendation

**test.** Compare this build on the Chromebook with the sliders at several
settings. If 45–54 m and 60–100% are acceptable, promote the budget, runtime
controls, and car-only rim through the strict workflow. If it is still too
expensive, keep the 3D grass shader off by default and use terrain texture only.

## Open questions

1. Does the sparse near-camera field still read well at chase and cockpit
   cameras?
2. Does the 45–54 m fade remove the pop on the Chromebook?
3. Does culling introduce edge pop at the chosen distance?
4. Should the default distance/amount be lower for Chromebook, or stay at
   54 m / 100%?
5. Is the hand-tuned terrain tint good enough, or should grass derive its
   palette from the terrain grass texture?
6. What are the Chromebook and Quest frame times with this budget?
