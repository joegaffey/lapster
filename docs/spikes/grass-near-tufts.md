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
  - Added `GRASS_FADE_START = 32`, `GRASS_FADE_END = 54`, and a shared
    chunk-radius constant.
- `crates/sim-render/src/grass.wgsl`
  - Grass fade is now camera-relative: `distance(base.xz, camera_pos.xz)`.
  - Fade band is 32–54 m instead of 58–86 m.
  - The fade no longer jumps when the grass field recenters.
- `crates/sim-render/src/renderer.rs`
  - Chunk fade 450 → 650 ms.
  - Grass draw loop culls chunks beyond the fade radius and outside the camera
    frustum, using each surface/XR eye position and a conservative sphere.
  - `encode_track_pass` receives the view-projection and eye per view.
  - Added correct WebGPU 0..1 near-plane extraction.

No new browser test suite; no Phase A terrain-normal work.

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

Then compare with the previous build. Density can be reduced further live:

```js
__driveViewer.set_grass_density(0.6)
```

## Verification

| Command | Result |
|---|---|
| `cargo test -p sim-render` | Pass, 86 tests |
| `cargo clippy -p sim-render --all-targets -- -D warnings` | Pass |
| `cargo check -p sim-render --target wasm32-unknown-unknown --features xr-external` | Pass |
| `npm --prefix web run build:viewer` | Pass |
| `git diff --check` | Pass |
| Vite `GET /web/drive/` | 200 |
| Page boot | Ready, no error, `crossOriginIsolated=true` |

No laptop FPS measurement was captured by the architect. The theoretical GPU
load is substantially lower: ~2.8× fewer blades per m², 0.69× the active
radius area, and a 54 m fade instead of 86 m, plus chunk culling.

## Findings

- The camera-relative fade removes the 12 m field-recenter fade jump.
- The chunk fade is longer and chunks are pre-generated to 75 m while culling
  at 54 m + chunk radius, which should reduce late/edge pop.
- The grass look is sparser; this is intentional. It needs the product owner’s
  visual judgement.
- The Vite page works with the real Drive scene and SharedArrayBuffer.

## Risks

- Sparse near-camera grass may read as patchy at chase-camera distances.
- Culling can still pop if the conservative sphere or fade distance is wrong.
- The active 75 m / cull 65 m gap adds CPU generation for chunks that are not
  drawn; tune if CPU becomes the limit.
- No measured laptop/Quest frame time; no production promotion yet.

## Recommendation

**test.** Compare this build on the laptop. If the frame rate is acceptable and
the sparser silhouette still reads as painterly grass, promote the budget and
camera-relative fade through the strict workflow. If it is still too expensive,
keep the 3D grass shader off by default and use terrain texture only.

## Open questions

1. Does the sparse near-camera field still read well at chase and cockpit
   cameras?
2. Does the 32–54 m fade remove the pop on the laptop?
3. Does culling introduce edge pop at 75 m / 65 m?
4. Should the default density be lower or should the shader stay off by
   default?
5. What are the laptop and Quest frame times with this budget?
