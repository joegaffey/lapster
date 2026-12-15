# Skort — Road Car Fixture

Skort is a fictional name for the Mk 2 Escort-inspired road car used by the
garage and drive fixtures. It is not affiliated with, endorsed by, or
sponsored by Ford; any resemblance to a Ford Escort is nominal only.

## Source

- **Source:** Car Model Workbench, latest exported version
  `v_1796909202435_469e79d1` (`/home/joe/code/car-model-workbench/.data/versions/v_1796909202435_469e79d1.glb`).
- **`skort.glb` sha256:** `6c8b813a89c3c2c63f721f9ef6f65f257e962adaed6eae886e803d247bcb5d91`

## Files

- `skort.glb`: source model copied verbatim from Car Model Workbench.
- `setup.json`: race-tuned `lapster/setup@1` `CarTuning` override.
- `skort.sima`: baked pack used by the garage and drive fixtures.

## Scale

The workbench export is a 0.946 m miniature. Baking at `--scale 4.2` yields a
~3.97 m long car, matching a compact rally-derived road car and giving a
2.318 m wheelbase, ~1.604 m track, and 0.345 m wheel radius. The `--scale`
flag uniformly scales the visual geometry, wheel centres/radii/widths, bounds,
and the GLB-derived physics dimensions.

## Model stats

Before bake: 33 parts, 4 wheels, 10,862 triangles, 14,600 vertices. The import
splits the `glass` and `glass_mirror` nodes into a semi-transparent
`body_glass` mesh and resolves wheel centres from the mesh-at-origin geometry.

## Physics summary

- 900 kg mass, inertia `[420, 1050, 350]`, CG `[0.0, 0.33, -0.30]`.
- 2.318 m wheelbase, ~1.604 m track, ~0.345 m wheel radius.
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

## Rebuild

```bash
cargo run -p asset-compiler -- bake-glb fixtures/cars/skort/skort.glb \
  fixtures/cars/skort/skort.sima --id skort \
  --setup fixtures/cars/skort/setup.json --category road --scale 4.2
```
