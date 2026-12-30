# Mango MS7 — Speed Dreams car

Textured Speed Dreams 67GP car prepared for Lapster.

## Attribution

- **Title:** Mango MS7
- **Author:** Copyright 2019 CHAD (readme); XML copyright (C) 2022 C Phillips.
- **Source:** https://forge.a-lec.org/speed-dreams/67gp-mango-ms7
- **Source commit:** `5ef9f5c3555a375d3002cc6fe55d40f1303d7e3d`
- **License:** Free Art License 1.3 (FAL 1.3)
- **License URL:** https://artlibre.org/licence/lal/en/
- **Source fixture:** `fixtures/sources/cars/67gp-mango-ms7/`

Required credit line:

> Mango MS7 by CHAD and C Phillips, Free Art License 1.3, via Speed Dreams.

Mango and related marks belong to their respective owners. Lapster does not imply manufacturer affiliation.

## Files

- `calibration.json`: per-car `CarCalibration` visual overrides exported by the
  Car Calibration tool and baked into the pack manifest.
- `67gp-mango-ms7.sima`: baked pack.
- Source files are tracked separately in `fixtures/sources/cars/67gp-mango-ms7/`.

## Pack

- SHA-256: `873355c8c4d8b6e51e161446d7ed4f25e57774f32a48a12fdb43a050f5452f74`
- Byte size: 5,201,172 bytes.
- ID: `67gp-mango-ms7`
- Schema: 4
- 7,579 vertices, 12,088 triangles, 4 materials,
  2 textures, 7 draw calls, 7 meshes.
- Textured body, glass, and a single wheel model reused at all four corners.
  Body glass nodes use the shared transparent `Glass` material.
- Includes the shared sports steering wheel mesh (`steering_wheel`),
  vertex-coloured from the source materials using the single
  `imported_steering_wheel` material; its placement is calibrated in
  `calibration.json`.
- Source XML mapped into runtime physics: 590 kg, 0.23 m CG height, 42/58 weight distribution, 21-point torque curve (1,000 rpm idle, 10,000 rpm redline), five-speed RWD gearbox (2.66 / 1.78 / 1.35 / 1.01 / 0.86) with a 3.73 final drive, 23° steering lock, 35/19 kN/m spring rates, 30/5 kN/m anti-roll bars, 0.53 brake bias, tire mu 1.2, and aerodynamic coefficients.
- 2.30 m wheelbase, 1.50 m front track, and
  1.52 m rear track. Front/rear wheel radii are
  0.3089/0.3390 m; initial body lift is 0.130 m
  (body lift not calibrated).

## Calibration

`calibration.json` is baked into `AssetManifest.calibration` and folded into
the pack's `source_hash`. It sets the cockpit and bonnet camera shots, offsets
the RPM dial (`[-0.045, -0.05, -0.12]` m), defines the planar XZ collision box
(`half_width` 0.9673 m, `half_length` 2.0406 m, centre `x` ~0 m, `z` 0 m), and
places the shared steering wheel at `[0, 0.53, -0.38]` m with `[-18, 0, 0]`
degree XYZ rotation and uniform scale `0.9`.

## Rebuild

Install the tools described in `tools/speed-dreams/README.md`, then:

The script's final `asset-compiler bake-glb` step receives the calibration file
as the third argument:

```bash
tools/speed-dreams/build-car.sh \
  fixtures/sources/cars/67gp-mango-ms7 \
  fixtures/cars/67gp-mango-ms7/67gp-mango-ms7.sima \
  fixtures/cars/67gp-mango-ms7/calibration.json
```

Validate:

```bash
cargo run -p asset-compiler -- inspect fixtures/cars/67gp-mango-ms7/67gp-mango-ms7.sima
cargo run -p asset-compiler -- validate fixtures/cars/67gp-mango-ms7/67gp-mango-ms7.sima
```

See [`docs/speed-dreams-pipeline.md`](../../../docs/speed-dreams-pipeline.md) for
the full import process, assumptions, and remaining work.
