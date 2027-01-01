# 2013 Renault Clio Cup — Road Car Fixture

Road/race-inspired fixture modelled on the 2013 Renault Clio Cup. The model is
used for the road category and is paintable in the garage. The drivetrain is
front-wheel drive (`--drive-layout front`).

## Attribution

- **Title:** 2013 Renault Clio Cup
- **Author:** OUTPISTON
- **Source:** https://sketchfab.com/3d-models/2013-renault-clio-cup-38f1a83283c141dca7eee8aa13e5a3f2
- **License:** CC Attribution-NonCommercial-ShareAlike (CC BY-NC-SA)
- **License URL:** https://creativecommons.org/licenses/by-nc-sa/4.0/

Required credit line:

> 2013 Renault Clio Cup by OUTPISTON, CC BY-NC-SA, via Sketchfab.

CC BY-NC-SA is non-commercial: it does not imply commercial-use clearance.
Renault, Clio, and Clio Cup are trademarks of their respective owners.
Lapster does not imply manufacturer affiliation.

- **Source archive:** untracked repo-root `car_models/2013-renault-clio-cup.zip`
  (sha256 `4ad5b034c17b761fcd355ab018d03dea39300a5f9596e887ca2490065d565a83`).
- **Source GLB inside archive:** `source/2013 Renault Clio Cup.glb`
  (sha256 `017db1901c9b22231bf5627339dc9d3fd30d8f176f191ec2c72aef5ca254b60c`).

## Files

- `renault-clio-cup.glb`: fixture GLB extracted from the source archive.
  sha256 `6ad168197aa5f3845d04780d76ba1d78054cfaac75c9f9ccaa9613d41c442614`.
  Fixture normalization:
  - the exterior paint material (`Vehicle_Exterior_mm_ext`) had its
    base-colour texture removed and its `baseColorFactor` set to paint red
    `[0.42, 0.015, 0.015, 1.0]`, matching the Skort/Mercedes convention so the
    no-texture bake produces red paint vertices and the garage treats the body
    as recolorable;
  - the four corner `LOD_A_WHEEL_mm_wheel*` nodes already contain the rim,
    rotor, tyre, and misc primitives; the importer bakes them as the four road
    wheels. Left-side corner nodes use a negative-determinant transform
    (`[-s, s, s]` scale), so the importer flips triangle winding for
    negative-determinant matrices while preserving transformed normals;
  - `LOD_A_STEERING_WHEEL_mm_cab` is skipped by the importer; the shared sports
    steering wheel is embedded and placed by the calibration below.
- `setup.json`: road/race-tuned `lapster/setup@1` `CarTuning` override.
- `calibration.json`: Car Calibration export with cockpit/bonnet camera shots,
  dash dial offsets, collision box, and steering-wheel placement.
- `renault-clio-cup.sima`: baked pack used by the road fixture.

## Pack

- ID: `renault-clio-cup`
- Category: `road`
- Differential manifest hint: `0.60` (LSD)
- Drivetrain layout: `front` (FWD)
- SHA-256: `400b374f9ec975b9b654eebc013a334bc2932ab62787bf7637039097528f1871`
- Byte size: 3,957,988 bytes.
- Schema: 4
- 33,895 vertices, 30,389 triangles, 9 materials, 2 textures, 12 draw calls.
- Body, separate `body_lights` mesh (static non-lens `_mm_lights` nodes on the
  baked lights atlas), separate `body_lens`/`body_lens_2`/`body_lens_3` meshes
  (textured `_mm_windows` lens cluster including the `TAILLIGHT_LENS_BOOT`
  strip on the `car_windows` atlas, textured `BODY_mm_lights` main cluster
  geometry on the baked lights atlas, plus untextured high-mounted
  `BRAKES_BOOT_mm_lights` stop lamp and per-side `BRAKES_{LEFT,RIGHT}_mm_lights`
  brake lamps), separate
  vertex-coloured `body_cabin` mesh (interior and `_CAB` door trims, using the
  `imported_cabin` material), semi-transparent `body_glass` mesh (dark windows
  plus light-tinted headlight lens covers), four road wheels, and the shared
  `steering_wheel` mesh using the single vertex-coloured
  `imported_steering_wheel` material.
