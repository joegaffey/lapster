# Fixtures

These fixtures are deterministic inputs for the asset compiler and runtime loader. They are
safe to commit except where noted.

## Layout

- `cars/minimal/car.json`: one body box, four cylinder wheels, and a hand-authored physics
  configuration.
- `cars/mazda-rx7/`: default demo car with Car Calibration export in
  `calibration.json`. CC BY 3.0; see its README for attribution and rebuild steps.
- `cars/mazda-rx7-drift/`: playable drift variant of the RX-7, baked from the stock GLB with
  `cars/mazda-rx7/drift-setup.json` and the stock RX-7 calibration copied into
  `calibration.json`. No GLB is duplicated. CC BY 3.0; see its README for attribution and
  rebuild steps.
- `cars/mercedes-190e-evo2/`: 1990 Mercedes-Benz 190E 2.5-16 Evolution II road car by
  OUTPISTON (Sketchfab, CC BY-NC-SA non-commercial), with a road/sport setup, Car Calibration
  export in `calibration.json`, vertex-painted paintable body, and separate
  `body_lights`/`body_lens` meshes sharing the source lights atlas texture plus
  an untextured `body_lens_2` brake group for per-side `BRAKES_{LEFT,RIGHT}`
  lamps; `BODY_mm_lights` main lamp-cluster geometry routes into the textured
  `body_lens` on the lights atlas while `HOOD_mm_lights` stays static in
  `body_lights`; see its README for attribution, source shas, normalization, and
  rebuild steps.
- `cars/lancia-delta-evo2/`: Lancia Delta HF Integrale Evo 2 road car by
  TARANTULA (Sketchfab, CC BY 4.0), baked from the signed-off LOD0 20k GLB with
  AWD road/sport setup, Car Calibration export in `calibration.json`,
  vertex-painted paintable body, generic LOD node/material layout
  (`BODY_PAINT`/`DETAILS`/`GLASS`/`WHEEL_*`, 0 textures, `COLOR_0` vertex
  colours, shared `WHEEL` mesh), exterior-only source using the synthetic
  cockpit; Hero 40k / LOD0 20k / LOD1 10k GLBs stay under `lod/` for future
  runtime LOD support; see its README for attribution and rebuild steps.
- `cars/shelby-gt500/`: 1967 Shelby GT500 road car by OUTPISTON (Sketchfab, CC BY-NC-SA
  non-commercial), with a road/sport setup, Car Calibration export in `calibration.json`,
  vertex-painted paintable body, separate `body_lens`/`body_lens_2` lamp meshes, and
  merged source tyre/rotor wheels; see its README for attribution, source shas,
  normalization, and rebuild steps.
- `cars/honda-s2000-gt/`: 2009 Honda S2000 GT road car by OUTPISTON (Sketchfab, CC
  BY-NC-SA non-commercial), with a road/sport setup, Car Calibration export in
  `calibration.json`, vertex-painted paintable body, static `body_lights`, separate
  `body_lens`/`body_lens_2` lamp meshes, clear headlight covers in `body_glass`, and
  full wheel assemblies; see its README for attribution, source shas, normalization,
  and rebuild steps.
- `cars/renault-clio-cup/`: 2013 Renault Clio Cup road car (FWD) by OUTPISTON
  (Sketchfab, CC BY-NC-SA non-commercial), with a race-tuned setup, Car Calibration
  export in `calibration.json`, vertex-painted paintable body, static `body_lights`,
  `body_lens`/`body_lens_2`/`body_lens_3` lamp meshes (textured `_mm_windows`
  taillights and `TAILLIGHT_LENS_BOOT` in `body_lens` for brake/reverse splitting),
  headlight lens covers on the windows material in light-tinted `body_glass`, and the
  embedded shared steering wheel; see its README for attribution, source shas,
  normalization, and rebuild steps.
- `cars/lotus-3-eleven/`: 2015 Lotus 3-Eleven road car by OUTPISTON (Sketchfab, CC
  BY-NC-SA non-commercial), with a road/sport setup, Car Calibration export in
  `calibration.json`, vertex-painted paintable body, static `body_lights`, separate
  `body_lens`/`body_lens_2` lamp meshes, clear headlight covers in `body_glass`, and
  full wheel assemblies; see its README for attribution, source shas, normalization,
  and rebuild steps.
- `cars/sc-deckard-conejo/`: textured Speed Dreams demo car with Car Calibration export in
  `calibration.json`. Free Art License 1.3; see `docs/speed-dreams-pipeline.md` and its README
  for attribution and rebuild steps.
