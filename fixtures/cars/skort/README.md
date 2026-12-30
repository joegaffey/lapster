# Skort — Road Car Fixture

Skort is a fictional name for the Mk 2 Escort-inspired road car used by the
garage and drive fixtures. It is not affiliated with, endorsed by, or
sponsored by Ford; any resemblance to a Ford Escort is nominal only.

## Source

- **Source:** Car Model Workbench, exported version
  `v_1797554599709_0245b712` ("Dashboard wider + raised beveled bottom",
  `/home/joe/code/car-model-workbench/.data/versions/v_1797554599709_0245b712.glb`,
  source sha256 `7cb258ce7d419c86c9a0f49343d91516ba4bf08faf6a64e7528d629c5a437101`).
- **`skort.glb` sha256:** `5cf4ea85869f92d1f2660092b66e67a351b2b4a360214c964d89d8649652dee8`

## Files

- `skort.glb`: source model from Car Model Workbench; geometry, scene, buffers,
  meshes, transforms, node/part names, and extras are preserved from the
  export, with material `baseColorFactor` values normalized for vertex-paint
  classification. The source dashboard now comes from the workbench model
  (`Dashboard_+X` / `Dashboard_-X`).
- `setup.json`: race-tuned `lapster/setup@1` `CarTuning` override.
- `calibration.json`: per-car `CarCalibration` visual overrides exported by the
  Car Calibration tool and baked into the pack manifest.
- `skort.sima`: baked pack used by the garage and drive fixtures. Includes
  the shared sports steering wheel mesh (`steering_wheel`) as one vertex-coloured
  mesh using the single `imported_steering_wheel` material.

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
materials are dark `[0.012, 0.012, 0.014, 1]`. The workbench `Dashboard` /
`Dashboard_mirror` materials are normalized to pure black
`[0.0, 0.0, 0.0, 1.0]` to match the removed synthetic cockpit cowl. All other
materials are unchanged. The importer splits nodes whose uppercase name
contains `DASHBOARD` into a separate `body_dashboard` mesh with its own
`imported_dashboard` material, preserving the black source vertex colours.
For Skort, the renderer skips its synthetic post-import dashboard cowl while
keeping the generated cockpit dials (the source `body_dashboard` remains
rendered); cars without `body_dashboard` keep the full synthetic fallback.

## Model stats

Before bake: 39 parts (including `Dashboard_+X` and `Dashboard_-X`), 4 wheels,
14,566 triangles, 25,750 vertices. The import splits the `glass` and
`glass_mirror` nodes into a semi-transparent `body_glass` mesh, splits the two
dashboard nodes into a separate `body_dashboard` mesh (3,762 triangles, 11,286
vertices), and resolves wheel centres from the mesh-at-origin geometry.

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
- `steering_wheel`: car-local `position`, `rotation_deg` (XYZ degrees applied
  `Rz * Ry * Rx`), and uniform `scale` for the shared wheel mesh. Skort is
  calibrated at `[-0.35, 0.87, -0.16]` m, rotation `[-18, 0, 0]` degrees, and
  uniform scale `0.84`. When omitted, the baked pack falls back to the
  cockpit-eye placement heuristic.

## Rebuild

```bash
cargo run -p asset-compiler -- bake-glb fixtures/cars/skort/skort.glb \
  fixtures/cars/skort/skort.sima --id skort \
  --setup fixtures/cars/skort/setup.json --category road --scale 3.6 \
  --calibration fixtures/cars/skort/calibration.json
```
