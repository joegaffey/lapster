---
name: import-car
description: Import a new car model (Car Model Workbench GLB, other GLB, or Speed Dreams AC3D), author its physics setup, bake the asset pack, register it in the web catalog and audio, and verify it. Use when adding or importing a car, vehicle, car model, or car pack to the road, drift, or gp67 category, or when converting a new GLB into a playable Lapster car.
---

# Import a car model

Procedure for adding a car asset, its physics setup, fixture documentation,
catalog entry, audio hook, and tests. The architect owns contracts,
`index.html`, and docs; the assets worker owns `fixtures/**` and
`crates/asset-compiler/**`; the web worker owns `web/**`.

## When to use

Use this when adding a new car model to an existing category (`road`, `drift`,
or `gp67`) from either:

- a Car Model Workbench full-scene GLB, or another `.glb`/`.gltf` car model
  (use `asset-compiler bake-glb`);
- a Speed Dreams AC3D source directory (use
  `tools/speed-dreams/build-car.sh` and `--physics-xml`; see
  `docs/speed-dreams-pipeline.md`).

## Input data required from the user

Ask for or confirm these before starting; return `BLOCKED` if a required
product decision is missing. If scale, forward axis, or wheel node naming is
unknown, inspect the model first and report the detected values.

```text
Car identity
- id (lowercase kebab-case, unique, e.g. skort)
- display name (e.g. Skort)
- category: road | drift | gp67

Model source
- Car Model Workbench latest version id / full-scene GLB path, OR other GLB path,
  OR Speed Dreams source directory
- full-scene export must use onlyVisible: false (includes hidden parts)
- attribution / license / source URL if not already recorded
- paint: factory livery, or paintable + optional defaultPaint palette index

Physics intent - either:
- a Speed Dreams XML/source setup, OR
- reference car + tune (e.g. "race-tuned Mk 2 Escort") plus known values:
  mass (kg), CG height, weight distribution, wheelbase/track if known,
  engine idle/redline/torque curve, gear ratios, final drive, differential lock,
  brake torques/bias, steering lock, Cd/frontal area, suspension/tire notes.

Audio
- engine profile (e.g. rotary2, v8cross, v12, i4) and preferred recorded sample
  or "use/default an existing inline-4 sample"
```

## 1. Stage and inspect the source model

1. Copy the exported model into `fixtures/cars/<id>/<id>.glb` (never commit
   Car Model Workbench `.data/`). Keep the source GLB verbatim; scaling is a
   bake-time flag.
2. Inspect the GLB:
   - four wheel nodes with `WHEEL` in the node name;
   - bounds in metres, `+Y` up, front facing `+Z` before the importer yaw flip
     (the baked pack must be `-Z` forward, `+X` right, left wheels negative X);
   - glass nodes/materials (material `Glass` or node name containing `GLASS`);
   - triangle/vertex/material count and obvious loose/missing parts.
3. If the model is a miniature or oversized, choose one **uniform** scale from
   the target length or wheelbase. Example: Skort's workbench model is 0.946 m
   long; `--scale 4.2` yields ~3.97 m and a 2.318 m wheelbase.
4. `bake-glb` uses `--scale <factor>` (default 1.0) which scales geometry,
   wheel centres/radii/widths, bounds, and GLB-derived physics dimensions. The
   scale is folded into `source_hash`.

## 2. Author the physics setup

For a GLB car, write `fixtures/cars/<id>/setup.json` as `CarTuning`
(`lapster/setup@1` raw JSON): `chassis`, `front`, `rear`, `engine`,
`drivetrain`, `brakes`, `steering`, `aero`.

- `chassis.mass` is an additive optional field in `lapster/setup@1`. Set it for
  a new car; omitting it keeps the bake default (1270 kg). Legacy setups stay
  valid.
- `chassis.centerOfGravity` is in car coordinates. If the model origin is not
  centred between the axles, set CG Z (negative is forward) to obtain the target
  weight split. Example: Skort uses CG `[0, 0.33, -0.30]` for ~55/45 front/rear.
- `drivetrain.differential`: `0.0` open, intermediate LSD, `1.0` welded.
- Handling comes from setup/tyres, not car-id or category physics branches.
- Respect the sanitizer ranges in `crates/sim-types/src/setup.rs` (e.g. mass
  200..5000 kg, final drive 1..8, steering lock 0.05..1.2 rad, friction scale
  0.1..2.0).

## 3. Bake and inspect the pack

```bash
cargo run -p asset-compiler -- bake-glb fixtures/cars/<id>/<id>.glb \
  fixtures/cars/<id>/<id>.sima --id <id> --setup fixtures/cars/<id>/setup.json \
  --category <road|drift|gp67> --scale <factor>
cargo run -p asset-compiler -- inspect fixtures/cars/<id>/<id>.sima
cargo run -p asset-compiler -- validate fixtures/cars/<id>/<id>.sima
```