- `steering-wheels/sport_steering_wheel.glb`: shared real-scale sports steering
  wheel model embedded into every car pack baked by `asset-compiler` (GLB and
  Speed Dreams paths) as one vertex-coloured `steering_wheel` mesh using the
  single `imported_steering_wheel` material. The source leather image is only an
  `EXT_materials_bump` bump map and is not imported. The untracked repo-root
  `sports-steering-wheel.zip` is the original archive and is not committed.
- `cars/skort/`: Mk 2 Escort-inspired road car from Car Model Workbench with a race-tuned
  setup, Car Calibration export in `calibration.json`, and a source-authored dashboard split
  into `body_dashboard`; see its README for source, sha256, scale rationale, and rebuild
  steps. Skort is a fictional name and is not affiliated with Ford.
- `sources/cars/sc-deckard-conejo/`: tracked Speed Dreams source, donor wheel, license text,
  and original readme. Committed so the FAL source remains available with the baked pack.
- `cars/67gp-cavallo-123/`: textured Speed Dreams 67GP car with Car Calibration export in
  `calibration.json`. Free Art License 1.3; see its README for attribution and rebuild steps.
- `cars/67gp-guthrie-eagle/`: textured Speed Dreams 67GP car with Car Calibration export in
  `calibration.json`. Free Art License 1.3; see its README for attribution and rebuild steps.
- `cars/67gp-kuiper-t81/`: textured Speed Dreams 67GP car with Car Calibration export in
  `calibration.json`. Free Art License 1.3; see its README for attribution and rebuild steps.
- `cars/67gp-mango-ms7/`: textured Speed Dreams 67GP car with Car Calibration export in
  `calibration.json`. Free Art License 1.3; see its README for attribution and rebuild steps.
- `cars/67gp-murasama-37a/`: textured Speed Dreams 67GP car with Car Calibration export in
  `calibration.json`. Free Art License 1.3; see its README for attribution and rebuild steps.
- `sources/cars/67gp-guthrie-eagle/`: tracked Speed Dreams 67GP source, wheel, license text,
  original readme, and per-car `import.json`.
- `tracks/minimal/track.json`: ground plane, two walls, start line, a generated gauge-texture
  sign, spawn point, cameras, surfaces, and labeled X/Y/Z axes.
- `tracks/calibration-bay/`: open 40 m x 30 m concrete calibration pad (no enclosing walls)
  with painted floor bay markings for the dev Car Calibration tool. See its README for
  dimensions and rebuild steps.
- `tracks/skidpad05/pack.sima`: temporary default demo track. The source archive had no
  license metadata; see its README before redistribution.
- `tracks/drift-sketchfab/`: CC BY 4.0 drift course with GLB source, mesh selectors, collision,
  and baked pack. See its README for attribution.
- `tracks/race-loop/`: closed demo track generated by track-ed from its loop project, with a
  validated race layout (layout `main`, 180 points, 10 grid slots, 4 sectors). See its README
  for source and rebuild steps.

## Coordinate contract

- Units: meters, kilograms, seconds, radians.
- Right-handed frame: `+Y` up, `-Z` forward.
- `+X` is right, so the left wheels have negative X positions.
- Front wheels have negative Z positions; rear wheels have positive Z positions.

## Baked packs

The `.sima` files are generated by the asset compiler and checked in for loader tests and
demos. All car packs embed the shared steering wheel (`fixtures/steering-wheels/`); re-bake
them after changing that model. Re-bake packs after changing a fixture:

