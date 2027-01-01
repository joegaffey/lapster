# 1967 Shelby GT500 — Road Car Fixture

Road/sport fixture inspired by the 1967 Shelby GT500. The model is used for
the road category and is paintable in the garage.

## Attribution

- **Title:** 1967 Shelby GT500
- **Author:** OUTPISTON
- **Source:** https://sketchfab.com/3d-models/1967-shelby-gt500-76b3235be395402bbcbae47615bc9c5a
- **License:** CC Attribution-NonCommercial-ShareAlike (CC BY-NC-SA)
- **License URL:** https://creativecommons.org/licenses/by-nc-sa/4.0/

Required credit line:

> 1967 Shelby GT500 by OUTPISTON, CC BY-NC-SA, via Sketchfab.

CC BY-NC-SA is non-commercial: it does not imply commercial-use clearance.
Shelby, Ford, and GT500 are trademarks of their respective owners. Lapster
does not imply manufacturer affiliation.

- **Source archive:** untracked repo-root `car_models/1967-shelby-gt500.zip`
  (sha256 `32f9baa6e6166f234671219d444094e5cb604a14aa844ec987deb1a453ddfdb1`).
- **Source GLB inside archive:** `source/1967 Shelby GT500.glb`
  (sha256 `73ee7b7e4fb6c46400d8421f082acb9823477a74d5cdb926e39d11301417843a`).

## Files

- `shelby-gt500.glb`: fixture GLB extracted from the source archive.
  sha256 `da8f4766cd58359da8d64aaf6603dd46b114e0f479d2563cef2e52f48afd0735`.
  Fixture normalization:
  - the exterior paint material (`Material`) had its base-colour texture
    removed and its `baseColorFactor` set to paint red
    `[0.42, 0.015, 0.015, 1.0]`, matching the Skort/Mercedes convention so the
    no-texture bake produces red paint vertices and the garage treats the body
    as recolorable;
  - the source keeps separate `LOD_A_WHEEL` (rim), `LOD_A_TYRE`, and
    `LOD_A_ROTOR` corner nodes sharing transforms. The GLB importer merges the
    `TYRE` and `ROTOR` geometry into the matching `WHEEL` node so the baked
    wheel radius and rotation include them; brake calipers remain static body
    geometry;
  - left-source corner nodes use a negative-determinant transform
    (`[-1, -1, -1]` scale); the importer flips triangle winding for
    negative-determinant matrices while preserving transformed normals;
  - the source steering-wheel assembly baked into `LOD_A_INTERIOR_mm_cab`
    (rim, spokes, hub, steering column and column stalks: the eight connected
    components near the source driver steering centre `[0.375, 0.839, 0.243]`,
    294 triangles and 239 vertices) was removed so only the shared sports
    steering wheel remains; the rest of the interior/dashboard is unchanged.
    The GLB was re-saved with glTF-Transform, compacting the removed geometry
    and dropping the already-unreferenced source paint texture.
- `setup.json`: road/sport-tuned `lapster/setup@1` `CarTuning` override.
- `calibration.json`: Car Calibration export with cockpit/bonnet camera shots,
  dash dial offsets, collision box, and steering-wheel placement.
- `shelby-gt500.sima`: baked pack used by the road fixture.

## Pack

- ID: `shelby-gt500`
- Category: `road`
- Differential manifest hint: `0.35` (LSD)
- SHA-256: `25f1c3ee7012821456ea92aa5d062c576f77463b51673dc487542a51fb6c10e5`
- Byte size: 4,403,000 bytes.
- Schema: 4
- 31,055 vertices, 28,713 triangles, 7 materials, 2 textures, 10 draw calls.
- Body, separate `body_lens`/`body_lens_2` meshes (textured lens source
  `_mm_lights` nodes plus `BODY_mm_lights` main cluster geometry on
  `imported_lens` with the baked source lights atlas and preserved UVs, plus
  untextured per-side `BRAKES_LEFT`/`BRAKES_RIGHT` brake lamps on
  `imported_lens_2` with opaque red vertex colours), separate vertex-coloured
  `body_cabin` mesh (interior and `_CAB`
  door trims with the source steering-wheel assembly removed, using the
  `imported_cabin` material), semi-transparent `body_glass` mesh, four road
  wheels, and the shared `steering_wheel` mesh using the single vertex-coloured
  `imported_steering_wheel` material.