- Side lens nodes (`TAILLIGHT_LENS_{LEFT,RIGHT}_mm_windows`,
  `TAILLIGHT_LENS_BOOT_mm_windows`) are split into textured `body_lens`,
  keeping their `car_windows` material, atlas texture, UVs, and red/teal lens
  vertex colours. Headlight lens nodes (`HEADLIGHT_LENS_{LEFT,RIGHT}_mm_windows`)
  use the same textured `car_windows` material, but route into `body_glass`
  with the light headlight lens tint (`[0.35, 0.38, 0.40]`) instead of dark
  window glass or `body_lens`, like the clear headlight covers on the
  S2000/Lotus. The boot-lid
  `TAILLIGHT_LENS_BOOT_mm_windows` strip is an inner rear light-cluster lens
  strip (two pieces at x≈±0.4..0.6), so its red and teal colours route into
  `body_lens` for the renderer's brake/reverse split instead of staying
  static. `BODY_mm_lights` main lamp-cluster geometry (including the
  side-cluster dark-grey strip and surrounding inner light parts, 34 triangles
  per side in the rear cluster box, with neutral-grey reverse-classifiable and
  dark-red brake-classifiable lights-atlas colours) is split into textured
  `body_lens_2` on the baked lights atlas so the renderer's lens heuristics
  split those reverse/brake triangles while non-rear geometry stays visible.
  The high-mounted `BRAKES_BOOT_mm_lights` stop lamp and per-side
  `BRAKES_{LEFT,RIGHT}_mm_lights` brake lamps are split into untextured
  `body_lens_3` with opaque red vertex colours (`[0.45, 0.04, 0.02]`),
  restoring the high brake light and lighting more of the rear cluster. Other
  non-lens `_mm_lights` nodes (`BOOT_mm_lights`, `FRONTBUMPER_mm_lights`,
  `REARBUMPER_mm_lights`, `MIRROR_*_mm_lights`) stay in `body_lights` on the
  baked lights atlas.
  Both atlases are baked as real textures (512 max) and sampled source vertex
  colours are preserved, so brake/reverse splitting acts on the lens clusters
  and brake lamps, and body paint recolouring cannot overwrite light colours.
  The material-aware importer keeps textured `_mm_windows` taillight lens nodes
  in `body_lens` while routing windows-material headlight lens nodes into
  light-tinted `body_glass`.
- Window nodes (`LOD_A_GLASS_*_mm_windows`) are split into `body_glass` with
  the standard dark glass appearance. `LOD_A_GLASS_FRONT_mm_ext` uses the
  exterior paint material (`mm_ext`) and is a painted roof/windscreen header
  strip, not window glass; the importer keeps exterior paint materials out of
  `body_glass` so it stays in the body. `MIRROR_GLASS` nodes stay opaque body
  geometry so they remain visible in cockpit view.
- Paintable: the `body` mesh is vertex-coloured with no base-colour texture,
  and at least 20% of its vertices are red-dominant paint vertices, satisfying
  the renderer's `is_recolorable` rule.

## Scale

The source GLB is already real scale (bounds ~4.09 m long, ~1.73 m body width,
~1.47 m high) so the fixture bakes at scale `1.0` without `--scale`. Baked
dimensions: 2.5955 m wheelbase, 1.6917 m front/rear track, ~0.306 m front and
~0.324 m rear wheel radius, four wheels at ~0.846 m half-track. Pack front is
`-Z` and left wheels are negative X. Bounds:
`[-0.9718, 0.0001, -2.0555]..[0.9718, 1.4707, 2.0371]`.

## Calibration notes

The baked `calibration.json` sets the cockpit and bonnet camera shots, lowers
the speed/rpm/gear dash dial offsets by 0.20 m, tightens the collision box to
`half_width` 0.9918 m and `half_length` 2.0663 m, and places the shared
steering wheel at car-local `[-0.35, 0.88, -0.26]` with `-18°` rake about X and
unit scale.

## Physics summary

- 1,060 kg mass, inertia `[520, 1120, 380]`, CG `[0.0, 0.45, -0.20]`
  (~62/38 front/rear distribution on the 2.5955 m wheelbase).
- Front suspension: travel 0.09 m, spring 65,000 N/m, bump 8,500, rebound
  10,500, anti-roll 26,000.
- Rear suspension: travel 0.09 m, spring 55,000 N/m, bump 7,500, rebound
  9,500, anti-roll 18,000.
- Front tyre friction scale 1.18, relaxation 0.26 m; rear friction scale 1.15,
  relaxation 0.28 m; peak slip ratio 0.10.
- 2.0 L inline-4: 1,000 rpm idle, 8,000 rpm redline, ~215 Nm peak near
  5,500 rpm and ~190 Nm near 7,500 rpm (~200 hp peak near 7,500 rpm).
- Six-speed manual gearbox `[3.36, 2.10, 1.57, 1.24, 1.00, 0.83]`, 4.25 final
  drive, 0.60 LSD.
- Front-wheel drive (front wheels driven); brakes 3,000 front / 1,600 rear;
  0.62 rad steering lock; Cd 0.35 with 1.85 m² frontal area.

## Rebuild

```bash
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/renault-clio-cup/renault-clio-cup.glb \
  fixtures/cars/renault-clio-cup/renault-clio-cup.sima \
  --id renault-clio-cup \
  --setup fixtures/cars/renault-clio-cup/setup.json --category road \
  --drive-layout front \
  --calibration fixtures/cars/renault-clio-cup/calibration.json
```

Validate and inspect:

```bash
cargo run -p asset-compiler -- inspect fixtures/cars/renault-clio-cup/renault-clio-cup.sima
cargo run -p asset-compiler -- validate fixtures/cars/renault-clio-cup/renault-clio-cup.sima
```
