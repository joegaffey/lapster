# Spike: sky-painterly

Status: COMPLETE locally; ready for dev test.
Date: 2026-12-02.
Branch: `spike/sky-painterly` (local; not pushed).
Base: `spike/terrain-painterly` at `c5af9cf`.

## Objective

Try a softer, more painterly sky inspired by the Gemini demo, without the
demo's hard toon bands or hard sun disc.

## Changes

- `crates/sim-render/src/track.wgsl`
  - Kept the existing horizon/zenith colours and time-of-day warmth.
  - Added two soft fBm cloud layers with a cheap domain warp.
  - Clouds are sampled in true 3D view-direction space, so they stay
    world-locked when the camera turns and have no projection seam or
    horizontal compression/stretching.
  - The view ray is unprojected through the exact inverse view-projection
    matrix, removing basis/aspect reconstruction error.
  - Added dev sliders for cloud cover and softness.
  - Added a soft horizon haze layer.
  - Added a wide, soft sun glow reconstructed from the camera basis and light
    direction; no hard disc.
  - Clouds warm toward dawn/dusk and cool toward daylight.
  - fBm reduced to 4/3 octaves for Chromebook cost.
  - Garage mode keeps the original near-black gradient with no clouds, haze,
    or sun glow.
  - No new textures, bind groups, or Rust uniforms.

## Preview

`http://192.168.1.32:3000/web/drive/?track=../../fixtures/tracks/loop-spline-point-terrain/pack.sima&car=../../fixtures/cars/mazda-rx7/mazda-rx7.sima&v=sky3`

Use the time-of-day control to compare:

- daytime: soft horizontal cloud masses
- 18:30: warm mauve dusk with softer cloud opacity

## Verification

| Command | Result |
|---|---|
| `cargo test -p sim-render` | Pass |
| `cargo clippy -p sim-render --all-targets -- -D warnings` | Pass |
| `cargo check -p sim-render --target wasm32-unknown-unknown --features xr-external` | Pass |
| `npm --prefix web run build:viewer` | Pass |
| Vite page | Ready, no errors |

## Findings

- The original screen-space clouds slid and stretched with the camera. The
  3D view-direction noise plus exact inverse-projection ray fixes both.
- Daytime clouds are subtle by default; cloud cover and softness are now live
  dev controls.
- The sky gradient, dusk band, and haze stay screen-space; only clouds and the
  sun glow use the world ray.
- Dusk clouds are soft mauve and no longer look like aurora curtains.
- The sun is a soft glow, not a toon disc.
- The full-screen fBm is still the main per-pixel cost; measure on Chromebook
  before promotion.

## Risks

- The 3D cloud field is intentionally subtle by default; tune with the dev
  sliders.
- The full-screen 3D fBm is still the main per-pixel cost; measure on Chromebook
  before promotion.
- Dusk/dawn cloud colour may need tuning against different time-of-day values.
- No measured Chromebook frame time.

## Open questions

1. Is the default cloud cover right, or should it start heavier?
2. Is the dusk palette warm enough, or still too purple?
3. Does the world-locked cloud motion feel correct while driving?
4. Is the full-screen 3D fBm cost acceptable on the Chromebook?


## Sign-off

Spike sign-off

- Spike: `spike/sky-painterly`
- Interfaces tested: exact inverse view-projection sky ray, 3D fBm cloud field, `Sky / Painterly` tuning schema, dev-menu live sliders.
- Decision: `test` — push the spike branch for dev preview and Chromebook evaluation. Not a merge or promotion.
- Verification: workspace fmt/clippy/tests, wasm check, web unit tests, full viewer suite (124 passed, 1 skipped), and interactive slider checks passed.
- Known limits: fixed screen-space gradient, no measured Chromebook frame time, cloud density still tunable.