- Lens nodes (`HEADLIGHT_LENS_*`, `TAILLIGHT_LENS_*`) and the
  `BODY_mm_lights` main lamp cluster are split into textured `body_lens` on
  the shared lights atlas so the renderer can split brake/reverse triangles;
  per-side `BRAKES_{LEFT,RIGHT}_mm_lights` lamps are split into untextured
  `body_lens_2` with opaque red vertex colours (`[0.45, 0.04, 0.02]`) so
  braking lights more of the rear cluster. The source has no other non-lens
  lights nodes, so no static `body_lights` mesh remains. The source lights
  atlas is baked as one real texture (512 max), while sampled source vertex
  colours are kept in the mesh buffers so brake/reverse splitting acts on the
  full lens clusters.
- Window nodes (`LOD_A_GLASS_*_mm_windows`) are split into `body_glass` with
  the standard dark glass appearance; `MIRROR_GLASS` nodes stay opaque body
  geometry so they remain visible in cockpit view.
- Paintable: the `body` mesh is vertex-coloured with no base-colour texture,
  and at least 20% of its vertices are red-dominant paint vertices, satisfying
  the renderer's `is_recolorable` rule.

## Scale

The source GLB is already real scale (bounds ~4.82 m long, ~1.79 m wide,
~1.36 m high) so the fixture bakes at scale `1.0` without `--scale`. Baked
dimensions: 2.7428 m wheelbase, 1.4182 m front/rear track, ~0.2993 m wheel
radius, wheels at ~0.709 m half-track. Pack front is `-Z` and left wheels are
negative X. Bounds: `[-0.8968, -0.0045, -2.4103]..[0.8968, 1.3529, 2.4086]`.

## Calibration notes

The baked `calibration.json` sets the cockpit and bonnet camera shots, moves the
dash dial offsets to speed `[-0.015, -0.065, -0.145]`, rpm
`[0.085, -0.08, -0.19]`, and gear `[-0.11, 0, -0.11]`, sets the collision box
to `half_width` 0.9168 m and `half_length` 2.4294 m (near-centred at
`center_x` `5.96e-8`, `center_z` `-0.00085`), and places the shared steering
wheel at car-local `[-0.35, 0.84, -0.23]` with `-18°` rake about X and unit
scale.

## Physics summary

- 1,760 kg mass, inertia `[980, 1880, 650]`, CG `[0.0, 0.50, -0.16]`
  (~55/45 front/rear distribution around the near-centred axle midpoint).
- Front suspension: travel 0.11 m, spring 32,000 N/m, bump 5,200, rebound
  6,800, anti-roll 16,000.
- Rear suspension: travel 0.12 m, spring 28,000 N/m, bump 4,800, rebound
  6,200, anti-roll 9,000.
- Front tyre friction scale 1.02, relaxation 0.34 m; rear friction scale 1.00,
  relaxation 0.36 m; peak slip ratio 0.12.
- 7.0 L V8: 750 rpm idle, 6,000 rpm redline, ~597 Nm peak near 3,200 rpm and
  ~335 hp peak near 4,600 rpm.
- Four-speed manual gearbox `[2.78, 1.93, 1.36, 1.00]`, 3.50 final drive,
  0.35 LSD.
- Rear-wheel drive; brakes 3,200 front / 1,800 rear; 0.60 rad steering lock;
  Cd 0.50 with 2.20 m² frontal area.

## Rebuild

```bash
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/shelby-gt500/shelby-gt500.glb \
  fixtures/cars/shelby-gt500/shelby-gt500.sima \
  --id shelby-gt500 \
  --setup fixtures/cars/shelby-gt500/setup.json --category road \
  --calibration fixtures/cars/shelby-gt500/calibration.json
```

Validate and inspect:

```bash
cargo run -p asset-compiler -- inspect fixtures/cars/shelby-gt500/shelby-gt500.sima
cargo run -p asset-compiler -- validate fixtures/cars/shelby-gt500/shelby-gt500.sima
```
