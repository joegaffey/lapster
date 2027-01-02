# Lancia Delta HF Integrale Evo 2 — Road Car LOD Fixture

LOD assets for a 1990s Lancia Delta HF Integrale Evo 2-inspired road car.
The source model was a rally-liveried showroom model; livery, decals and
branding were stripped for a clean, paintable road-car base.

This fixture currently contains **LOD source assets only** (no
`setup.json`, `calibration.json` or baked `.sima` yet); the import work is
described in [`docs/features/lancia-delta-evo2-import.md`](../../../docs/features/lancia-delta-evo2-import.md).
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
| `lod/lancia-delta-evo2_lod0_20k.glb` | `1516e26859cf108223075ceba37f0145c187872eec5899db23e1a45f9bae063e` | Baseline tier; bake this for the current single-LOD game pack |
| `lod/lancia-delta-evo2_lod1_10k.glb` | `366676548f752313af9a0c1f93354a031f405f2b0010f3b2c81b4bdd26dfd593` | Mid/far tier |
| `lod-report.json` | `cbc123f5460ab8a38d7515e2313c9c2974b42db1ee561ecd3a7fb508e11c4337` | QA metrics, topology diagnostics, node/material counts |

The 5k and 2k tiers were retired as visually unusable at this point; they are
kept only as experimental artifacts on the spike branch and are not part of
this fixture. Runtime LOD switching is a future lapster feature; there is no
runtime LOD contract or renderer support yet.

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

## Import notes

- The generic node/material layout above (`BODY_PAINT`/`DETAILS`/`GLASS`/
  `WHEEL_*`, `paint`/`wheel`/`glass`/`details`) does not match the Sketchfab
  `LOD_A_*` conventions. The import session should teach the asset compiler
  this generic layout (with tests) or add a documented fixture preparation
  step — **no car-specific branches** in the importer, renderer, web client,
  physics or catalog.
- Until runtime LOD support lands, bake **LOD0 20k** as the single-LOD pack
  and keep the three LOD GLBs in `lod/`.
- The fixture is exterior-only; cockpit/bonnet calibration must use the
  existing synthetic cowl/dials/steering-wheel conventions.
- Rebuild/LOD generation tooling: https://github.com/joegaffey/car-lod-workbench
  (generic high-poly → LOD workbench).
