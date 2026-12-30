# Murasama 37A — Speed Dreams car

Textured Speed Dreams 67GP car prepared for Lapster.

## Attribution

- **Title:** Murasama 37A
- **Author:** Copyright 2022 WEC (readme); XML header carries an inherited (C) 2016 by WEC notice.
- **Source:** https://forge.a-lec.org/speed-dreams/67gp-murasama-37a
- **Source commit:** `1fe116f1bdec85abc3fd5a1b45b6aafac877f01b`
- **License:** Free Art License 1.3 (FAL 1.3)
- **License URL:** https://artlibre.org/licence/lal/en/
- **Source fixture:** `fixtures/sources/cars/67gp-murasama-37a/`

Required credit line:

> Murasama 37A by WEC, Free Art License 1.3, via Speed Dreams.

Murasama and related marks belong to their respective owners. Lapster does not imply manufacturer affiliation.

## Files

- `calibration.json`: per-car `CarCalibration` visual overrides exported by the
  Car Calibration tool and baked into the pack manifest.
- `67gp-murasama-37a.sima`: baked pack.
- Source files are tracked separately in `fixtures/sources/cars/67gp-murasama-37a/`.

## Pack

- SHA-256: `35926532bb2d6abb0230e6b36006e738109062c7d0b4269bb3cb9d24d1373df1`
- Byte size: 3,469,440 bytes.
- ID: `67gp-murasama-37a`
- Schema: 4
- 13,456 vertices, 20,959 triangles, 5 materials,
  3 textures, 8 draw calls, 8 meshes.
- Textured body, glass, and a single wheel model reused at all four corners.
  Body glass nodes use the shared transparent `Glass` material.
- Includes the shared sports steering wheel mesh (`steering_wheel`),
  vertex-coloured from the source materials using the single
  `imported_steering_wheel` material; its placement is calibrated in
  `calibration.json`.
- Source XML mapped into runtime physics: 690 kg, 0.245 m CG height, 41/59 weight distribution, 42-point torque curve (1,000 rpm idle, 10,000 rpm redline), five-speed RWD gearbox (3.50 / 2.40 / 1.795 / 1.224 / 0.97) with a 3.73 final drive, 30° steering lock, 35/19 kN/m spring rates, 30/5 kN/m anti-roll bars, 0.53 brake bias, tire mu 1.2, and aerodynamic coefficients.
- 2.72 m wheelbase, 1.50 m front track, and
  1.46 m rear track. Front/rear wheel radii are
  0.2974/0.3399 m; initial body lift is 0.117 m
  (body lift not calibrated).

## Calibration

`calibration.json` is baked into `AssetManifest.calibration` and folded into
the pack's `source_hash`. It sets the cockpit and bonnet camera shots, offsets
the RPM dial (`[0, 0.02, -0.12]` m), defines the planar XZ collision box
(`half_width` 0.9161 m, `half_length` 2.0276 m, centre `x` ~0 m, `z` 0.0223 m),
and places the shared steering wheel at `[0, 0.58, -0.35]` m with
`[-18, 0, 0]` degree XYZ rotation and uniform scale `0.9`.

## Rebuild

Install the tools described in `tools/speed-dreams/README.md`, then:

The script's final `asset-compiler bake-glb` step receives the calibration file
as the third argument:

```bash
tools/speed-dreams/build-car.sh \
  fixtures/sources/cars/67gp-murasama-37a \
  fixtures/cars/67gp-murasama-37a/67gp-murasama-37a.sima \
  fixtures/cars/67gp-murasama-37a/calibration.json
```

Validate:

```bash
cargo run -p asset-compiler -- inspect fixtures/cars/67gp-murasama-37a/67gp-murasama-37a.sima
cargo run -p asset-compiler -- validate fixtures/cars/67gp-murasama-37a/67gp-murasama-37a.sima
```

See [`docs/speed-dreams-pipeline.md`](../../../docs/speed-dreams-pipeline.md) for
the full import process, assumptions, and remaining work.
