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
   long; `--scale 3.6` yields ~3.4 m and a 1.987 m wheelbase.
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
  weight split. Example: Skort uses CG `[0, 0.33, -0.26]` for ~55/45 front/rear.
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
- **Browser-test before the full viewer suite (required for car imports):**
  after scoped checks and focused specs pass, start Vite on port 3001 exposed
  to LAN from the repo root:
  `npm --prefix web run dev -- --host 0.0.0.0 --port 3001 --strictPort`
  and open the launcher `/`, `/web/garage/?category=<category>`, and
  `/web/drive/?car=../../fixtures/cars/<id>/<id>.sima`. Check garage exterior +
  paint picker and drive chase/bonnet/isometric/cockpit views before running
  `npm --prefix web run test:viewer`. Close the manual browser session and stop
  Vite when done; leftover headless Chromium/SwiftShader processes can keep
  burning CPU.
- Running the full `test:viewer` suite is slow (serial SwiftShader; ~180 specs
  take ~25–30 min) and the `test:viewer` script rebuilds release wasm on every
  invocation. Iterate with focused specs, run the full viewer suite once after
  browser sign-off, and for extra viewer runs after one build call
  `bash web/scripts/test-viewer.sh <args>` directly. Use `CI=1` only to skip the
  known stale local screenshot baseline (TD-0048), not to paper over failures.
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

## Learnings from the Mercedes 190E Evo II and GP67 imports (Dec 2026)

These apply to the Blender `LOD_A_*` / `*_mm_*` Sketchfab-style car exports
(`mm_ext`, `mm_cab`, `mm_misc`, `mm_windows`, `mm_lights`, `mm_badges`,
`mm_chassis`, `mm_wheel`, `mm_tyre`, `mm_rotor`). Test each new model for all
of them instead of assuming.

### Source model shape

- Nodes are usually flat roots with baked transforms; mesh data can be in
  source axes rotated by a quaternion on each node. The importer applies its
  own 180° yaw; verify wheel front/rear and left/right after baking.
- Left-side wheels often carry a **negative X scale** (`[-s, s, s]`). Check
  wheel geometry winding/normals and rendered wheel faces; the importer should
  handle negative-determinant transforms consistently.
- **Wheel assemblies vary by model:**
  - Mercedes: `LOD_A_WHEEL` mesh already held the wheel; the fixture merged
    `TYRE` + `ROTOR` primitives into each `WHEEL` node (calipers stay static).
  - Shelby GT500-style: separate `LOD_A_WHEEL`, `LOD_A_TYRE`, `LOD_A_ROTOR`
    nodes at each corner sharing transforms; merge tyre+rotor into the wheel
    node before bake or the tyres/rotors bake into static body geometry.
  - Lotus 3-Eleven-style: the four corner nodes are named `LOD_A_ROTOR_*` but
    hold the full wheel + tyre + rotor + misc assembly; the importer will find
    no `WHEEL` nodes unless the fixture renames/merges them to `WHEEL_*`.
    Check every corner node's mesh materials, not just its name.
  - A model with no tyre/wheel geometry at all should be rejected; do not add
    a car without four road wheels.
- `LOD_A_STEERING_WHEEL_mm_cab` (or any `STEERING` + `WHEEL` node) is skipped:
  it is not a road wheel, and the shared sports steering wheel is baked into
  every car. The importer's `is_steering_wheel_node` handles this.
- `LOD_A_GLASS_*` / `LOD_A_MIRROR_GLASS_*` nodes:
  - window `GLASS` nodes split into the semi-transparent `body_glass` mesh;
  - `MIRROR_GLASS` nodes stay opaque body geometry (so they are visible in
    cockpit view; the glass mesh fades to `cockpit_glass_alpha`);
  - bright/non-standard source glass materials are baked with the standard
    dark glass vertex colour (`IMPORTED_GLASS_COLOR`);
  - beware names such as `GLASS_FRONT_mm_ext` (non-window glass-looking parts)
    and headlight lenses (`*_mm_windows` without `GLASS`); verify they look
    right in exterior/cockpit/isometric views.
- `LOD_A_CAB` / `LOD_A_INTERIOR_mm_cab` / `DOOR_*_mm_cab` nodes bake into the
  separate `body_cabin` mesh. The renderer shows `body_cabin` only in the
  local car's cockpit/XR view, hides it in garage/exterior/remote views, and
  must transform it with the car in every update path (local flat, XR, remote,
  style). Cars with `body_cabin` suppress the synthetic dashboard cowl but
  keep synthetic dials/needles/covers/gear and the steering wheel.
- Source glass normals on these exports can point inward; they do not affect
  depth/flicker with `cull_mode: None` (do not chase normal flips as a flicker
  fix).
- Do not add geometry offsets to hide z-fighting; the real fix for isometric
  glass flicker was per-mode camera depth precision (Drive sets isometric
  near plane 2.0 m; chase/orbit 0.25 m; cockpit/bonnet 0.1 m; far 5000). Depth
  bias on the transparent pipeline was ineffective and was reverted.

### Paintable fixtures

- For a paintable vertex-colour body, normalize the exterior paint material:
  remove its `baseColorTexture` and set `baseColorFactor` to the red paint
  `[0.42, 0.015, 0.015, 1.0]` (matching the Skort/Mercedes convention), then
  bake without `--textures`. The garage then treats the body as recolorable.
- Without this the GLB importer samples the source texture into vertex colours,
  producing a factory-livery, non-recolorable body.

### Per-car calibration and checks

