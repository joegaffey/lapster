# Skort — Road Car Fixture

Skort is a fictional name for the Mk 2 Escort-inspired road car used by the
garage and drive fixtures. It is not affiliated with, endorsed by, or
sponsored by Ford; any resemblance to a Ford Escort is nominal only.

## Source

- **Source:** Car Model Workbench, latest exported version
  `v_1797536939537_483ddc1f` (`/home/joe/code/car-model-workbench/.data/versions/v_1797536939537_483ddc1f.glb`).
- **`skort.glb` sha256:** `05a371132b3420d30a7628ef57fef0324912323bb397f06bdd62951e5d89b3ba`

## Files

- `skort.glb`: source model from Car Model Workbench; geometry, scene, buffers,
  meshes, and transforms are preserved from the export, with material
  `baseColorFactor` values normalized for vertex-paint classification.
- `setup.json`: race-tuned `lapster/setup@1` `CarTuning` override.
- `calibration.json`: per-car `CarCalibration` visual overrides exported by the
  Car Calibration tool and baked into the pack manifest.
- `skort.sima`: baked pack used by the garage and drive fixtures.

## Scale

The workbench export is a 0.946 m miniature. Baking at `--scale 4.2` was too
big compared with the other road cars (~3.97 m long), so the fixture bakes at
`--scale 3.6`: ~3.40 m long (1.72 m wide, 1.31 m high), giving a 1.987 m
wheelbase, ~1.375 m track, and 0.296 m wheel radius, matching the compact
road-car footprint used by the other fixtures. The `--scale` flag uniformly
scales the visual geometry, wheel centres/radii/widths, bounds, and the
GLB-derived physics dimensions.

## Material normalization

The fixture GLB normalizes the base colours the importer turns into vertex
colours: `Body_+X` / `Body_-X` are paint red `[0.42, 0.015, 0.015, 1]` so the
body is recolorable in the garage paint picker, `rear_light` /
`rear_light_mirror` are orange-red `[0.84, 0.06, 0.03, 1]` so the renderer
splits them out as rear/brake lights before recolouring, and the four wheel
materials are dark `[0.012, 0.012, 0.014, 1]`. All other materials are
unchanged.

## Model stats

Before bake: 37 parts, 4 wheels, 10,804 triangles, 14,464 vertices. The import
splits the `glass` and `glass_mirror` nodes into a semi-transparent
`body_glass` mesh and resolves wheel centres from the mesh-at-origin geometry.

## Physics summary

- 900 kg mass, inertia `[420, 1050, 350]`, CG `[0.0, 0.33, -0.26]`.
- 1.987 m wheelbase (~1.152 m front axle, ~0.835 m rear axle), ~1.375 m
  track, ~0.296 m wheel radius.
- Front suspension: travel 0.09 m, spring 85,000 N/m, bump 9,500, rebound
  12,500, anti-roll 22,000.
- Rear suspension: travel 0.10 m, spring 70,000 N/m, bump 8,500, rebound
  11,000, anti-roll 14,000.
- Front tyre friction scale 1.32, relaxation 0.26 m; rear tyre friction scale
  1.34, relaxation 0.28 m; peak slip ratio 0.11.
- 1,100 rpm idle, 8,500 rpm redline, peak 268 Nm at 6,000 rpm.
- Five-speed gearbox `[2.56, 1.75, 1.32, 1.0, 0.82]`, 4.44 final drive,
  0.55 differential.
- Brakes 3,000 front / 1,800 rear, 0.62 rad max steering angle, Cd 0.42,
  1.85 m² frontal area.

## Calibration

`calibration.json` is baked into `AssetManifest.calibration` and folded into
the pack's `source_hash`. Explicit values replace the renderer/physics
heuristics:

- `cockpit_camera` / `bonnet_camera`: car-local `eye`, `target`, and `fov_y`
  shots for the cockpit and bonnet cameras, replacing the derived camera shots.
- `dash`: per-dial `speed`, `rpm`, and `gear` translation offsets, all zero
  for Skort, replacing the hardcoded dial fallback.
- `collision_box`: planar XZ `half_width`, `half_length`, `center_x`, and
  `center_z`; this is the effective box directly and replaces the visual
  AABB + skin fallback.

## Rebuild

```bash
cargo run -p asset-compiler -- bake-glb fixtures/cars/skort/skort.glb \
  fixtures/cars/skort/skort.sima --id skort \
  --setup fixtures/cars/skort/setup.json --category road --scale 3.6 \
  --calibration fixtures/cars/skort/calibration.json
```
