# Lancia Delta HF Integrale Evo 2 — Road Car Fixture

Road-car fixture inspired by the 1993–1995 Lancia Delta HF Integrale
Evoluzione II (2.0 L turbo inline-4, permanently driven all-wheel drive,
five-speed manual). The source model was a rally-liveried showroom model;
livery, decals and branding were stripped for a clean, paintable road-car base.

Lancia, Delta and HF Integrale are trademarks of their respective owners;
Lapster does not imply manufacturer affiliation.

## Attribution

- **Title:** FREE Lancia Delta HF Integrale evo 2
- **Author:** TARANTULA (`@begemot.988888`)
- **Source:** https://sketchfab.com/3d-models/free-lancia-delta-hf-integrale-evo-2-85614131e0dc4613a948472aaa935fc7
- **Download:** https://disk.yandex.ru/d/yle9A7wvWehbjQ
  (`Lancia delta integrale HF Evo 2.zip`, 230,878,034 bytes,
  sha256 `2e7c783a38e003886aaa24367b99cb523a5f84d1c0d540d295dbd38839fd0013`)
- **License:** Creative Commons Attribution 4.0 (CC BY 4.0),
  https://creativecommons.org/licenses/by/4.0/ ; the author permits commercial
  use and modification with credit.

The high-poly master (`Integrale HF.blend` inside the source zip) is **not
committed**; it stays untracked (large, with the author's textures). The
fixture LODs were produced from it by the `spike/car-lod-lancia` pass and
the generic tool https://github.com/joegaffey/car-lod-workbench.

## Files

| File | sha256 | Notes |
|---|---|---|
| `lod/lancia-delta-evo2_hero_40k.glb` | `dbda05aba657d223bfc66d9ac75f60517c207f00482f5a41b6c64556223bb670` | Hero tier, high-end devices only |
| `lod/lancia-delta-evo2_lod0_20k.glb` | `1516e26859cf108223075ceba37f0145c187872eec5899db23e1a45f9bae063e` | Baseline tier; baked into the current single-LOD game pack |
| `lod/lancia-delta-evo2_lod1_10k.glb` | `366676548f752313af9a0c1f93354a031f405f2b0010f3b2c81b4bdd26dfd593` | Mid/far tier |
| `lod-report.json` | `cbc123f5460ab8a38d7515e2313c9c2974b42db1ee561ecd3a7fb508e11c4337` | QA metrics, topology diagnostics, node/material counts |
| `setup.json` | — | `lapster/setup@1` road/sport `CarTuning` override |
| `calibration.json` | — | `CarCalibration` cockpit/bonnet cameras, dash, collision box and steering wheel placement |
| `lancia-delta-evo2.sima` | `fcf58c4427f9679dff3a4deeba6529dbc6af24814173bdf6d82057625908ddf4` | Baked LOD0 single-LOD road pack |

The 5k and 2k tiers were retired as visually unusable at this point; they are
not part of this fixture. Runtime LOD switching is a future lapster feature;
there is no runtime LOD contract or renderer support yet, so the three LOD
GLBs stay committed under `lod/` for that future work and the game pack is
baked from LOD0 20k.

## LOD QA summary (from `lod-report.json`)

| Tier | Triangles (rendered) | Vertices | Size | Silhouette IoU side / front / top | Bbox Δ | Wheel Δ | Pass |
|---|---:|---:|---:|---|---:|---:|---|
| Hero 40k | 39,650 | 23,807 | 916,520 B | 0.99422 / 0.99120 / 0.99983 | 0.824 mm | 0.022 mm | yes |
| LOD0 20k | 19,369 | 12,925 | 473,656 B | 0.99322 / 0.99100 / 0.99938 | 0.824 mm | 0.022 mm | yes |
| LOD1 10k | 9,755 | 7,063 | 250,068 B | 0.98642 / 0.98466 / 0.99879 | 0.824 mm | 0.022 mm | yes |

Node triangle split (rendered):

| Tier | BODY_PAINT | DETAILS | GLASS | WHEEL ×4 (shared mesh) |
|---|---:|---:|---:|---:|
| Hero 40k | 22,999 | 11,143 | 732 | 1,194 each |
| LOD0 20k | 6,999 | 8,690 | 500 | 795 each |
| LOD1 10k | 3,397 | 4,110 | 260 | 497 each |

## Format and conventions

- Units/axes: metres, +Y up, +Z front, ground Y=0, centred on X/Z.
- Measured wheel data preserved in every tier: wheelbase ~2.4774 m, track
  ~1.4006 m, wheel radius ~0.2974 m, tyre width ~0.241 m; wheel centres and
  radius match the master within 0.022 mm.
- Nodes: `BODY_PAINT`, `DETAILS`, `GLASS`, `WHEEL_FL`, `WHEEL_FR`, `WHEEL_RL`,
  `WHEEL_RR`; the four wheel nodes reference one shared `WHEEL` mesh.
- Materials (order): `paint`, `wheel`, `glass`, `details`; **0 textures**,
  vertex colours (`COLOR_0`). `paint` is the standard paintable red
  `[0.42, 0.015, 0.015, 1.0]` × white vertex colours; `glass` is a
  single-layer translucent shell; `details` carries trim, lenses/lights and
  the minimal exhaust.
- Master reference (normalized, uncommitted): 142,850 triangles.
- Source/master edits: studio props and hidden extras removed; livery/decal
  objects (`Shield`, `Plane`, `Plane.001`, `Plane.002`, `Number Plate.001`),
  badges and all image textures stripped; redundant `Light Glass Bump` lens
  shell dropped from LODs; canonical wheel rebuilt from `Tire_Low.001` + the
  +X half of `rim F.001` (rear-rim style, without the front `rim 2` face
  plate; 12,478 source tris); lights/lenses get protected budgets so round
  lamps stay round; a fixed 60-triangle 12-sided minimal tailpipe is added
  in `DETAILS` at the source left-rear exhaust tip (the earlier misc budget
  key had skipped the source exhaust chunk).
- Topology: open-shell model by design (body, trim, glass and wheels are not
  closed; `watertight=false` in the report, same convention as the other
  lapster cars). `nonmanifold_edges=0`, `zero_area_triangles=0` and
  `duplicate_faces=0` on all tiers; per-part boundary edge counts are recorded
  in `lod-report.json`.
- No interior/cabin geometry exists in the source master; this is an
  exterior-only fixture. Glass has no inner dashboard detail.

## Pack

- ID: `lancia-delta-evo2`
- Category: `road`
- Drivetrain layout: `all` (permanent AWD; all four wheels driven)
- Differential manifest hint: `0.45` (LSD approximation)
- SHA-256: `fcf58c4427f9679dff3a4deeba6529dbc6af24814173bdf6d82057625908ddf4`
- Byte size: 850,664 bytes.
- Schema: 4
- 13,965 vertices, 19,383 triangles, 4 materials, 0 textures, 5 draw calls.
- One merged vertex-coloured `body` mesh (BODY_PAINT + DETAILS), semi-
  transparent `body_glass` mesh (standard dark glass appearance), two shared
  wheel meshes (`wheel_FL` used by FL/RL and `wheel_FR` used by FR/RR, since
  the right-side source nodes carry a 180-degree Y rotation), and the embedded
  shared `steering_wheel` mesh.
- `paint` stays paintable: the body mesh is vertex-coloured with no base-colour
  texture, and the white `COLOR_0` paint vertices multiplied by the red
  `paint` base factor satisfy the renderer's `is_recolorable` rule. The
  `details` and `wheel` `COLOR_0` vertex colours (trim greys, lamps, tyres,
  rims) are preserved through the generic glTF `COLOR_0` path.
- The fixture has no separate `body_lights`/`body_lens` node, so the DETAILS
  geometry (trim, lenses/lights, exhaust) stays in the merged body; the
  renderer's legacy rear-light split handles the red rear lamp triangles.
- Front is `-Z` and left wheels are negative X after the importer's yaw flip.
- Bounds: `[-0.8561, -0.0008, -1.9640]..[0.8561, 1.7238, 1.9636]` (roof
  ~1.33 m; the 1.7238 m top vertex is the source roof antenna in DETAILS).

## Generic importer support

This fixture uses the generic LOD layout (`BODY_PAINT`/`DETAILS`/`GLASS`/
`WHEEL_*`, materials `paint`/`wheel`/`glass`/`details`, 0 textures, shared
`WHEEL` mesh, `COLOR_0` vertex colours). The GLB importer now:

- multiplies glTF `COLOR_0` vertex colours into the baked vertex colours
  (alongside the base-colour factor and any base-colour texture);
- treats `GLASS` nodes as semi-transparent `body_glass` with the standard dark
  glass colour when the source material is bright/translucent;
- recognizes `wheel` material and `WHEEL_*` nodes as road wheels, and shares
  baked wheel geometry when multiple source nodes produce identical centred
  geometry (left/right orientation variants remain distinct).

There are no car-id or car-name branches in the importer, renderer, physics,
web client or asset compiler.

## Scale

The source LOD is already real scale (3.93 m long, 1.71 m wide, ~1.33 m roof
height) so it bakes at scale `1.0` without `--scale`. Baked dimensions:
2.4774 m wheelbase (front axle z −1.1555 m, rear axle z +1.3212 m),
1.4006 m track, ~0.2963 m wheel radius, four wheels at ~0.700 m half-track.
Pack front is `-Z` and left wheels are negative X.

## Physics summary

- 1,340 kg kerb mass, inertia `[620, 1180, 430]`, CG `[0.0, 0.36, -0.07]`.
  The model is centred on its bounds; the axle midpoint is at z ≈ +0.0825 m,
  so CG z −0.07 m puts the static split at ~56/44 front/rear on the 2.4774 m
  wheelbase. CG height 0.36 m is a road-car estimate for the model origin at
  ground level.
- Documented powertrain: 1,995 cc turbocharged 16-valve inline-4, 215 PS
  (158 kW / 212 hp) at 5,750 rpm, 314 N·m at 2,500 rpm, 6,500 rpm max.
  Torque curve: 160 N·m at 900 rpm rising to 314 N·m at 2,500–3,000 rpm,
  268 N·m at 5,500 rpm, 210 N·m at 6,500 rpm; 900 rpm idle, 6,500 rpm
  redline.
- Five-speed manual ratios `[3.500, 2.176, 1.523, 1.156, 0.916]`, 3.111 final
  drive, 0.45 differential (generic LSD approximation of the viscous centre /
  Torsen rear setup). Permanent AWD via `--drive-layout all`; all four wheels
  driven.
- Front suspension: travel 0.11 m, spring 38,000 N/m, bump 6,000, rebound
  7,600, anti-roll 20,000. Rear: travel 0.11 m, spring 32,000 N/m, bump 5,400,
  rebound 6,800, anti-roll 11,000.
- Front tyre friction scale 1.10, relaxation 0.30 m; rear friction scale 1.12,
  relaxation 0.30 m; peak slip ratio 0.11; Pacejka curves close to the other
  road cars.
- Brakes 3,000 front / 1,700 rear; 0.60 rad steering lock; Cd 0.35 with 1.90
  m² frontal area.
- Reference data: zeperfs.com / FantasyCars Evo II spec sheets (215 PS at
  5,750 rpm, 314 N·m at 2,500 rpm, 1,340 kg, 47:53 AWD torque split, 5-speed
  ratios and 3.111 final drive); suspension, brakes, tyre and aero values are
  road/sport estimates using the existing setup ranges.

## Calibration

`calibration.json` is baked into `AssetManifest.calibration` and folded into
the pack's `source_hash`. The source has no interior/cabin mesh, so the
cockpit view uses the existing synthetic cowl (derived from the front glass
edge), synthetic dials and shared steering wheel conventions:

- `cockpit_camera`: eye `[-0.35, 1.08, 0.20]` m, target `[-0.35, 1.00, -20]`
  m, `fov_y` 1.0.
- `bonnet_camera`: eye `[0, 1.15, -0.55]` m, target `[0, 0.95, -20]` m,
  `fov_y` 1.0.
- `dash`: zero offsets for the three synthetic dials (default dial layout
  behind the steering wheel).
- `collision_box`: effective planar XZ box matching the visual bounds plus the
  standard 0.02 m contact skin (`half_width` 0.8761 m, `half_length` 1.9838 m,
  `center_x` 0.0, `center_z` -0.0002 m).
- `steering_wheel`: `[-0.35, 0.86, -0.16]` m, rotation `[-18, 0, 0]` degrees
  XYZ, uniform scale `1.0`.

## Rebuild

```bash
cargo run -p asset-compiler -- bake-glb \
  fixtures/cars/lancia-delta-evo2/lod/lancia-delta-evo2_lod0_20k.glb \
  fixtures/cars/lancia-delta-evo2/lancia-delta-evo2.sima \
  --id lancia-delta-evo2 \
  --setup fixtures/cars/lancia-delta-evo2/setup.json --category road \
  --drive-layout all \
  --calibration fixtures/cars/lancia-delta-evo2/calibration.json
```

Validate and inspect:

```bash
cargo run -p asset-compiler -- inspect fixtures/cars/lancia-delta-evo2/lancia-delta-evo2.sima
cargo run -p asset-compiler -- validate fixtures/cars/lancia-delta-evo2/lancia-delta-evo2.sima
```

The fixture is exterior-only; cockpit/bonnet calibration must use the
existing synthetic cowl/dials/steering-wheel conventions. Rebuild/LOD
generation tooling: https://github.com/joegaffey/car-lod-workbench (generic
high-poly → LOD workbench).