Check: asset id/category, mass, wheelbase, track widths, wheel `r`/positions
and driven flags, gear count, redline, differential manifest value, glass mesh
`body_glass` when glass nodes exist, and stats.

Write `fixtures/cars/<id>/README.md` with source/version, source sha256, scale
rationale, model stats, physics summary, rebuild command, and any attribution
or trademark disclaimer. Add the fixture and rebuild command to
`fixtures/README.md`.

## 4. Register in the web catalog and audio

Web worker paths unless noted:

- `web/src/ui/car-selection.ts`: add the `CarOption` with `id`, `name`, `url`
  (`../../fixtures/cars/<id>/<id>.sima`), `engine`, `vehicle`, `category`, and
  optional `paintable`/`defaultPaint`. Keep the category's default first car
  unchanged unless product asks otherwise.
- `index.html` (architect): add the car to `CAR_NAMES`, `CAR_CATEGORIES`,
  `CARS_BY_CATEGORY`, and update the footer credits.
- Audio: `web/src/audio/sample-engine-audio.ts` (`CAR_MAPPINGS`/`CAR_DEFS` for
  a recorded sample) and `web/src/audio/remote-engine-audio.ts`
  (`CYLINDERS_BY_ENGINE`). Use an existing recorded sample unless a licensed
  asset is approved.
- Setup dialog: `chassis.mass` is exposed in Chassis; legacy payloads may omit
  it. Do not change `SETUP_SCHEMA` without architect approval.

## 5. Tests to update or add

- `web/tests/car-selection.test.ts`: category list/order and bay normalization
  when the total `CAR_OPTIONS` count changes.
- `web/tests/ai-roster.test.ts`: same-category AI roster sequences.
- `web/tests/ai-mixed-grid.spec.ts`: road/GP grid allowed car ids.
- `web/tests/default-assets.spec.ts`, `web/tests/garage-viewer.spec.ts`,
  `web/tests/track-launcher.spec.ts`: category bay lists.
- `web/tests/audio-mapping.test.ts` when adding an engine sample mapping.
- Add `web/tests/<id>-physics.spec.ts`: load `/web/drive/?car=.../<id>.sima`,
  assert car id, debug mass/wheelbase, click view, hold `w` until gear > 1,
  assert speed/rpm, and no page errors.
- Fixture/asset rationale (e.g. mass/wheelbase) can be asserted in an
  asset-compiler test if useful.

## 6. Verification and handoff

- Scoped worker checks:
  - assets: `cargo test -p sim-asset`, `cargo test -p asset-compiler`,
    `cargo test -p track-pack`, scoped clippy, `inspect`, `validate`.
  - web: `npm --prefix web test`, `npm --prefix web run test:viewer`.
- Full gate from `dev`: `cargo fmt --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, wasm check, `npm --prefix web test`,
  `npm --prefix web run test:viewer`, plus the WebGL2 fallback and Drive XR
  pre-push commands from `AGENTS.md`.
- For manual browser testing, run Vite on port 3001 exposed to LAN from the
  repo root and open `/web/garage/?category=<category>` or
  `/web/drive/?car=../../fixtures/cars/<id>/<id>.sima`.
- Record the accepted result in `PROGRESS.md`; update `agents/contracts.md` if
  a contract field changed (for example `CarTuning.chassis.mass` is additive
  optional and keeps `lapster/setup@1`).

## Gotchas

- **Workbench models can be miniatures.** Check bounds before baking; use
  one uniform `--scale` rather than non-uniform scaling.
- **Mesh-at-origin wheels:** the GLB importer resolves wheel centres from mesh
  bounds when the node origin is outside the geometry; otherwise node origins
  at the hub are kept.
- **Glass naming:** the importer splits material `Glass` and node names
  containing `GLASS` (case-insensitive); name glass accordingly in the model.
- **Asymmetric wheel origins:** set CG Z relative to the model origin to hit
  the intended weight distribution; do not assume CG Z is 0.
- **Mass default:** omitting `chassis.mass` leaves 1270 kg from the GLB
  baseline; set it for the intended car mass.
- **Catalog duplicates:** `index.html` mirrors `CAR_OPTIONS` names/categories;
  update both. Adding a car changes `BAY_COUNT`, so update bay-normalization
  test expectations.
- **Vite audio:** Vite rewrites `new URL("../assets/audio/",
  import.meta.url)` without the trailing slash; keep `ASSET_BASE` ending in
  `/` or sample fetches resolve to HTML and fail `decodeAudioData`.
- **Local screenshots:** local Playwright can render blank captures under
  SwiftShader flags; CI skips screenshot assertions (`!process.env.CI`), so
  distinguish that from functional test failures.
