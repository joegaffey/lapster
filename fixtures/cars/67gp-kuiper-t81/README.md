# Kuiper T81 — Speed Dreams car

Textured Speed Dreams 67GP car prepared for Lapster.

## Attribution

- **Title:** Kuiper T81
- **Author:** Copyright 2017 CHAD (readme); XML copyright (C) 2018 C Phillips.
- **Source:** https://forge.a-lec.org/speed-dreams/67gp-kuiper-t81
- **Source commit:** `141cc7a922238b3772c15dc4bfbd7d4eb4872f2d`
- **License:** Free Art License 1.3 (FAL 1.3)
- **License URL:** https://artlibre.org/licence/lal/en/
- **Source fixture:** `fixtures/sources/cars/67gp-kuiper-t81/`

Required credit line:

> Kuiper T81 by CHAD and C Phillips, Free Art License 1.3, via Speed Dreams.

Kuiper and related marks belong to their respective owners. Lapster does not imply manufacturer affiliation.

## Files

- `calibration.json`: per-car `CarCalibration` visual overrides exported by the
  Car Calibration tool and baked into the pack manifest.
- `67gp-kuiper-t81.sima`: baked pack.
- Source files are tracked separately in `fixtures/sources/cars/67gp-kuiper-t81/`.

## Pack

- SHA-256: `cb6ec5d984a8a8ac828676029fd1818889da5e78e66564a2afba4059153da15d`
- Byte size: 5,399,868 bytes.
- ID: `67gp-kuiper-t81`
- Schema: 4
- 10,299 vertices, 18,662 triangles, 4 materials,
  2 textures, 7 draw calls, 7 meshes.
- Textured body, glass, and a single wheel model reused at all four corners.
  Body glass nodes use the shared transparent `Glass` material.
- Includes the shared sports steering wheel mesh (`steering_wheel`),
  vertex-coloured from the source materials using the single
  `imported_steering_wheel` material; its placement is calibrated in
  `calibration.json`.
- Source XML mapped into runtime physics: 690 kg, 0.225 m CG height, 42/58 weight distribution, 42-point torque curve (1,000 rpm idle, 10,000 rpm redline), five-speed RWD gearbox (2.66 / 1.78 / 1.35 / 1.01 / 0.87) with a 3.73 final drive, 30° steering lock, 35/19 kN/m spring rates, 30/10 kN/m anti-roll bars, 0.56 brake bias, tire mu 1.2, and aerodynamic coefficients.
- 2.48 m wheelbase, 1.46 m front track, and
  1.48 m rear track. Front/rear wheel radii are
  0.3101/0.3309 m; initial body lift is 0.057 m
  (body lift not calibrated).

## Calibration

`calibration.json` is baked into `AssetManifest.calibration` and folded into
the pack's `source_hash`. It sets the cockpit and bonnet camera shots, offsets
the RPM dial (`[0, -0.15, -0.21]` m), defines the planar XZ collision box
(`half_width` 0.9370 m, `half_length` 1.8247 m, centre `x` ~0 m, `z` 0 m), and
places the shared steering wheel at `[0, 0.46, -0.37]` m with `[-18, 0, 0]`
degree XYZ rotation and uniform scale `0.9`.

## Rebuild

Install the tools described in `tools/speed-dreams/README.md`, then:

The script's final `asset-compiler bake-glb` step receives the calibration file
as the third argument:

```bash
tools/speed-dreams/build-car.sh \
  fixtures/sources/cars/67gp-kuiper-t81 \
  fixtures/cars/67gp-kuiper-t81/67gp-kuiper-t81.sima \
  fixtures/cars/67gp-kuiper-t81/calibration.json
```

Validate:

```bash
cargo run -p asset-compiler -- inspect fixtures/cars/67gp-kuiper-t81/67gp-kuiper-t81.sima
cargo run -p asset-compiler -- validate fixtures/cars/67gp-kuiper-t81/67gp-kuiper-t81.sima
```

See [`docs/speed-dreams-pipeline.md`](../../../docs/speed-dreams-pipeline.md) for
the full import process, assumptions, and remaining work.
