# 2015 Lotus 3-Eleven — Road Car Fixture

Road/sport fixture modelled on the 2015 Lotus 3-Eleven. The model is used for
the road category and is paintable in the garage.

## Attribution

- **Title:** 2015 Lotus 3 Eleven
- **Author:** OUTPISTON
- **Source:** https://sketchfab.com/3d-models/2015-lotus-3-eleven-d63c1150da8e45f88e526c99cc889bfd
- **License:** CC Attribution-NonCommercial-ShareAlike (CC BY-NC-SA)
- **License URL:** https://creativecommons.org/licenses/by-nc-sa/4.0/

Required credit line:

> 2015 Lotus 3 Eleven by OUTPISTON, CC BY-NC-SA, via Sketchfab.

CC BY-NC-SA is non-commercial: it does not imply commercial-use clearance.
Lotus and 3-Eleven are trademarks of their respective owners. Lapster does not
imply manufacturer affiliation.

- **Source archive:** untracked repo-root `car_models/2015-lotus-3-eleven.zip`
  (sha256 `70417b8aeae777382afad37e784139fc2999769866fc688587926a7d1fda26a0`).
- **Source GLB inside archive:** `source/2015 Lotus 3 Eleven.glb`
  (sha256 `b15b5140c76f64e0fbe166c6925413b471c2f99062580d180f1664eb4a369f37`).

## Files

- `lotus-3-eleven.glb`: fixture GLB extracted from the source archive.
  sha256 `22253170cac69a15887f0d2273e12cdda411e5fa47bce6691843c1ea7341877e`.
  Fixture normalization:
  - the exterior paint material (`Vehicle_Exterior_mm_ext`) had its
    base-colour texture removed and its `baseColorFactor` set to paint red
    `[0.42, 0.015, 0.015, 1.0]`, matching the Skort/Mercedes convention so the
    no-texture bake produces red paint vertices and the garage treats the body
    as recolorable;
  - the four corner nodes are named `LOD_A_ROTOR_mm_rotor*` but hold the full
    wheel + tyre + rotor + misc assembly (their meshes carry the `_mm_wheel`
    material). The importer recognizes a mesh with a `_mm_wheel` material as a
    full road wheel, so the fixture bakes exactly four road wheels without a
    node rename. Left-side corner nodes use a negative-determinant transform
    (`[-s, s, s]` scale), so the importer flips triangle winding for
    negative-determinant matrices while preserving transformed normals;
  - `LOD_A_STEERING_WHEEL_mm_cab` is skipped by the importer; the shared sports
    steering wheel is embedded with the fallback placement.
- `setup.json`: road/sport-tuned `lapster/setup@1` `CarTuning` override.
- `calibration.json`: per-car `CarCalibration` visual overrides exported by the
  Car Calibration tool and baked into the pack manifest.
- `lotus-3-eleven.sima`: baked pack used by the road fixture.

## Pack

- ID: `lotus-3-eleven`
- Category: `road`
- Differential manifest hint: `0.35` (LSD)
- Drivetrain layout: `rear` (RWD)
- SHA-256: `5424b1d0b445cad1ac2e32c9a5bcfcf47e2df596755e26de6a64e9e7ce42b803`
- Byte size: 7,107,600 bytes.
- Schema: 4
- 31,273 vertices, 30,723 triangles, 8 materials, 2 textures, 11 draw calls.
- Body, separate `body_lights` mesh (static `REARBUMPER_mm_lights` and
  `FRONTBUMPER_mm_lights`, using `imported_lights` with the baked source lights
  atlas and preserved UVs), separate `body_lens`/`body_lens_2` meshes
  (taillight lens `_mm_lights` nodes plus `BODY_mm_lights` main cluster
  geometry on `imported_lens` with the shared atlas texture, plus untextured
  per-side `BRAKES_LEFT`/`BRAKES_RIGHT` brake lamps on `imported_lens_2` with
  opaque red vertex colours), separate vertex-coloured `body_cabin` mesh (interior using
  the `imported_cabin` material), semi-transparent `body_glass` mesh, four road
  wheels, and the shared `steering_wheel` mesh using the single vertex-coloured
  `imported_steering_wheel` material.
