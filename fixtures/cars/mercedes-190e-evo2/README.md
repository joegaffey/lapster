# Mercedes-Benz 190E 2.5-16 Evolution II — Road Car Fixture

Road/sport fixture inspired by the 1990 Mercedes-Benz 190E 2.5-16 Evolution II.
The model is used for the road category and is paintable in the garage.

## Attribution

- **Title:** 1990 Mercedes-Benz 190E 2.5-16 Evolution II
- **Author:** OUTPISTON
- **Source:** https://sketchfab.com/3d-models/1990-mercedes-benz-190e-25-16-evolution-ii-2cb59dfa2f104d1385b184916a93ad6c
- **License:** CC Attribution-NonCommercial-ShareAlike (CC BY-NC-SA)
- **License URL:** https://creativecommons.org/licenses/by-nc-sa/4.0/

Required credit line:

> 1990 Mercedes-Benz 190E 2.5-16 Evolution II by OUTPISTON, CC BY-NC-SA, via
> Sketchfab.

CC BY-NC-SA is non-commercial: it does not imply commercial-use clearance.
Mercedes-Benz and 190E are trademarks of their respective owners. Lapster does
not imply manufacturer affiliation.

- **Source archive:** untracked repo-root
  `1990-mercedes-benz-190e-25-16-evolution-ii.zip`
  (sha256 `2f6ccc563b2b1a910b1f48750c1586b1ad7d0e9736ad106ed2d7bf7294f4ecb7`).
- **Source GLB inside archive:** `source/1990 Mercedes-Benz 190 Evo II.glb`
  (sha256 `6a0d6534336ed9ed39f9382b5c919b8764411f2163863bbffdac300ce5db4b24`).

## Files

- `mercedes-190e-evo2.glb`: fixture GLB extracted from the source archive.
  sha256 `03fb40444f7d7a52c869e04d5047cd7ea8dc0ab7041f582287b339848cd2d303`.
  Fixture normalization:
  - the exterior paint material's base-colour texture was removed and its
    `baseColorFactor` set to paint red `[0.42, 0.015, 0.015, 1.0]`, matching
    the Skort convention so the no-texture bake produces red paint vertices
    and the garage treats the body as recolorable (ADR-0018 vertex-paint path);
  - each corner's source `TYRE` and `ROTOR` mesh primitives were merged into
    its `LOD_A_WHEEL` node mesh so the baked wheel includes the tyre radius and
    rotates together with the rim; brake calipers remain static body geometry.
- `setup.json`: road/sport-tuned `lapster/setup@1` `CarTuning` override.
- `calibration.json`: per-car `CarCalibration` visual overrides exported by the
  Car Calibration tool and baked into the pack manifest.
- `mercedes-190e-evo2.sima`: baked pack used by the road fixture.
- Source archive GLB has embedded textures; the fixture bakes without
  `--textures` to keep the vertex-painted body recolorable, while the
  `_mm_lights` source atlas is baked as a real texture shared by
  `body_lights` and `body_lens` and the wheel rim/tyre/rotor/misc source
  images are baked into a shared `wheel_atlas` texture on `imported_wheel`.

## Pack

- ID: `mercedes-190e-evo2`
- Category: `road`
- Differential manifest hint: `0.25` (LSD)
- SHA-256: `7c2bb463e0c178e506517d5951f20344abff33ed6b7dd33eee05bdaa79b8c63d`
- Byte size: 7,265,332 bytes.
- Schema: 4
- 39,922 vertices, 38,133 triangles, 8 materials, 2 textures, 11 draw calls.
- Body, separate `body_lights` mesh (static non-lens `HOOD_mm_lights`, using
  `imported_lights` with the baked source lights atlas and preserved UVs),
  separate `body_lens`/`body_lens_2` meshes (textured lens source `_mm_lights`
  nodes plus `BODY_mm_lights` main cluster geometry on `imported_lens`, plus
  untextured per-side `BRAKES_LEFT`/`BRAKES_RIGHT` brake lamps on
  `imported_lens_2` with opaque red vertex colours), separate vertex-coloured `body_cabin` mesh (interior and `_CAB`
  door trims, using the `imported_cabin` material), semi-transparent
  `body_glass` mesh, four road wheels, and the shared `steering_wheel` mesh
  using the single vertex-coloured `imported_steering_wheel` material.
