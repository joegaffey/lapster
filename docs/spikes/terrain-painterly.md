# Spike: terrain-painterly

Status: COMPLETE locally; accepted for now.
Date: 2026-12-02.
Branch: `spike/terrain-painterly` (local; not pushed).
Base: `spike/grass-near-tufts` at `3c3726a`.

## Objective

Add more visual variety to the imported dirt/grass terrain without mowing
stripes or a track-aligned direction field. Port the useful parts of the
Auto Modellista / Gemini demo's painterly terrain shader while keeping
Lapster's real dirt and grass textures.

## Demo mapping

The demo's `computePainterlyGroundColor` uses:

- low-frequency macro noise,
- anisotropic brush-stroke noise,
- fine grain,
- a mowing-stripe term (intentionally not used here),
- a small shadow/mid/lit/bright/ochre palette,
- normal-based cel bands.

Lapster already has the right hook: a world-space RGBA8 terrain mask and the
existing toon ramp/shadow. This spike reuses both instead of adding a new
texture or a second lighting model.

## Changes

- `crates/sim-render/src/scene.rs`
  - The terrain mask now uses all four channels:
    - R: blurred grass/dirt weight (unchanged).
    - G: low-frequency macro variation.
    - B: anisotropic painterly stroke signal in a fixed rotated world-space
      direction (no track direction, no mowing stripes).
    - A: combined dry/ochre signal.
  - Deterministic CPU value noise; no external dependency.
  - Added tests for deterministic, varied channels and preserved seam
    behaviour.
- `crates/sim-render/src/track.wgsl`
  - One terrain-mask sample now provides both the blend weight and the
    painterly channels.
  - Painterly palette stays close to the current dark green/olive terrain:
    deep/mid/lit/bright green plus a restrained ochre.
  - Existing `ramp` supplies the cel bands.
  - The palette is a normalized hue/tone tint over the real texture, not a
    flat replacement. At high `paintMix`, texture chroma, saturation and micro
    detail are preserved while the palette drives broad colour/contrast.
  - `paintMix = 0` returns the texture-only look exactly.
  - `variety` widens macro/stroke contrast.
- `crates/sim-render/src/tuning.rs`
  - Added `TerrainTuning { variety, paint_mix }`, defaults `0.9` / `0.45`.
  - Sanitizes to `0..1.5` and `0..1`.
  - Schema entries under **Terrain / Painterly**: **Variety** and **Paint
    mix**, both applied live.
- `crates/sim-render/src/renderer.rs`
  - Runtime terrain fields carried in the free
    `camera.garage_params.z/w` slots.
  - `set_terrain_tuning` / `terrain_tuning`.
- `crates/sim-render/src/presentation.rs`, `lib.rs`
  - RendererSet forwarding, initial Drive tuning application, reset/apply
    tuning, and XR sync.

## Dev controls

Open the dev drawer with `\` and expand **Terrain -> Painterly**:

- **Variety**: 0–1.5, default 0.9.
- **Paint mix**: 0–1, default 0.45.

- `paintMix = 0`: texture-only terrain.
- `paintMix = 0.45`: stronger painterly variation while retaining texture.
- `paintMix = 1`: palette-tinted terrain with texture detail/saturation kept.

## Verification

| Command | Result |
|---|---|
| `cargo test -p sim-render` | Pass |
| `cargo clippy -p sim-render --all-targets -- -D warnings` | Pass |
| `cargo check -p sim-render --target wasm32-unknown-unknown --features xr-external` | Pass |
| `npm --prefix web run build:viewer` | Pass |
| Full workspace gate | Pass |
| Full viewer suite | 124 passed, 1 skipped |
| Dev menu | Terrain / Painterly sliders present and live |
| Vite page | Ready, no errors |

The committed grass-spike batch already passed the full workspace gate and full
viewer suite before this branch was created.

## Findings

- `paintMix = 0` preserves the committed texture look.
- `paintMix = 0.45` shows stronger colour/dry variation while keeping texture
  detail.
- `paintMix = 1` remains textured and saturated; it is a hue/tone grade rather
  than a flat palette replacement.
- The palette is close to the current Lapster greens, with wider dark/bright
  separation and a restrained ochre.
- The mask channels cost no extra texture memory; the shader still samples the
  terrain mask once.

## Risks

- 8-bit mask channels can band at high `variety`; the existing world-space
  noise helps break it up.
- The fixed anisotropic stroke direction is world-aligned, not track-aligned;
  this is deliberate to avoid mowing stripes.
- `paintMix = 1` may need a stronger palette or more texture luminance detail
  before it reads as painterly rather than flat.
- No Chromebook frame-time measurement yet.

## Open questions

1. Is the default 0.45 / 0.9 contrast right?
2. Is the palette-dominant end now textured enough?
3. Is the world-space stroke direction acceptable, or should it be removed
   entirely for a softer wash?
4. Should the dev sliders persist as part of the default tuning or reset to
   the committed look?


## Sign-off

Spike sign-off

- Spike: `spike/terrain-painterly`
- Commit: `c5af9cf`
- Interfaces tested: runtime terrain mask channels, `track.wgsl` painterly blend, `Terrain / Painterly` tuning schema, dev-menu live sliders.
- Decision: `test` — push the spike branch for dev preview and Chromebook evaluation. Not a merge or promotion.
- Verification: workspace fmt/clippy/tests, wasm check, web unit tests, full viewer suite (124 passed, 1 skipped), and interactive slider checks passed.
- Known limits: hand-tuned palette, fixed world-space stroke direction, no measured Chromebook frame time.