- Taillight lens nodes (`TAILLIGHT_LENS_*_mm_lights`) and the
  `BODY_mm_lights` main lamp cluster are split into textured `body_lens` on
  the shared lights atlas so the renderer can split brake/reverse triangles;
  per-side `BRAKES_{LEFT,RIGHT}_mm_lights` lamps are split into untextured
  `body_lens_2` with opaque red vertex colours (`[0.45, 0.04, 0.02]`) so
  braking lights more of the rear cluster. Non-lens lights nodes
  (`FRONTBUMPER_mm_lights`, `REARBUMPER_mm_lights`) stay static in
  `body_lights`. The source lights atlas is baked as one real texture (512 max)
  referenced by both textured materials, while sampled source vertex colours
  are kept in the mesh buffers so brake/reverse splitting acts on the full
  lens clusters.
- Window node (`LOD_A_GLASS_FRONT_mm_windows`) keeps the standard dark glass
  appearance in `body_glass`. Clear headlight lens covers
  (`LOD_A_HEADLIGHT_LENS_*_mm_windows`, kept on the blank
  `Vehicle_Exterior_mm_windows` source material with no base-colour texture)
  also join `body_glass` with a clear/light lens tint. `MIRROR_GLASS` nodes
  stay opaque body geometry so they remain visible in cockpit view.
- Paintable: the `body` mesh is vertex-coloured with no base-colour texture,
  and at least 20% of its vertices are red-dominant paint vertices, satisfying
  the renderer's `is_recolorable` rule.

## Scale

The source GLB is already real scale (bounds ~4.23 m long, ~1.88 m wide,
~1.22 m high) so the fixture bakes at scale `1.0` without `--scale`. Baked
dimensions: 2.4151 m wheelbase, 1.7920 m front / 1.8658 m rear track, ~0.310 m
front and ~0.319 m rear wheel radius, four wheels at ~0.896 m front and
~0.933 m rear half-track. Pack front is `-Z` and left wheels are negative X.
Bounds: `[-0.9387, 0.0001, -2.1134]..[0.9387, 1.2233, 2.1135]`.

## Physics summary

- 900 kg mass, inertia `[420, 900, 320]`, CG `[0.0, 0.39, 0.195]`
  (~45/55 front/rear distribution on the 2.4151 m wheelbase).
- Front suspension: travel 0.08 m, spring 52,000 N/m, bump 7,000, rebound
  8,500, anti-roll 22,000.
- Rear suspension: travel 0.09 m, spring 62,000 N/m, bump 8,000, rebound
  9,500, anti-roll 18,000.
- Front tyre friction scale 1.12, relaxation 0.27 m; rear friction scale 1.16,
  relaxation 0.25 m; peak slip ratio 0.11.
- Supercharged 3.5 L V6: 1,000 rpm idle, 7,500 rpm redline, ~410 Nm peak near
  5,000 rpm and ~420 Nm near 7,000 rpm (~410 hp peak near 7,000 rpm).
- Six-speed manual gearbox `[3.36, 2.09, 1.48, 1.14, 0.92, 0.78]`, 3.73 final
  drive, 0.35 LSD.
- Rear-wheel drive (rear wheels driven); brakes 3,200 front / 1,800 rear;
  0.55 rad steering lock; Cd 0.40 with 1.80 m² frontal area.

## Rebuild

```bash
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/lotus-3-eleven/lotus-3-eleven.glb \
  fixtures/cars/lotus-3-eleven/lotus-3-eleven.sima \
  --id lotus-3-eleven \
  --setup fixtures/cars/lotus-3-eleven/setup.json --category road \
  --calibration fixtures/cars/lotus-3-eleven/calibration.json
```

Validate and inspect:

```bash
cargo run -p asset-compiler -- inspect fixtures/cars/lotus-3-eleven/lotus-3-eleven.sima
cargo run -p asset-compiler -- validate fixtures/cars/lotus-3-eleven/lotus-3-eleven.sima
```

## Calibration notes

`calibration.json` is baked into `AssetManifest.calibration` and folded into
the pack's `source_hash`. It sets the cockpit camera eye `[-0.24, 0.97, 0.25]`
targeting `[-0.21, 1, -20]`, the bonnet camera eye `[0, 1.16, -0.14]`
targeting `[0, 1.05, -20]`, both with `fov_y` 1.0; shifts the dash dials
(`speed` `[0.105, -0.18, -0.135]`, `rpm` `[0.165, -0.19, -0.17]`, `gear`
`[-0.01, -0.19, -0.175]`), defines the planar XZ collision box (`half_width`
0.9587 m, `half_length` 2.1334 m, centre `x` ~0, `z` ~0.00005 m), and places
the shared steering wheel at `[-0.25, 0.73, -0.19]` m with `[-18, 0, 0]`
degree XYZ rotation and uniform scale `0.9`.