- Lens nodes (`HEADLIGHT_LENS_*`, `TAILLIGHT_LENS_*`) and the
  `BODY_mm_lights` main lamp cluster are split into textured `body_lens` on
  the shared lights atlas so the renderer can split brake/reverse triangles;
  per-side `BRAKES_{LEFT,RIGHT}_mm_lights` lamps are split into untextured
  `body_lens_2` with opaque red vertex colours (`[0.45, 0.04, 0.02]`) so
  braking lights more of the rear cluster. The only remaining non-lens lights
  node (`HOOD_mm_lights`) stays static in `body_lights`. The
  source lights atlas is baked as one real texture (512 max) referenced by
  both textured materials, while sampled source vertex colours are kept in
  the mesh buffers so brake/reverse splitting acts on the full lens clusters.
- `body_glass` uses the standard dark glass appearance: the source's
  non-standard bright/transmission glass material (`Material.005`) is baked
  with the standard `imported_glass` material (alpha 0.32) and standard glass
  vertex colour `[0.035, 0.045, 0.055]`.
- Side-mirror glass nodes (`LOD_A_MIRROR_GLASS_LEFT_mm_misc` /
  `LOD_A_MIRROR_GLASS_RIGHT_mm_misc`) are excluded from `body_glass` and baked
  as opaque body geometry so they stay visible when cockpit view dims the
  semi-transparent windscreen.
- Source `LOD_A_STEERING_WHEEL_mm_cab` is skipped by the importer; the shared
  sports steering wheel is embedded and its placement is calibrated in
  `calibration.json`.
- Paintable: the `body` mesh is vertex-coloured with no base-colour texture,
  and at least 20% of its vertices are red-dominant paint vertices, satisfying
  the renderer's `is_recolorable` rule.

## Calibration

`calibration.json` is baked into `AssetManifest.calibration` and folded into
the pack's `source_hash`. It sets the cockpit and bonnet camera shots, keeps the
synthetic dial offsets at zero, defines the planar XZ collision box
(`half_width` 0.9676 m, `half_length` 2.2437 m, centre `x` ~0 m, `z` ~0 m), and
places the shared steering wheel at `[-0.35, 0.85, -0.14]` m with
`[-18, 0, 0]` degree XYZ rotation and uniform scale `1.0`.

## Scale

The source GLB is already real scale (~2.22 m half-length, ~1.90 m bounds width
with mirrors, ~1.46 m height) so the fixture bakes at scale `1.0` without
`--scale`. Baked dimensions: 2.674 m wheelbase, 1.450 m front/rear track,
~0.313 m wheel radius, four wheels at ~0.725 m half-track. Pack front is `-Z`
and left wheels are negative X.

## Physics summary

- 1,340 kg mass, inertia `[690, 1370, 480]`, CG `[0.0, 0.35, -0.24]`
  (~54/46 front/rear distribution on the 2.674 m wheelbase).
- Front suspension: travel 0.10 m, spring 42,000 N/m, bump 6,500, rebound
  8,000, anti-roll 22,000.
- Rear suspension: travel 0.11 m, spring 36,000 N/m, bump 5,800, rebound
  7,200, anti-roll 12,000.
- Front tyre friction scale 1.12, relaxation 0.30 m; rear friction scale 1.10,
  relaxation 0.32 m; peak slip ratio 0.11.
- 2.5 L inline-4: 900 rpm idle, 7,500 rpm redline, ~245 Nm peak near 5,000 rpm
  and ~232 Nm near 7,200 rpm (~235 hp / 175 kW peak power near 7,200 rpm).
- Five-speed manual gearbox `[3.90, 2.32, 1.44, 1.00, 0.79]`, 3.27 final drive,
  0.25 LSD.
- Rear-wheel drive; brakes 3,200 front / 1,800 rear; 0.60 rad steering lock;
  Cd 0.34 with 1.95 m² frontal area.

## Rebuild

```bash
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.glb \
  fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.sima \
  --id mercedes-190e-evo2 \
  --setup fixtures/cars/mercedes-190e-evo2/setup.json --category road \
  --calibration fixtures/cars/mercedes-190e-evo2/calibration.json
```

Validate and inspect:

```bash
cargo run -p asset-compiler -- inspect fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.sima
cargo run -p asset-compiler -- validate fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.sima
```