```bash
cargo run -p asset-compiler -- bake car fixtures/cars/minimal
cargo run -p asset-compiler -- bake track fixtures/tracks/minimal
cargo run -p asset-compiler -- bake track fixtures/tracks/calibration-bay
cargo run -p asset-compiler -- bake-glb fixtures/cars/mazda-rx7/mazda-rx7.glb \
  --category road --calibration fixtures/cars/mazda-rx7/calibration.json
cargo run -p asset-compiler -- bake-glb fixtures/cars/mazda-rx7/mazda-rx7.glb \
  fixtures/cars/mazda-rx7-drift/mazda-rx7-drift.sima --id mazda-rx7-drift \
  --setup fixtures/cars/mazda-rx7/drift-setup.json --livery drift --category drift \
  --calibration fixtures/cars/mazda-rx7-drift/calibration.json
cargo run -p asset-compiler -- bake-glb fixtures/cars/skort/skort.glb \
  fixtures/cars/skort/skort.sima --id skort --setup fixtures/cars/skort/setup.json \
  --category road --scale 3.6 --calibration fixtures/cars/skort/calibration.json
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.glb \
  fixtures/cars/mercedes-190e-evo2/mercedes-190e-evo2.sima \
  --id mercedes-190e-evo2 --setup fixtures/cars/mercedes-190e-evo2/setup.json \
  --category road --calibration fixtures/cars/mercedes-190e-evo2/calibration.json
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/shelby-gt500/shelby-gt500.glb \
  fixtures/cars/shelby-gt500/shelby-gt500.sima \
  --id shelby-gt500 --setup fixtures/cars/shelby-gt500/setup.json \
  --category road --calibration fixtures/cars/shelby-gt500/calibration.json
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/honda-s2000-gt/honda-s2000-gt.glb \
  fixtures/cars/honda-s2000-gt/honda-s2000-gt.sima \
  --id honda-s2000-gt --setup fixtures/cars/honda-s2000-gt/setup.json \
  --category road --calibration fixtures/cars/honda-s2000-gt/calibration.json
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/renault-clio-cup/renault-clio-cup.glb \
  fixtures/cars/renault-clio-cup/renault-clio-cup.sima \
  --id renault-clio-cup --setup fixtures/cars/renault-clio-cup/setup.json \
  --category road --drive-layout front \
  --calibration fixtures/cars/renault-clio-cup/calibration.json
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/lotus-3-eleven/lotus-3-eleven.glb \
  fixtures/cars/lotus-3-eleven/lotus-3-eleven.sima \
  --id lotus-3-eleven --setup fixtures/cars/lotus-3-eleven/setup.json \
  --category road --calibration fixtures/cars/lotus-3-eleven/calibration.json
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/lancia-delta-evo2/lod/lancia-delta-evo2_lod0_20k.glb \
  fixtures/cars/lancia-delta-evo2/lancia-delta-evo2.sima \
  --id lancia-delta-evo2 --setup fixtures/cars/lancia-delta-evo2/setup.json \
  --category road --drive-layout all \
  --calibration fixtures/cars/lancia-delta-evo2/calibration.json
cargo run -p asset-compiler -- bake-glb-track fixtures/tracks/drift-sketchfab
cargo run -p asset-compiler -- bake-glb-track fixtures/tracks/race-loop
tools/speed-dreams/build-car.sh fixtures/sources/cars/sc-deckard-conejo \
  fixtures/cars/sc-deckard-conejo/sc-deckard-conejo.sima \
  fixtures/cars/sc-deckard-conejo/calibration.json
tools/speed-dreams/build-car.sh fixtures/sources/cars/67gp-cavallo-123 \
  fixtures/cars/67gp-cavallo-123/67gp-cavallo-123.sima \
  fixtures/cars/67gp-cavallo-123/calibration.json
tools/speed-dreams/build-car.sh fixtures/sources/cars/67gp-guthrie-eagle \
  fixtures/cars/67gp-guthrie-eagle/67gp-guthrie-eagle.sima \
  fixtures/cars/67gp-guthrie-eagle/calibration.json
tools/speed-dreams/build-car.sh fixtures/sources/cars/67gp-kuiper-t81 \
  fixtures/cars/67gp-kuiper-t81/67gp-kuiper-t81.sima \
  fixtures/cars/67gp-kuiper-t81/calibration.json
tools/speed-dreams/build-car.sh fixtures/sources/cars/67gp-mango-ms7 \
  fixtures/cars/67gp-mango-ms7/67gp-mango-ms7.sima \
  fixtures/cars/67gp-mango-ms7/calibration.json
tools/speed-dreams/build-car.sh fixtures/sources/cars/67gp-murasama-37a \
  fixtures/cars/67gp-murasama-37a/67gp-murasama-37a.sima \
  fixtures/cars/67gp-murasama-37a/calibration.json
```

The Skidpad pack is baked from the raw AC mod under `fixtures/real/`:

```bash
cargo run -p asset-compiler -- bake-ac-track fixtures/real/tracks/skidpad05 \
  fixtures/tracks/skidpad05/pack.sima
```

## Real assets

Raw assets that cannot be redistributed are not committed. Place them under `fixtures/real/`
and follow `docs/manual-asset-testing.md`. The `fixtures/real/` directory is gitignored.

Redistributable Speed Dreams sources belong under `fixtures/sources/`, not `fixtures/real/`.
The FAL requires the source and modification notices to remain available with modified
copies. See `docs/speed-dreams-pipeline.md`.