- Bake a `calibration.json` from the Car Calibration tool for cockpit/bonnet
  cameras, dash offsets, collision box, and steering-wheel placement; keep the
  rebuild command in the fixture README passing `--calibration`.
- Check every new road/GP67 car in:
  - **inspect/validate**: category, mass, wheelbase, four wheels with sensible
    radii/positions/driven flags, `body_glass`, `body_cabin`, `steering_wheel`;
  - **garage**: exterior-only cabin hidden, steering wheel visible, paint
    picker works, no missing body parts;
  - **drive chase/bonnet/isometric**: wheels spin/steer, glass does not
    flicker (especially isometric), mirrors/glass/lights look right;
  - **cockpit**: dials + dial geometry visible, `body_cabin` follows the car,
    steering wheel rotates correctly (~850° lock-to-lock), mirror glass
    visible, synthetic cowl absent when `body_cabin` exists;
  - **web**: catalog order (keep first car per category), audio mapping,
    physics spec, bay counts/AI roster tests.
- Record model attribution/licence/source URL in the fixture README and
  `index.html`; if the model is non-commercial (e.g. CC BY-NC-SA) call that out
  and do not imply commercial clearance.
- If one model fails (e.g. missing road-wheel geometry), keep it out of the
  catalog, record why in the README/PROGRESS, and continue with the remaining
  models.

## LOD-first fixtures and generic model layouts (Jan 2027)

New car imports can start from a standardized LOD fixture produced by the
external generic tool https://github.com/joegaffey/car-lod-workbench
(high-poly → LOD, viewer: Original / Untextured / Wireframe; it never
recolours the input model). The high-poly master stays untracked; only the
derived LOD GLBs, `lod-report.json`, provenance and attribution are committed.

### Fixture layout and tiers

- A LOD fixture stores `lod/<id>_hero_40k.glb`, `lod/<id>_lod0_20k.glb` and
  `lod/<id>_lod1_10k.glb` plus `lod-report.json` and a README with source,
  license, attribution, modifications and QA/topology tables.
- Tiers: **Hero ~40k** (high-end devices only), **LOD0 ~20k** (baseline) and
  **LOD1 ~10k** (mid/far). 5k/2k tiers were retired as visually unusable; do
  not add lower production tiers without visual sign-off.
- There is no runtime LOD switching yet: bake **LOD0 20k** as the current
  single-LOD pack, commit all three LOD GLBs under `lod/`, and do not add
  runtime LOD contract/schema fields without an ADR.
- LOD QA (in `lod-report.json`): triangle/vertex caps, silhouette IoU vs
  master (front/side/top), bbox and wheel deltas, material/texture counts and
  per-mesh topology (boundary/non-manifold/zero-area/duplicate, watertight).
  Review the viewer (Original / Untextured / Wireframe) plus close-ups
  (lights, wheels, exhaust) before promoting.

### Generic LOD GLB layout

- Units/axes: metres, +Y up, +Z front, ground Y=0, centred on X/Z.
- Nodes: `BODY_PAINT`, `DETAILS`, `GLASS`, `WHEEL_FL`, `WHEEL_FR`, `WHEEL_RL`,
  `WHEEL_RR`; the four `WHEEL_*` nodes share one `WHEEL` mesh.
- Material slots in order: `paint`, `wheel`, `glass`, `details`; **0 textures**
  with vertex colours (`COLOR_0`). `paint` uses the paintable base factor
  `[0.42, 0.015, 0.015, 1.0]` × white vertex colours; `glass` is single-layer
  translucent; `details` carries trim, lights/lenses and a minimal exhaust.
- Fixtures are open-shell by design (body/trim/glass/wheels; `watertight=false`
  in reports, same convention as other cars). Require
  `nonmanifold_edges=0`, `zero_area_triangles=0` and `duplicate_faces=0`; treat
  boundary/watertight numbers as diagnostics, not a pass gate. Do not chase
  watertightness.
- Exterior-only sources may have no cabin/interior; cockpit/bonnet calibration
  must then use the existing synthetic cowl/dials/steering-wheel conventions.

### Importing a generic layout (no car-specific code paths)

- The Sketchfab `LOD_A_*` importer conventions do not cover the generic
  layout. Teach `asset-compiler` (and its tests) the generic node roles and
  material slots above, including shared `WHEEL` meshes, or add a documented
  fixture preparation step; do not rename/repaint in the pipeline.
- The GLB importer supports this generic layout directly: it multiplies glTF
  `COLOR_0` vertex colours into the baked vertex colours (with the base-colour
  factor and optional texture), maps `GLASS` nodes to standard dark/translucent
  `body_glass`, recognizes `wheel` material / `WHEEL_*` nodes as road wheels,
  and shares baked wheel geometry when source nodes produce identical centred
  geometry (left/right orientation variants stay distinct). `DETAILS` stays in
  the merged body unless the fixture has separate light-role nodes. See
  `fixtures/cars/lancia-delta-evo2/` for a reference fixture.
- Keep car-specific behaviour out of shared code: no car-id/name branches in
  `asset-compiler`, `sim-render`, `web`, `sim-core` or physics. Use
  `setup.json`, `calibration.json`, manifest/catalog metadata and existing
  generic fields. If a generic capability or contract is missing, return a
  generic proposal (or `BLOCKED` with `contract_change`) instead of a
  special case.
- Record CC BY / CC0 / permissive attribution in the fixture README and
  `THIRD_PARTY_NOTICES.md`, including livery/branding stripping and other
  modifications; never commit high-poly masters or their source textures.

Example fixtures: `fixtures/cars/lancia-delta-evo2/` (LOD assets staged;
import task in `docs/features/lancia-delta-evo2-import.md`).
