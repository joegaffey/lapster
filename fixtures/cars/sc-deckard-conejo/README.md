# Deckard Conejo RR — Speed Dreams demo car

Textured Speed Dreams car used by the Drive and Garage demos.

## Attribution

- **Title:** Deckard Conejo RR (2010 Chevrolet Camaro SS)
- **Authors:** Tom_D3, W.E.C, Chad Phillips, and June Ravenmoon
- **Source:** https://forge.a-lec.org/speed-dreams/sc-deckard-conejo
- **Source commit:** `ba52857eac4d415510685403e06263de67bffee9`
- **License:** Free Art License 1.3 (FAL 1.3)
- **License URL:** https://artlibre.org/licence/lal/en/
- **Wheel donor:** Boxer 96 Carson Tuners Edition, Speed Dreams, FAL 1.3
- **Source fixture:** `fixtures/sources/cars/sc-deckard-conejo/`

Required credit line:

> Deckard Conejo RR by Tom_D3, W.E.C, Chad Phillips, and June Ravenmoon,
> Free Art License 1.3, via Speed Dreams. Wheel from Boxer 96 Carson Tuners
> Edition by Eric Espie, Jean-Christophe Durieu, Olaf Sassnick, Bernhard
> Wymann, Jean-Philippe Meuret, W.E.C, Eckhard M. Jäger, and Chad Phillips.

Chevrolet, Camaro, Porsche, and 911/996 are trademarks of their respective
owners. Lapster does not imply manufacturer affiliation.

## Files

- `calibration.json`: per-car `CarCalibration` visual overrides exported by the
  Car Calibration tool and baked into the pack manifest.
- `sc-deckard-conejo.sima`: baked pack used by the menu, Garage, and Drive.
- Source files are tracked separately in `fixtures/sources/cars/sc-deckard-conejo/`.

## Pack

- SHA-256: `e3fc10afda105af6d4722b93aa37835b87c5e3175f7512199116af4224c331f4`
- ID: `sc-deckard-conejo`
- Schema: 4
- 13,360 vertices, 17,926 triangles, 5 materials, 3 textures, 8 draw calls.
- Textured body + interior, glass, four donor wheels, brake/reverse lamp meshes.
- Includes the shared sports steering wheel mesh (`steering_wheel`),
  vertex-coloured from the source materials using the single
  `imported_steering_wheel` material; its placement is calibrated in
  `calibration.json`.
- Body/interior are split so cockpit mode can use the interior material without
  exterior outlines.
- Source XML mapped into runtime physics: 1,700 kg, 0.30 m CG height, 52/48 weight
  distribution, 6.2 L V8 with a 21-point torque curve, six-speed RWD gearbox with
  3.8 final drive, source steering lock, brake pressure/areas, spring/damper rates,
  anti-roll bars, tire mu, and aerodynamic coefficients.
- 2.73 m wheelbase, 1.62 m track; 6,574,424 bytes.

## Calibration

`calibration.json` is baked into `AssetManifest.calibration` and folded into
the pack's `source_hash`. It sets the cockpit and bonnet camera shots, keeps the
synthetic dial offsets at zero, defines the planar XZ collision box
(`half_width` 1.0394 m, `half_length` 2.3625 m, centre `x` 0.0006 m, `z`
0.1913 m), and places the shared steering wheel at `[-0.4, 0.88, -0.21]` m
with `[-18, 0, 0]` degree XYZ rotation and uniform scale `1.0`.

## Rebuild

Install the tools described in `tools/speed-dreams/README.md`, then:

The script's final `asset-compiler bake-glb` step receives the calibration file
as the third argument:

```bash
tools/speed-dreams/build-car.sh \
  fixtures/sources/cars/sc-deckard-conejo \
  fixtures/cars/sc-deckard-conejo/sc-deckard-conejo.sima \
  fixtures/cars/sc-deckard-conejo/calibration.json
```

Validate:

```bash
cargo run -p asset-compiler -- inspect fixtures/cars/sc-deckard-conejo/sc-deckard-conejo.sima
cargo run -p asset-compiler -- validate fixtures/cars/sc-deckard-conejo/sc-deckard-conejo.sima
```

See [`docs/speed-dreams-pipeline.md`](../../../docs/speed-dreams-pipeline.md) for
the full import process, assumptions, and remaining work.
