# Mazda RX-7 — Default Demo Car

## Attribution

- **Title:** Mazda RX-7
- **Creator:** IvOfficial
- **Source:** https://poly.pizza/m/SnIoWlh7S2
- **License:** Creative Commons Attribution 3.0 Unported (CC BY 3.0)
- **License URL:** https://creativecommons.org/licenses/by/3.0/
- **Downloaded:** 2026-10-23

Required credit line:

> Mazda RX-7 by IvOfficial, CC BY 3.0, via Poly Pizza.

CC BY covers copyright only. Mazda and RX-7 are trademarks of their respective owners. The
import removes the source `Logos` mesh; do not imply Mazda affiliation.

## Files

- `mazda-rx7.glb`: source model.
- `calibration.json`: per-car `CarCalibration` visual overrides exported by the Car
  Calibration tool and baked into the pack manifest.
- `mazda-rx7.sima`: baked pack used by the garage and drive demos.

Rebuild the pack:

```bash
cargo run -p asset-compiler -- bake-glb fixtures/cars/mazda-rx7/mazda-rx7.glb \
  --category road --calibration fixtures/cars/mazda-rx7/calibration.json
```

The import applies node transforms, rotates the car to `-Z` forward, extracts four wheels,
removes logo geometry, splits glass into a 32% alpha mesh, bakes the palette texture into
vertex colours, and applies an FD3S rear-wheel-drive physics baseline.

## Physics baseline

- 1,270 kg, 2.425 m wheelbase, 1.46 m track.
- 314 Nm peak torque, 276 hp, 8,000 rpm redline.
- Six-speed gearbox, 4.1 final drive.
- Cd 0.29, 1.85 m² frontal area.
- Rear tire grip bias and a softer rear anti-roll bar to reduce power oversteer.
- Stiffer bump/rebound damping and low-speed roll/pitch/yaw damping to reduce rocking when
  braking to a stop while steering.
- Estimated CG, inertia, spring/damper, anti-roll, and tire-relaxation values; not an AC
  `.ini` import.

## Geometry

- 37,140 vertices, 19,926 triangles, 4 materials, 0 textures, 7 draw calls.
- Body: 4,898 triangles; wheels: 4 × 3,294; exhaust: 248; shared steering
  wheel: 1,604 triangles.
- Includes the shared sports steering wheel mesh (`steering_wheel`),
  vertex-coloured from the source materials using the single
  `imported_steering_wheel` material; its placement is calibrated in
  `calibration.json`; no bespoke interior geometry.

## Calibration

`calibration.json` is baked into `AssetManifest.calibration` and folded into
the pack's `source_hash`. It sets the cockpit and bonnet camera shots, keeps the
synthetic dial offsets at zero, defines the planar XZ collision box
(`half_width` 0.9167 m, `half_length` 2.1799 m, centre `x` 0.0024 m, `z`
0.0052 m), and places the shared steering wheel at `[-0.35, 0.85, -0.15]` m
with `[-18, 0, 0]` degree XYZ rotation and uniform scale `1.0`.
