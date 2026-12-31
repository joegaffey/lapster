# 2009 Honda S2000 GT — Road Car Fixture

Road/sport fixture inspired by the 2009 Honda S2000 GT. The model is used for
the road category and is paintable in the garage.

## Attribution

- **Attribution / license:** pending (to be supplied by product owner). No
  author, license, or credit claim is inferred from the source archive.
- **Source archive:** untracked repo-root `car_models/2009-honda-s2000-gt.zip`
  (sha256 `f6005e2e9fe34fe676efa65b8bcb5993f5fd3609abcd301b96e1b5ed86ccdaad`).
- **Source GLB inside archive:** `source/2009 Honda S2000 GT.glb`
  (sha256 `523dd81dd7e51b88e0780136d23d3689a18c5236fa42a862dc915378d130bdb8`).

Honda and S2000 are trademarks of their respective owners. Lapster does not
imply manufacturer affiliation.

## Files

- `honda-s2000-gt.glb`: fixture GLB extracted from the source archive.
  sha256 `38d8a0802a52a19ecf16c8b8dbe162064de408d02524c3917554e56298dfd2df`.
  Fixture normalization:
  - the exterior paint material (`Vehicle_Exterior_mm_ext`) had its base-colour
    texture removed and its `baseColorFactor` set to paint red
    `[0.42, 0.015, 0.015, 1.0]`, matching the Skort/Mercedes convention so the
    no-texture bake produces red paint vertices and the garage treats the body
    as recolorable;
  - each `LOD_A_WHEEL` corner already contains multiple primitives (rim, misc,
    rotor, tyre) so no separate wheel-part merge is needed;
  - left wheel nodes carry a negative X scale (`[-1.0395, 1.0395, 1.0395]`);
    the importer flips triangle winding for negative-determinant matrices
    while preserving transformed normals.
- `setup.json`: road/sport-tuned `lapster/setup@1` `CarTuning` override.
- `calibration.json`: Car Calibration export with cockpit/bonnet camera shots,
  dash dial offsets, collision box, and steering-wheel placement.
- `honda-s2000-gt.sima`: baked pack used by the road fixture.

## Pack

- ID: `honda-s2000-gt`
- Category: `road`
- Differential manifest hint: `0.50` (LSD)
- SHA-256: `03ae8163754008d57852953ec4a3da4da393ba0de95b3c7a429300b0e0888439`
- Byte size: 2,599,540 bytes.
- Schema: 4
- 46,333 vertices, 46,415 triangles, 5 materials, 0 textures, 8 draw calls.
- Body, separate vertex-coloured `body_cabin` mesh (interior and `_CAB` door
  trims, using the `imported_cabin` material), semi-transparent `body_glass`
  mesh, four road wheels, and the shared `steering_wheel` mesh using the single
  vertex-coloured `imported_steering_wheel` material.
- Window nodes (`LOD_A_GLASS*_mm_windows`) are split into `body_glass` with the
  standard dark glass appearance; `MIRROR_GLASS` nodes stay opaque body
  geometry so they remain visible in cockpit view. Headlight and taillight
  lenses use `_mm_windows` node names without `GLASS` and stay opaque body
  geometry.
- Source `LOD_A_STEERING_WHEEL_mm_cab` is skipped by the importer; the shared
  sports steering wheel is embedded instead.
- Paintable: the `body` mesh is vertex-coloured with no base-colour texture,
  and at least 20% of its vertices are red-dominant paint vertices, satisfying
  the renderer's `is_recolorable` rule.

## Scale

The source GLB is already real scale (bounds ~4.08 m long, ~1.86 m wide,
~1.28 m high) so the fixture bakes at scale `1.0` without `--scale`. Baked
dimensions: 2.4083 m wheelbase, 1.6844 m front track, 1.7290 m rear track,
~0.3128 m wheel radius, wheels at ~0.842-0.864 m half-track. Pack front is
`-Z` and left wheels are negative X. Bounds:
`[-0.9302, 0.0014, -2.0412]..[0.9302, 1.2785, 2.0412]`.

## Calibration notes

The baked `calibration.json` sets the cockpit and bonnet camera shots, moves the
dash dial offsets to speed `[0, -0.115, 0.065]`, rpm
`[0, -0.105, 0.060]`, and gear `[-0.015, -0.125, 0.045]`, sets the collision box
to `half_width` 0.9502 m and `half_length` 2.0612 m (centred at `0, 0`), and
places the shared steering wheel at car-local `[-0.35, 0.76, -0.03]` with `-18°`
rake about X and unit scale.

## Physics summary

- 1,250 kg mass, inertia `[640, 1300, 450]`, CG `[0.0, 0.43, -0.05]`
  (~50/50 front/rear distribution around the near-centred axle midpoint).
- Front suspension: travel 0.10 m, spring 44,000 N/m, bump 6,500, rebound
  8,200, anti-roll 22,000.
- Rear suspension: travel 0.10 m, spring 38,000 N/m, bump 6,000, rebound
  7,600, anti-roll 15,000.
- Front tyre friction scale 1.12, relaxation 0.28 m; rear friction scale 1.10,
  relaxation 0.30 m; peak slip ratio 0.11.
- 2.2 L inline-4: 900 rpm idle, 8,300 rpm redline, ~220 Nm peak near
  6,500 rpm and ~237 hp peak near 7,800 rpm.
- Six-speed manual gearbox `[3.13, 2.12, 1.56, 1.24, 1.00, 0.83]`, 4.10 final
  drive, 0.50 LSD.
- Rear-wheel drive; brakes 3,000 front / 1,800 rear; 0.60 rad steering lock;
  Cd 0.32 with 1.85 m² frontal area.

## Rebuild

```bash
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/honda-s2000-gt/honda-s2000-gt.glb \
  fixtures/cars/honda-s2000-gt/honda-s2000-gt.sima \
  --id honda-s2000-gt \
  --setup fixtures/cars/honda-s2000-gt/setup.json --category road \
  --calibration fixtures/cars/honda-s2000-gt/calibration.json
```

Validate and inspect:

```bash
cargo run -p asset-compiler -- inspect fixtures/cars/honda-s2000-gt/honda-s2000-gt.sima
cargo run -p asset-compiler -- validate fixtures/cars/honda-s2000-gt/honda-s2000-gt.sima
```
