# Project Progress

Last updated: 2027-01-02
Current phase: **Additional road car imports (Shelby, S2000, Clio Cup, Lotus 3-Eleven, Lancia Delta Evo 2)**

This file is the resumable project state. Read `GOALS.md`, `SPEC.md`, `PLAN.md`,
and this file before continuing. Detailed history is archived in
`docs/history/progress-archive-2026-11-08.md`.

## Lancia Delta HF Integrale Evo 2 road import (2027-01-02)

- Added `lancia-delta-evo2` as a playable road car baked from
  `fixtures/cars/lancia-delta-evo2/lod/lancia-delta-evo2_lod0_20k.glb`
  (`fixtures/cars/lancia-delta-evo2/lancia-delta-evo2.sima`, SHA-256
  `fcf58c4427f9679dff3a4deeba6529dbc6af24814173bdf6d82057625908ddf4`);
  the hero 40k and LOD1 10k GLBs remain under `lod/` for future runtime LOD
  support (no LOD contract/schema or renderer changes).
- Generic GLB importer extension (no car-id/name branches): glTF `COLOR_0`
  vertex colours are multiplied into the baked colours, generic `GLASS`/
  `paint`/`wheel`/`details` layouts bake as before, and wheels whose source
  nodes produce identical centred geometry share one baked wheel mesh (left/
  right orientation variants stay distinct). Added synthetic generic-layout
  unit coverage and a Lancia fixture round-trip test.
- Pack: 13,965 vertices, 19,383 triangles, 4 materials, 0 textures, 5 draw
  calls; merged vertex-painted `body`, `body_glass`, shared `wheel_FL`/
  `wheel_FR` meshes for FL+RL / FR+RR, embedded `steering_wheel`; no interior
  mesh, so cockpit uses the synthetic cowl/dials and calibrated steering wheel.
- Physics/calibration: `setup.json` (`lapster/setup@1`) sets 1,340 kg, CG
  `[0, 0.36, -0.07]` (~56/44 on the 2.477 m wheelbase), documented 2.0 L turbo
  I4 (215 PS/158 kW at 5,750 rpm, 314 N m at 2,500 rpm, 6,500 rpm redline),
  5-speed `[3.500, 2.176, 1.523, 1.156, 0.916]` with 3.111 final drive, 0.45
  differential, and `--drive-layout all` AWD; `calibration.json` sets
  cockpit/bonnet cameras, zero synthetic dash offsets, bounds+skin collision
  box, and steering wheel placement.
- Registered in `web/src/ui/car-selection.ts`, `index.html`
  (`CAR_NAMES`/`CAR_CATEGORIES`/`CAR_DEFAULT_PAINTS`/`CARS_BY_CATEGORY`/
  credits), and the inline-4 audio mapping (`formulaford.wav` sample with its
  own 900–6,500 rpm rate mapping). Updated catalog/roster/bay/audio tests and
  added `web/tests/lancia-delta-evo2-physics.spec.ts`.
- Verification: `cargo fmt --check`, `cargo clippy --workspace --all-targets
  -- -D warnings`, `cargo test --workspace`, wasm check, `npm --prefix web
  test` (224 pass), full `npm --prefix web run test:viewer` with `CI=1`
  (182 pass, 4 skipped), WebGL2 fallback (2 pass), and Drive XR (7 pass).
  Browser-checked garage exterior/paint picker, drive chase/bonnet/isometric/
  cockpit, and the physics drive test.
- Residual gaps (recorded in `docs/tech-debt.md` TD-0053/TD-0054): no runtime
  LOD switching yet; no curated Lancia paint palette (generic fallback
  palette) and no dedicated `body_lights`/`body_lens` node (DETAILS stays in
  body with legacy rear-light splitting). Local non-CI garage screenshot
  baseline is still the known stale/blank baseline (TD-0048).

## Lancia Delta Evo 2 LOD assets staged (2027-01-02)

- Product owner signed off the updated Lancia LOD set; assets are staged on
  `feat/lancia-delta-evo2` under `fixtures/cars/lancia-delta-evo2/`:
  `lod/lancia-delta-evo2_hero_40k.glb` (39,650 tris),
  `lod/lancia-delta-evo2_lod0_20k.glb` (19,369 tris) and
  `lod/lancia-delta-evo2_lod1_10k.glb` (9,755 tris), plus `lod-report.json`
  and `README.md` (CC BY 4.0 attribution: TARANTULA, Sketchfab; livery
  stripped; 4 material slots, 0 textures; minimal 60-tri tailpipe; 5k/2k
  retired as experimental).
- Generic tool repo: https://github.com/joegaffey/car-lod-workbench.
- Import work is a separate session following
  `docs/features/lancia-delta-evo2-import.md`: bake LOD0 20k for the current
  single-LOD game, keep the LOD GLBs for future runtime LOD support, and keep
  all changes generic (no car-specific code paths in renderer/compiler/web/
  physics). `.agents/skills/import-car/SKILL.md` now records the generic
  LOD-first fixture conventions.
- No runtime/schema changes in this staging commit; the import batch owns the
  full gate and PR.

## Car reverse-engineering spike closed (2027-01-02)

- `spike/car-reverse-blender` wrapped up at architect request: `671a0c0`
  (20,679-tri Blender 190E Evo II GLB, renders, build/measure scripts, viewer)
  and `884f953` (report + manifest), with architect sign-off `0dd2240` and
  `6a11eff` removing an erroneous spike self-sign-off. Report:
  `docs/spikes/car-reverse-blender.md`.
- Architect verification: re-ran `compare.py` (IoU side 0.9796, front 0.9933,
  top 0.9977; bbox delta <= 1.1 mm; wheels <= 0.4 mm; 20,679 tris),
  `git diff --check`, and `check-agent-sync.py`; only `docs/spikes/**` changed;
  branch not pushed.
- Decision: model not promoted and no test share; branch/worktree parked
  locally. Retain the measurement, compare, render, and viewer harness
  (`extract.py`, `compare.py`, `render_glb.py`, `viewer.*`) for the new car LOD
  pipeline.
- Next: build a broad car set with consistent LODs from permissively licensed
  high-poly masters (planned tiers: Hero 35-45k high-end only; LOD0 20k;
  LOD1 10k; LOD2 5k; optional LOD3 2k). Runtime LOD support is a future
  feature. Candidate masters to confirm with the product owner: Lancia Delta HF
  Integrale Evo 2 (CC BY 4.0, 149.6k tris), BMW M3 E30 (CC BY 4.0, 460.9k
  tris), BMW 3-Series E30 (CC BY 4.0, 652.5k tris), Toyota AE86 (CC BY 4.0),
  and Khronos CarConcept (CC BY 4.0, pipeline smoke test).

## Conifer card tree promotion (2027-01-01)

- `spike/conifer-cards-klamtii` accepted by the product owner and promoted via
  ADR-0035 on `feat/conifer-card-trees`: Klamtii graded 512x512 fir/spruce
  cards (permissive licence, notices added), fixed-90-degree near crossed
  cards, single far camera-facing billboard with 55/45 m hysteresis, 1-6 m near
  dither and 98/135/175 m far dither fade, 9% root sink, planted gentle wind,
  unique 4.6 m placement spacing.
- Track-ed previews/exports Klamtii card trees as authored `trees` placements
  (no 3D `prop_tree_*` visuals); `col_prop` trunk collision is retained.
  `track-pack` encodes placements in a synthetic `tree_placements` mesh (no
  `SCHEMA_VERSION` change); `sim-render` renders authored cards with the new
  conifer card system in Drive/TrackViewer; Loop Spline Point Terrain is
  re-exported and re-baked.
- Follow-ups: runtime atlas size (~7.7 MB wasm), track-ed preview atlas hash
  sync, old generated tracks keep 3D trees until re-exported, XR per-eye tier
  selection.

## Road car light fixes and attributions (2026-12-31)

- Split source lights into `body_lights` (static textured non-lens lights)
  and `body_lens` (textured and untextured lens meshes); renderer splits
  `body_lens` brake/reverse triangles with relaxed lens-colour thresholds and
  skips the legacy `body` rear-light heuristic when `body_lens` exists.
- Routing fixed for all five OUTPISTON cars: `BODY_mm_lights` main clusters
  and lens nodes go to textured `body_lens`; `BRAKES_BOOT` and per-side
  `BRAKES_LEFT`/`BRAKES_RIGHT` route to opaque-red brake lens geometry; blank
  S2000 taillight covers route to red `body_lens`; headlight lens covers stay
  in `body_glass` with a light tint. Clio's `TAILLIGHT_LENS_BOOT` inner strips
  are textured `body_lens` (not static), so reverse uses the full cluster and
  boot chrome stays unlit.
- Clio Cup rear lights confirmed good by product owner (reverse/brake cluster
  and clasps); all five car packs re-baked and scoped tests pass.
- Clio Cup headlights fixed: `HEADLIGHT_LENS_*_mm_windows` nodes use the
  textured `Vehicle_Exterior_mm_windows` material whose headlight UV region is
  dark/transparent; windows-material headlight lenses now route to `body_glass`
  with the light `HEADLIGHT_LENS_GLASS_COLOR` tint instead of dark tinted
  `body_lens`, while Clio taillights/`TAILLIGHT_LENS_BOOT` stay in textured
  `body_lens` and `_mm_lights` headlight lenses stay in `body_lens`. Clio pack
  re-baked; scoped tests pass; garage render verified light headlights.
- Fixed incorrect tyre/tread texture orientation and missing wheel detail on the
  new imported road cars: the GLB importer now selects the source `texCoord`
  set, applies `KHR_texture_transform`, honours sampler wrap modes in
  vertex-colour sampling, groups body primitives by source image, and builds a
  single wheel atlas covering the distinct wheel source images (Clio 4,
  Mercedes 3, Shelby 3, S2000 4, Lotus 4) with per-tile repeat/clamp/mirror
  remapping. The wheel atlas is emitted even for no-`--textures` bakes, keeping
  the body merged/vertex-painted while restoring rim/tyre/rotor textures;
  opaque wheel materials force source alpha to 255 (masked materials keep
  alpha). Added synthetic transform/texCoord/wrap, atlas, no-texture wheel
  attachment, and opaque-alpha coverage. Re-baked all five new-car packs and
  verified local wheel close-ups (Clio Michelin sidewall/tread/rotor, Mercedes,
  S2000, Lotus, Shelby); scoped asset/compiler/track-pack tests and all-targets
  clippy pass. No contract or renderer change.
- Added researched per-car paint palettes for the nine recolorable cars and
  moved palette resolution into the renderer keyed by car id (fallback generic
  palette kept for factory-livery/unknown cars). Research basis: FD RX-7
  production/JDM colour data (Hagerty, The JDM Registry), 1967 Shelby GT500
  production colours (1967 Shelby Research Group), 2009 S2000 palette plus
  S2000.club production counts, 2010 Camaro SS factory colours (Deckard
  Conejo), 190E 16v/Evo II colours (Mercedes-Benz media, project190/mb190),
  official 2013 Clio R.S./Cup palette, Lotus 3-Eleven launch/brand schemes,
  and global sports-car colour popularity for Skort. Pruned near-duplicate
  swatches (RX-7 8, Deckard 9, Skort 10, Mercedes 8, Shelby 8, S2000 7, Clio 5,
  Lotus 8); `paint_options(bay)`/set-paint/recolor/Drive paths use each car's
  palette, garage rebuilds swatches on car switches, and all nine recolorable
  cars use distinct non-white default paints (Vintage Red, Aqua Blue Metallic,
  Copper Orange, Blue-Black Metallic, Lime Gold, Silverstone Metallic, Liquid
  Yellow, Metallic Green, Montego Blue Mica; Mazda RX-7 and Skort are now
  explicit catalog paintable entries). Scoped render tests, web node tests,
  and focused viewer specs pass.
- Added an icon-only fullscreen toggle beside the hamburger menu on Drive,
  Garage, and Track Viewer via shared `setupMenu()` (`#fullscreen-open`,
  enter/exit SVG states, `aria-label`/`title` and `aria-pressed` synced on
  `fullscreenchange`, safe rejected-promise handling). It hides when the
  Fullscreen API is unavailable and when running as an installed PWA
  (standalone/minimal-ui/window-controls-overlay display modes, iOS
  `navigator.standalone`, Android TWA referrer) via JS plus CSS media-query
  fallback. Updated/focused `menu-ui` and `mobile-ui` specs pass (12 viewer
  tests) plus 211 web node tests; visual check confirmed the button beside the
  menu at local Vite `:3004`.
- Added `web/vite.config.ts` and `npm --prefix web run dev` for the LAN Vite
  dev preview on `0.0.0.0:3004` (dev-only; live viewer `main.ts` and
  `physics-worker.ts`, no-cache self-unregistering `/web/sw.js` stub, repo-root
  static/fixtures; production remains esbuild/Pages). README documents it.
  Running on the dev server at `http://192.168.1.32:3004/`.
- Root-fixed Drive cars sinking into the road: `sim-core` now adds per-wheel
  static suspension preload (corner share `mass * gravity / 4` divided by
  spring rate, capped at travel) to the suspension rest length in `Vehicle`
  construction and setup/tuning refresh, so the chassis origin rests at the
  asset ground plane (`position.y ≈ 0` on flat ground) while suspension still
  moves dynamically around that equilibrium. Removed the previous renderer
  whole-rig/average-compression compensation; Drive poses are drawn directly
  from physics again with rigid authored wheel-to-body alignment and no wheel
  arch clipping. Verified Vite rest heights (~0 for all road cars, 4 contacts)
  and visual wheel seating; scoped sim-core/sim-render/sim-worker tests,
  clippy, and fmt pass. Garage placement unchanged.
- Updated the playable `fixtures/tracks/loop-spline-point-terrain/` track
  fixture to the latest track-ed `lapster-forest-spline.json` project, which
  adds `armco-left/right` and `fence-left/right` roadside rails (4 runs each
  for Armco, 5 for fence). Re-exported `track.glb`/`track.json` via track-ed's
  hosted Download button and re-baked `pack.sima` (35,384,024 bytes); Vite
  drive render verified Armco/fence geometry visible along the start straight.
  Fixture README records SHAs/stats; track-pack fixture tests pass.
- Replaced pending attribution placeholders with verified OUTPISTON Sketchfab
  CC BY-NC-SA 4.0 credits for Shelby GT500, Honda S2000 GT, Renault Clio Cup,
  and Lotus 3-Eleven; footer and fixture READMEs updated.
- Updated `web/track-ed-src` to `39b776d` (terrain-following walls + Armco/mesh
  fence roadside structures, including the generated
  `fixtures/projects/lapster-forest-spline.json` track fixture).
- Promoted the skidpad road texture and road-aligned UVs into `track-ed` as
  its default GLB export (`web/track-ed-src` now at `36e207e`): the baked
  road UVs map U across the road (`-lateral / 15`) and V along the centreline
  (~7.73 m whole-number tiles on closed loops); exporter gives asphalt/dirt
  road-aligned TEXCOORD_0 while grass/kerbs/walls remain world-planar and the
  racing line keeps its authored mapping. The exporter embeds the exact
  512x256 skidpad `tracknew.DDS` PNG as the default asphalt base-colour image
  (image 0), keeping dirt's procedural 256x256 tarmac. Re-exported
  `fixtures/tracks/loop-spline-point-terrain/` from track-ed's default
  exporter and re-baked `pack.sima` (35,646,232 bytes, SHA-256 `06c6b284…`)
  with no manual texture post-override; track-ed 232 tests + build and
  track-pack/asset-compiler tests pass. Local Vite visual check confirmed the
  road texture follows the road direction. Note TD-0043's skidpad texture
  provenance/licensing caveat applies to this embedded texture.

## Additional road car imports (2026-12-30)

- Recorded Merc/GP67 import learnings in `.agents/skills/import-car/SKILL.md`
  (LOD_A node naming, STEERING_WHEEL skip, standard glass/MIRROR_GLASS, CAB/
  INTERIOR split, paintable normalization, wheel assembly variants, negative
  scale winding, calibration/isometric checks).
- Imported four paintable road cars from `car_models/*.zip` with real-car-inspired
  `setup.json` tunes (attributions resolved 2026-12-31 as OUTPISTON, CC BY-NC-SA):
  - `shelby-gt500` (1760 kg, V8, RWD; TYRE/ROTOR merged into WHEEL corner nodes),
  - `honda-s2000-gt` (1250 kg, I4, RWD),
  - `renault-clio-cup` (1060 kg, I4, FWD via new `bake-glb --drive-layout front`),
  - `lotus-3-eleven` (900 kg, V6, RWD; corner ROTOR nodes holding full wheel
    assemblies recognized as road wheels).
- GLB importer: flips triangle winding for negative-determinant transforms,
  merges Shelby's separate TYRE/ROTOR nodes into WHEEL corners, recognizes
  wheel assemblies carrying `_mm_wheel` material, keeps `mm_ext` glass-named
  painted trim out of `body_glass`.
- Web: catalog entries after existing road cars (paintable red default), V6
  cylinder mapping/fallback audio profile, audio mappings using existing
  recorded samples, per-car physics browser specs; `index.html` mirrors the
  four cars. Web node tests 210 pass; scoped asset/render tests pass.
- Car Calibration exports baked for Clio Cup, Shelby GT500, Honda S2000 GT, and
  Lotus 3-Eleven (cameras, dial offsets, collision boxes, steering-wheel
  placement/scale). Removed the Shelby's original interior steering-wheel
  assembly from its fixture GLB so only the shared wheel remains. Source zips
  under `car_models/` stay untracked; attribution/license for the four new cars
  is recorded in each fixture README and the site footer.
## Mercedes 190E Evo II and rendering polish (2026-12-30)

- Imported the 1990 Mercedes-Benz 190E 2.5-16 Evolution II as a paintable road car
  (`fixtures/cars/mercedes-190e-evo2/`): real-scale GLB from the OUTPISTON Sketchfab
  model (CC BY-NC-SA, attribution recorded), normalized vertex-paint body, wheel
  tyre/rotor geometry merged into wheels, sport road setup (1340 kg, 2.5L I4,
  5-speed, LSD), catalog/audio entry (inline-4 sample), physics spec, and
  calibration export (`calibration.json`).
- GLB importer: skips source `STEERING_WHEEL` nodes (not a fifth road wheel; shared
  wheel used), maps bright/non-standard source glass to the standard dark glass
  colour, routes `MIRROR_GLASS` to opaque body geometry, and splits `_CAB`/`INTERIOR`
  nodes into a `body_cabin` mesh hidden outside local cockpit/XR views.
- Fixed Mercedes isometric window flicker: glass/interior z-fighting resolved with
  per-mode camera near planes (isometric 2.0 m, chase/orbit 0.25 m, cockpit/bonnet
  0.1 m; far 5000) via `Camera::view_proj_with_near` and renderer depth-range state.
- Toned down toon shading globally: outline width reduced from 0.04 to 0.01, toon
  ramp softened with smoothstep bands + continuous diffuse blend (wheels/grass/
  foliage unchanged).
- `body_cabin` interior meshes follow the car in local/remote/style updates and are
  hidden outside local cockpit/XR; Mercedes suppresses the synthetic dashboard
  bulkhead/cowl while keeping all dial geometry.
- Tuned and baked Car Calibration exports for RX7, RX7 drift, Skort, Deckard, and
  GP67 cars (Cavallo, Guthrie, Kuiper, Mango, Murasama); Speed Dreams build script
  accepts an optional calibration file.
- Verification: cargo fmt/clippy/workspace tests/wasm; web node tests 204; full
  viewer (known local SwiftShader screenshot diffs); WebGL2 fallback; Drive XR.

## Steering wheel placement calibration (2026-12-30)

- Accepted ADR-0034: additive optional `CarCalibration.steering_wheel`
  (`position` car-local metres, `rotation_deg` XYZ euler degrees applied
  X then Y then Z, uniform `scale` defaulting to 1.0). Wheel plane is model
  local XY facing +Z; steering spins about model-local Z before placement.
- Extracted the shared sports steering wheel model to
  `fixtures/steering-wheels/sport_steering_wheel.glb`. `asset-compiler` now
  embeds it into every car pack (GLB and Speed Dreams bake paths) as a single
  vertex-coloured `steering_wheel` mesh (`imported_steering_wheel` material),
  with `CarVisual.steering_wheel` holding the calibration placement or a
  derived car-local fallback. The source bump-only leather image is not
  imported. All car fixture packs rebuilt.
- `sim-render` resolves `steering_wheel`, applies calibration over the baked
  fallback, spins about local Z in flat and XR update paths, shows the wheel in
  cockpit/interior/XR views and hides it in exterior views, and exposes
  `steering_wheel()` / `set_steering_wheel()` live placement APIs.
- Car Calibration tool gained a Steering wheel section (position, rotation,
  scale) with live preview, validation, and snake_case `steering_wheel` export
  in `calibration.json`.
- Verification: cargo fmt/clippy/workspace tests/wasm; web node tests 203;
  full viewer 161 passed / 1 skipped with the two known local SwiftShader
  screenshot diffs (`garage-viewer`, `track-viewer`); WebGL2 fallback 2 pass;
  Drive XR 7 pass.
- Follow-up fix: default fallback placement now uses the renderer's cockpit-eye
  heuristics so the RX7 wheel sits in front of the dials (z=-0.17 vs dial plane
  -0.22); steering spin direction flipped for left turns and ratio raised to
  12x (~850 deg lock-to-lock); affected car fixture packs rebuilt.
- Per-car calibrations baked for RX7, RX7 drift, Skort, Deckard, Cavallo,
  Guthrie, Kuiper, Mango, and Murasama; GP67 open-wheel fallback wheel sits
  between dash and driver at [0, 0.545, -0.18] with 0.9 scale; Speed Dreams
  build script accepts optional calibration JSON.
- Garage bays render the steering wheel (calibrated placements visible on
  GP67) while keeping cockpit gauges/dials hidden in the exterior garage view;
  Drive/XR still show wheel and gauges in cockpit and hide the wheel outside.

## Skort source dashboard model refresh (2026-12-18)

- Replaced `fixtures/cars/skort/skort.glb` with the latest Car Model
  Workbench export `v_1797554599709_0245b712` ("Dashboard wider + raised
  beveled bottom"); geometry, scene, buffers, meshes, transforms, and extras
  are preserved, with the existing Skort material color normalizations kept
  (paint-red body, orange-red rear lights, dark wheels; dashboard material
  colors unchanged). Workbench source sha256 `7cb258ce…`; new `skort.glb`
  sha256 `b2b080dd…`.
- `asset-compiler` now splits GLB nodes whose uppercase name contains
  `DASHBOARD` into a generic `body_dashboard` mesh with its own
  `imported_dashboard` material, preserving dark source vertex colors; models
  without DASHBOARD nodes are unchanged.
- Renderer suppresses only the synthetic post-import cockpit cowl when a car
  provides `body_dashboard`, while keeping the generated cockpit dials/covers/
  needles/gear; Skort shows the workbench dashboard with working dials. Cars
  without a source dashboard (Mazda RX-7/drift) keep the synthetic fallback and
  67GP interiors keep existing behavior.
- Skort's `Dashboard` / `Dashboard_mirror` materials are normalized to pure
  black `[0.0, 0.0, 0.0, 1.0]` so the source `body_dashboard` matches the
  removed synthetic cowl color (new `skort.glb` sha256 `5cf4ea85…`).
- Rebaked `skort.sima` (39 source parts, 14,566 triangles, 25,750 vertices,
  7 visual meshes, 4 materials; 900 kg mass and 1.9868419 m wheelbase
  unchanged; calibration preserved).
- Verification: cargo fmt/clippy/workspace tests/wasm; web node tests 203;
  full viewer at 2 workers 149 passed / 1 skipped with 12 timing failures that
  all passed on default 1-worker rerun plus 2 known local SwiftShader
  screenshot diffs (`garage-viewer`, `track-viewer`); WebGL2 fallback 2 pass;
  Drive XR 7 pass. Browser check confirmed the Skort cockpit renders the source
  `bay_0_body_dashboard` and generated dial meshes, with no synthetic
  `bay_0_dashboard` cowl.

## Car calibration tool (2026-12-18)

- Accepted ADR-0033: additive optional `AssetManifest.calibration`
  (`CarCalibration`: optional `cockpit_camera`, `bonnet_camera`, `dash`, and
  `collision_box`). Explicit values override render/physics heuristics; old
  packs and schema 4 remain valid.
- Added `asset-compiler bake-glb --calibration <file>` with validation and
  calibration folded into `source_hash`; renderer and physics worker apply
  calibrated camera shots, dial offsets, and the effective collision box.
- Added standalone `/web/car-calibration/` tool (launcher **Tools → Car
  Calibration**, removed from Drive/dev menu): driveable open concrete
  Calibration Bay pad, orbit/turntable drag/zoom/reset, bonnet/cockpit camera
  controls, dash dial offsets, top-down collision pad, wireframe and optional
  semi-transparent collision-box overlay toggles, and calibration JSON
  copy/download.
- Saved and baked Skort's `fixtures/cars/skort/calibration.json`; rebaked
  `skort.sima`.
- Verification: cargo fmt/clippy/workspace tests/wasm; web node tests 203;
  focused calibration/cockpit/camera/dev-menu/track-launcher/Skort specs pass;
  WebGL2 fallback 2 pass; Drive XR 7 pass. Full viewer run at 2 workers had 155
  pass / 1 skipped, with 2 known local SwiftShader screenshot diffs and 6
  timing-sensitive failures that all passed on default 1-worker rerun (28
  passed).

## Skort road car (2026-12-15)

- Imported the latest Car Model Workbench export (`v_1796909202435_469e79d1`)
  as the road car `skort`; source GLB, setup, and baked pack live in
  `fixtures/cars/skort/`.
- Added `bake-glb --scale <factor>` (3.6 normalizes the 0.946 m workbench
  miniature to ~3.4 m / 1.31 m high, matching the other road cars), glass-node
  name detection, and mesh-at-origin wheel centre fallback. The baked setup
  models a race-tuned Mk 2 Escort: 900 kg, 1.987 m wheelbase, ~1.375 m track,
  5-speed, 8500 rpm redline, 0.55 diff.
- Added additive optional `CarTuning.chassis.mass` to `lapster/setup@1` and
  the tuning dialog; legacy setups keep the pack's physics mass.
- Registered Skort in the road catalog/launcher with an inline-4 audio mapping.
  Fixed the Vite dev-server audio base URL trailing-slash rewrite.
- Verification: cargo fmt/clippy/workspace tests/wasm; web node tests 184 pass;
  Playwright viewer 139 pass, 1 skipped (2 unrelated screenshot captures are
  blank locally under the SwiftShader flags; CI skips screenshot assertions);
  WebGL2 fallback 2 pass; Drive XR 7 pass.

## Gamepad input and pause menu (2026-12-16)

- Added Gamepad API support in Drive with auto-configured standard bindings and
  per-device user overrides in Settings > Controls: analog steer/throttle/brake,
  handbrake, clutch, shifts (up/down/neutral/reverse), camera view cycle, reset,
  race Ready, and Pause. Defaults are left-stick steer (deadzone 0.15, left
  positive), RT/LT throttle/brake, A handbrake, B clutch, RB/LB shift, D-pad
  Up/Down neutral/reverse, Y camera, X reset, Start pause; A also triggers
  Ready when the Ready gate is shown. Bindings persist per `gamepad.id` under
  `lapster.gamepad.v1` (dev variant `.dev.v1`) with press-to-capture remap and
  reset-to-auto.
- Multi-device selection ranks standard-mapped/axis-capable controllers first,
  ignores disconnected entries, and exposes a Device picker in Settings >
  Controls with persisted manual override (`selectedDeviceId`) and an Auto
  option, so bogus entries such as a USB speaker cannot mask the real gamepad;
  the device list updates live when a pad wakes on a button press.
- Driving input selector in Settings > Controls (`lapster.driving-input.v1`,
  dev variant `.dev.v1`): `Auto (Wheel → Gamepad → Keyboard)`, `Wheel`,
  `Gamepad`, and `Keyboard`, with a status line showing the active source and
  explicit-fallback text when a selected device is unavailable. Exactly one
  active source owns steering, throttle, brake, clutch, handbrake, and gears;
  non-driving gamepad actions (Pause, Camera, Reset, Ready, menu navigation)
  and keyboard C/R/Esc stay available. Switching away from Wheel stops FFB and
  skips wheel telemetry; an explicit `WheelFfb.setFfbActive` gate prevents both
  mailbox and telemetry from reapplying force while inactive, and FFB resumes
  when Wheel becomes active again.
- Gamepad automatic-gearbox reverse now mirrors keyboard `S`: LT selects
  reverse from rest, brakes while forward, holds neutral when held through a
  stop, and requires release/re-press to reverse; RT brakes while reversing and
  requires release/re-press after a stop to go forward. The manual D-pad
  reverse action remains available.
- Manual gears keep fixed gamepad pedal identities (RT throttle in every gear,
  LT brake) and use the sequential shift pattern `… 1 → N → R` / `R → N → 1`
  across gamepad, wheel, and keyboard shift actions; `N → R` requires the car
  to be stopped and a fresh shift-down press, and the explicit Reverse action
  remains. Drift manual reverse and sequential keyboard/gamepad shifts are
  covered by Playwright tests.
- Single-player pause: Esc and gamepad Start/Pause toggle the ☰ app menu and
  freeze physics (worker and main-thread), AI, race clock, countdown timers,
  audio/remote audio/start-beep contexts (no hanging tone), FFB, and wheel
  updates; Resume/Esc/Start/close resumes. Settings/Tuning opened from the
  paused menu keep play paused until closed, and hidden tabs pause with audio
  suspended. Multiplayer never pauses simulation/audio/race clock; Esc/Start
  still toggles the ☰ menu, and background audio suspends on hidden.
- Basic gamepad navigation for the ☰ menu (D-pad Up/Down focus, A activate, B
  close). `RaceDirector.pause/resume` excludes paused time from elapsed and
  finish times. Audio toggle while paused toggles mute preference; FPS counter
  continues updating while paused.
- Agent workflow: `web` and `editor` worker role cards and the protocol now
  require focused verification only (scoped unit tests plus touched specs);
  workers must not run unfiltered full viewer/editor or workspace-wide suites.
  The architect runs the full batch gate once per batch and PR CI mirrors full
  regression; no separate full-regression test agent was added.
- Verification: cargo fmt/clippy/workspace tests/wasm; web node tests 202; CI
  viewer 156 passed/1 skipped; WebGL2 fallback 2/2; Drive XR 7/7. Local non-CI
  viewer has 2 known SwiftShader screenshot diffs (garage/track viewer).
- Addresses TD-0042.

## Unified start grid and drift races (2026-12-07)

- Accepted ADR-0032: `TrackMetadata.start_grid` is the single pole-first start
  grid; `RaceData` v2 keeps layout/start/finish/sectors (grid removed); asset
  schema 4.
- Free-drive multiplayer and race both spawn on the first N start-grid slots;
  the garage-bay layout remains the garage/empty-grid fallback.
- Skidpad keeps its bay positions, Loop Spline uses its ten-slot AI grid, and
  Drift uses its six visible markers plus a mesh-derived RaceData, making it
  race-ready.
- Re-baked all track/car packs to schema 4; track-ed PR #9 emits the unified
  start grid (merged as `57b5af5`; parent pin updated on `dev`).
- Fixed shared multiplayer standings to apply the same start-grid offset rule
  as the AI RaceDirector, so positions update correctly across the start line.
- Result rows refresh while visible, so AI cars finishing after the player get
  their real times; multiplayer final results show every finisher and a dash
  only for cars that never finished.
- Full gate green; PR #100 merged to `dev` (`cd8694b`).

## Multiplayer races (2026-12-06)

- Accepted ADR-0031: ready/unanimous start, room laps (creator, default 5,
  1-10), a 5 s countdown, spectators, shared client-ranked standings/results, a
  strict-majority quit vote, a rematch ready cycle, and the same manual Ready
  gate for single-player AI races.
- Room mode: free drive (default, garage bays, no ready/standings) or race,
  fixed by the creator at room creation; free drive preserves the prior
  multiplayer behavior.
- The relay coordinates the race lifecycle and relays client-reported progress;
  it does not rank. Clients rank with the AI race director's ordering rules.
- Inputs: Enter, on-screen/touch, and a configurable WebHID wheel button;
  gamepad support is deferred.
- Implemented on `feat/multiplayer-races`; full gate green; PR pending.

## Multiplayer contact (2026-12-05)

- Accepted ADR-0030: each client simulates only its own car and treats remote
  cars as collidable kinematic proxies; each client applies contact to itself.
  Proxy is the multiplayer default; `?contact=observe` is a hidden rollback.
- Shared multiplayer render/contact timeline is 30 ms; stale remotes (>250 ms)
  become translucent non-colliding ghosts and recover after 500 ms.
- One car per room; proxy mass/inertia/contact box come from the shared car
  pack; no snapshot or net-protocol change.
- Validated on two real devices (mutual shove, ghost, stability); 50 ms felt
  slightly laggy, 30 ms reads right.
- Merged to `dev` (PR #97, `6623789`) and deployed to the dev preview
  (`dev-6623789`). Released to production via PR #99 (`42d7cd3`).

## Drift RX-7 demo (2026-12-04)

- Added a `Drift` car category, catalog filtering, and a separate
  `mazda-rx7-drift` pack with a body livery and a drift setup/tyre compound.
- No drift-specific physics: handling is chassis/suspension/engine/gearing,
  the rear drift tyre, and a generic differential lock. The Drift car runs a
  welded diff; the stock RX-7 stays open. Setup exposes `Differential lock`
  (0 open, intermediate LSD, 1 welded).
- Drift assist defaults are TC/ESC off, Auto gears/Auto clutch off, ABS on;
  Road/GP keep their existing defaults. The stock RX-7 is untouched.
- Added a generic per-car rev limiter at the existing redline with a fuel-cut
  audio cue, and wheel FFB rear-slip/yaw cues with per-category feel defaults.
- Fixed the drift GLB body grouping so the cockpit synthesises the dashboard,
  brake/reverse lights, and stock dial layout; the cockpit camera matches the
  stock RX-7.
- `Wireless wheel` devices auto-reconnect on reload via granted WebHID
  `getDevices()`; a saved wheel profile restores mappings/calibration.
- Verified: cargo fmt/clippy/workspace tests, wasm check, web node tests, and
  the Playwright viewer/XR gates (see the PR verification comment).
- Released to production via PR #99 (`42d7cd3`).

## Resume checklist

```bash
# Run these from the repository root.
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p sim-types -p sim-asset -p sim-core -p sim-render -p sim-worker \
  -p track-pack-wasm --target wasm32-unknown-unknown

npm --prefix web ci
npm --prefix web test
npm --prefix web run test:viewer
```

Build the browser wasm and pages:

```bash
npm --prefix web run build:viewer
```

Run the local site:

```bash
# From the repository root:
python3 -m http.server 8123 --bind 127.0.0.1
```

Pages:

- Drive: `http://127.0.0.1:8123/web/drive/`
- Garage: `http://127.0.0.1:8123/web/garage/` (concrete studio; add
  `?garage=showroom` for the track-backed showroom)
- Track: `http://127.0.0.1:8123/web/track-viewer/`

Expected browser: Chromium/Chrome. WebGPU is used when available; WebGL2 is the
fallback.

Deployment:

- Live site: https://joegaffey.com/lapster/
- Dev preview: https://joegaffey.com/lapster-dev/ via
  `gh workflow run pages.yml -R joegaffey/lapster-dev -f ref=<branch-or-tag>`

## Current focus

- VR T3e.1 verification (2026-12-04): product-owner smoke passed on Samsung S25
  Android Chrome (3DoF, smooth; the DOM FPS HUD is flat-only, so there is no
  in-headset readout) and desktop Chrome + Samsung Odyssey via Oasis on Windows
  11 (6DoF, stereo, ~90 fps observed). FFR on/off, an explicit 72/90
  target-rate request, and Quest-class GPU memory remain unmeasured and are
  deferred under TD-0029. The batch is released to production as `9e57c0b`
  (PR #94); production Drive and hosted track-ed were verified after deploy.
- Conifer billboard spike: `spike/conifer-billboards` (`a13ed49`) is a literal
  port of the supplied demo: four 512x512 variant textures from the exact
  canvas painter (variant 3 gold, ~25%), three crossed 6.4x8.5 m alpha-cutout
  cards with a baked trunk, unlit alpha-test-0.2 material, the exact sway
  formula in the tree-local frame, and demo-style 0.5..1.2 per-tree scale.
  Placement/counts are unchanged; bushes and near-field foliage keep the leaf
  look. Scoped checks pass: 98 `sim-render` tests, clippy, wasm, and the LAN/dev
  browser look. The Tint uniform-flow fix (`a13ed49`: flat `kind`, one
  unconditional texture sample) is deployed; WebGPU/Tint validates and the
  shader no longer blanks the preview. Signed off as `test`; dev preview
  deployed from
  `ref=spike/conifer-billboards`. Not merged. Remaining deltas: 512 variant
  cells, no separate 3D cylinder trunk, no per-instance tilt, engine distance
  fade, and the unlicensed-demo permission/attribution question. Promotion must
  update the stale `mass.trees.instances > 100_000` viewer assertion and settle
  those deltas.
- The legacy procedural track editor was removed under ADR-0025: page, tests,
  Rust bake module, editor-only wasm APIs, dev menu, build/Pages entries,
  Playwright project, and CI smoke job. The hosted track-ed editor remains the
  only editor path. Unexported `lapster/track-editor.project.v6` browser data is
  unsupported by product-owner decision.
- Track surface blending now hard-cuts tarmac-to-dirt and applies soft blending
  only at the dirt-to-grass boundary; white-left/yellow-right edge lines remain.
- Per-car opponent audio is implemented on `feat/car-audio` (worktree
  `/home/joe/code/lapster-car-audio`), stacked on merged categories PR #82.
  The player keeps the EngineSim voice. Opponent audio defaults to one
  nearest-AI EngineSim voice on the player's AudioContext; a persisted 0-5
  "Opponent audio" app-menu setting (`lapster.audio.aiVoices.v1`, default 1)
  selects off, nearest (1), or 2-5 per-slot voices. Opponent voices use the AI
  car's catalog engine profile and a 250 m distance cutoff. The lite oscillator
  path is diagnostic only. Scoped unit and ai-audio/audio browser tests pass;
  sampled opponent engine loops remain a future asset batch.
- Car categories are implemented on `feat/car-categories` (worktree
  `/home/joe/code/lapster-car-categories`) through the local same-category
  grid batch. ADR-0022 is accepted. Car packs carry an optional
  `road`/`gp67` manifest category; the launcher selects a category; the garage
  and multiplayer lobby filter to it; AI opponents load their own car packs
  from the same category; and Drive renders one rig per slot with per-slot
  paint. Gate so far: cargo fmt, workspace clippy, workspace tests, wasm
  check, 128 web unit tests, and the full default viewer project (101 passed,
  4 skipped after the PWA href fix) plus the two WebGL2 fallback tests. The
  multiplayer same-category batch (relay room identity plus per-player remote
  cars) is not implemented yet; see TD-0025.
- Tyre-smoke realism is implemented on `feat/tyre-smoke-realism` (PR #81):
  smoke onset now sits above peak-grip slip, uses a squared onset curve, lowers
  asphalt smoke rate/size/life/alpha, and reduces front-wheel contribution. The
  full gate passed (130 viewer / 1 skipped, WebGL2 2/2) and manual LAN
  validation passed after resetting dev tuning. Awaiting merge to `dev`.
- The ten-car AI grid batch is merged to `dev` as PR #77 (`cb9dee7`): nine AI is
  the new maximum, the default stays three, track-ed and `track-pack` accept
  ten grid slots, the renderer supports nine remote rigs, and both race
  fixtures were re-exported and re-baked. See ADR-0021. The branch merged the
  collision-box and menu `dev` state; the combined gate passed (307 Rust, 117
  web unit, 130 viewer / 1 skipped, WebGL2 2/2, track-ed 221 / 1 skipped, hosted
  build and smoke). The hosted smoke assertion was the only failure and was
  fixed to expect ten slots. The track-ed exporter is merged to track-ed `main`
  as PR #8 (`a6f4db3`), and the parent pin is repointed from `2c459aa` to
  `a6f4db3`. The batch is released to `main` as `a8dc7db` (PR #79), and `dev` is
  synced to it. Product-owner browser verification passed for `?ai=9`; the
  3-vs-9 probe held 500 Hz with 0 dropped ticks (p99 0.275 ms, ~2.4x draw
  calls/triangles), so no physics debt was filed. See ADR-0021 Verification.
- Online contact is staged on `feat/online-contact`, created from `dev` at
  `a4b82a7`. 3A (this batch) adds deterministic player/AI contact in the
  physics worker under ADR-0019. 3B (later) adds non-authoritative online
  observation under ADR-0020, which is still proposed. The field stays at three
  AI for 3A; a 20+ car grid is a later product direction and a separate
  profiling/limits batch. See `docs/features/online-contact.md`.
- Race-grid polish is now in the same batch: clamp grid columns toward the
  centreline, start the player last, and show all AI cars during the countdown.
  See `docs/features/race-grid-and-countdown.md`.
- Deckard textured paint is merged to `dev` as PR #68, and the follow-up bay
  order is PR #69: the existing ten-colour
  garage picker now works for the Deckard via an opt-in catalog flag and a
  renderer texture path that repaints only red body-paint texels. The other
  textured cars stay factory livery, the default Deckard colour is Red, and
  the selected index follows the Garage -> Drive `paint` link. The Deckard now
  occupies bay 2, immediately after the Mazda RX-7. See ADR-0018.
- The root page is now both the public landing and launcher. It carries the
  Drive/Race panels, selected car, separate track selections, Track Editor and
  Tools. `/web/` is a compatibility redirect to the root. The Pages build
  substitutes the root version marker. Tests target `/` for the launcher.
- Start-menu cleanup is merged to `dev` as `6f5baa4` (PR #59): Drive and Race launch
  panels replace the car/track link wall, the selected car opens the Garage,
  Drive uses `race=0` solo mode, Race is limited to Loop Spline Point Terrain
  and marked under development, Track Editor is a main panel, and developer
  views sit under Tools. Drive and Race track selections persist separately.
  Full gate: 245 Rust tests, 76 web tests, 117 viewer passed / 4 skipped, and
  WebGL2 2/2.
- AI motion smoothing is merged to `dev` (PR #54) and released to `main` via
  PR #65: 62.5 Hz AI frames, 40 ms
  interpolation, 20 Hz race state, AI steering rate 3/s, and a configurable
  player steering rate (default 6/s, wheel direct). AI frames are batched into
  one `ai_states` worker message. Graphics adds Tyre effects High/Low/Off, an
  output-resolution readout, and a 50% manual render-scale floor. Full gate
  passed: 233 Rust tests, 76 web tests, 113 viewer passed / 4 skipped, and the
  two WebGL2 fallback tests.
- Concrete garage replaces the Garage showroom on `feat/concrete-garage`
  (from `dev` at `0754a7c`): an eight-car single-line concrete studio with
  overhead spot lights, a procedural floor, a ten-colour paint picker for the
  Mazda, Drive paint propagation, and the Drive flat wheel shading in the
  studio. The Mazda appears once; all six 67GP cars and the Deckard are in the
  catalogue. The old `?garage=showroom` fallback and the showroom
  `GarageViewer::create` constructor are removed. ADR-0016 is superseded by
  ADR-0017. Full gate green; merged to `dev` as `6cb1f3a` (PR #55).
- Garage follow-ups are merged to `dev`: selected-first on-demand car loading
  with a centered loading indicator (`35cf2bb`, PR #60), WebGPU geometry and
  per-mesh model uploads via `queue.write_buffer` (`67dec0f`/`36201bc`, PRs
  #61/#62), and per-bay lights that stay off until a car loads and then flicker
  on over 0.9 s (`0e4cfd1`, PR #63). The default smoke test was scoped to the
  selected bay (`b7e45ae`, PR #58).
- GenkiGrip wheel normal repair: the four 309-vertex GP67 packs lose Assimp's
  zero-length and reversed-winding duplicate normals/triangles in the Speed
  Dreams bake. Audit is now 0 flipped / 0 zero per wheel (was 254 / 480 across
  850 triangles); the rebuilt packs retain the GENKIGRIP design and branding.
  The Wheel Lab is under launcher Tools. The bake now repairs missing/zero
  Legspin source normals too; the current 500 packs remain unchanged and a
  dry-run rebuild audits clean.
- Loop Spline Point Terrain is added as a fixture and public track option on
  `feat/loop-spline-point-terrain`: 27 MB baked pack, 8 grid slots, and the
  `section-1` race layout. Follow-up `feat/smooth-loop-spline-terrain` raises
  the spline sample density to 32 for a smoother road ribbon.
- AI opponents batch is merged to `dev` as `fc4fdf3` (PR #49): one AI on
  race-ready tracks, simulated in the physics worker, rendered through the
  remote-car path, with no car-to-car contact.
- AI field batch is merged to `dev` as `670312f` (PR #50): three AI by default,
  `?ai=0..3`, `?aiPace=chill|club|fast`, `AiPace` scaling, `AI N` HUD, and
  `aiCount` diagnostics.
- AI race batch is merged to `dev` as `3f83bc8` (PR #52): player grid start,
  countdown, live positions, three laps, and results.
- Editor consolidation is active. `docs/editor-consolidation-report.md` records
  the analysis; ADR-0007 promotes track-ed as the sole editor and ADR-0008
  defers layouts as a future route layer. `docs/features/editor-consolidation-plan.md`
  is the execution plan. A1 and C1–C3 are done: the hidden Kerbs/Walls/Props
  authoring UI is removed from track-ed (`d466d94`), Roadside is the only
  decoration path, and Lapster now has a hosted track-ed Playwright smoke plus
  `track-ed`/`track-ed-hosted` CI jobs, `npm audit` and pin/notice gates. A2/A3
  are also done: `attachEditing` and `createTrackView` are split into
  `editing/` and `scene/` modules behind thin facades. B1 autosave is done and
  B3 is decided in ADR-0010 as a one-release read-only legacy window: the
  legacy nav card is removed and the page carries an export/re-author notice.
  D1 benchmarked a deterministic 10-section venue: ~8.4 s bake and re-bake,
  ~1.5 s validate, ~1.7 s export, so D2 (kernel optimisation, then a Worker)
  is warranted before any Rust/wasm port. Remove the legacy editor only after
  the deprecation window closes (review 2026-12-20).
- Production release **`9a02580`** (PRs #40/#41) ships the consolidation:
  track-ed `main` `cc410dc`, A1/A2/A3/B1/B3/C1–C3/D1, hosted track-ed autosave
  and the legacy-page deprecation notice. The landing's legacy card was
  removed in the #41 hotfix (the `/lapster/` landing is built from the root
  `index.html`).
- track-ed is released to production from `main` (`16da199`, PR #36; latest
  release `9a02580`). The
  shared `crates/track-pack` compiler and `track-pack-wasm` power the hosted
  track-ed **Test drive** and `web/track-import/`; Drive resolves
  `?track=track-ed` from the local pack key `lapster.track-ed.v1`. The
  submodule is pinned to track-ed `main` (`cc410dc` as of production
  `9a02580`), and the Pages build ships
  its notices and licenses. The racing line samples the baked asphalt surface
  (track-ed PR #3). ADR 0006 records the hosting and compiler decision. The
  legacy procedural editor remains as **Legacy Track Editor**; removal is gated
  per ADR-0007 on migration, autosave, CI coverage and a final parity check.
  Production Test drive and the hosted page were verified after the hotfix
  deploy.
- Venue graph rebuild is integrated on `dev` (PR #26). The `@5` phases
  added a canonical graph, decoration paths, and a project editor API. ADR 0003
  resets the model to `lapster/track-project@6` (global points, open/closed
  sections, route legs, loose ends, decoration fraction chains), and ADR 0004
  replaces Catmull-Rom with a cubic B-spline: all authored control points are
  off-curve handles; start/finish and junction contact points are derived on the
  road. The render side is migrated and green (70 tests); the web editor boots
  on `@6`, selects/drags points and sections, persists the project, draws the
  control polygon and dotted contact lines, and has the core point-editing
  tools: click the road to insert, delete, and set start/finish, with point
  details/actions in a non-modal point-editor dialog. Decoration editing is
  mode-based: `Points | Kerbs | Props`, with renderer-derived lane rails,
  baked-default import, click-to-select, endpoint-handle resize, a single-item
  inspector for properties/delete, paint on empty rails, overlap errors, and
  persistence. Section overlays sample at route density (TD-0005 resolved).
  Step 0b is integrated on `dev` (`aae590d`): derived junction contacts,
  capped loose-end branches, partial/wrapped route legs, cross-section and
  seam-wrapped decoration chains, and a Make junction editor action.
  Seam-wrapped decoration authoring is complete and merged to `dev` in PR #27
  (`ff67366`): paint across the closed-section seam and endpoint drag across
  the seam both produce a wrapped leg, with Playwright coverage.
  Junction road geometry is still a gap in the legacy editor on `dev`, but it
  is superseded by track-ed's working planar-arrangement junction bake
  (ADR-0007). Do not continue legacy Phase 3d junction work; hosted track-ed is
  the supported path. The independent non-route section/cap shading fix merged
  in PR #29 (`fix/track-section-shading`). Legacy TD-0006 custom-lane and
  junction-chain work is deferred and becomes moot when the legacy editor is
  removed. Per-point width is deferred (TD-0002, TD-0003).
- Imported track rendering is on `feat/imported-track-rendering` (renderer-only,
  editor-independent): GLB imports carry procedural tarmac/grass textures, UVs,
  outline extras, and a distant mountain backdrop, and get screen-space Bayer
  dither fringes at asphalt/dirt/grass boundaries. This is the path track-ed
  exports render through in Lapster.
- Relay multiplayer prototype is working: rooms up to four players, optional
  password, 30 Hz snapshots, interpolation, garage-bay spawns, remote smoke and
  audio. No server physics, car-to-car collision, or automated two-browser test
  yet.
- Next: execute `docs/features/editor-consolidation-plan.md` — remove hidden
  legacy authoring UI from track-ed, split `attachEditing`/`createTrackView`,
  add hosted browser smoke and CI/dependency gates, add autosave, decide legacy
  project migration, then remove the legacy editor. Legacy Phase 3d junction
  work is superseded by track-ed (ADR-0007) and must not be continued. After
  consolidation: Speed Dreams physics, wheel/FFB hardware validation, and CP7
  HID/audio integration.

## Track race MVP resume checkpoint

Branch: `feat/track-race-mvp`, created from `dev`.

- Documentation commit: `6fea5dd` (plan, ADR-0011, registry and progress
  updates).
- `origin/dev` is merged in as `6e94c69` (PR #43, 67GP Guthrie Eagle car).
  There were no conflicts with this branch or the foundation work.
- The contract/compiler foundation is committed on this branch:
  - `sim-types`: `RaceData`, `Layout`, `StartFinish`, `ChunkKind::Race`,
    optional `EntryPoints.race`.
  - `sim-asset`: `Pack::track_race_owned()`.
  - `track-pack`: `sim-track-glb-v1`/`v2` optional race parsing, validation,
    Race chunk and entrypoint.
  - `asset-compiler` and `sim-render`: `race: None` constructor fixes.
  - web loader: optional Race entrypoint support and tests.
  - TS mirror: `web/src/contracts/race.ts`.
  - runtime exposure: `DriveViewer.race()`, plus `raceAvailable`, `layoutId`,
    and `trackSourceHash` in telemetry.
  - web identity: `trackIdentity()` in the pack loader, `RaceView` /
    `parseRaceView`, and contract tests.
  - architect role card/adapter: `web/src/contracts/**` directory permission
    (ADR-0012); confirmed after the server restart.
- After the dev merge and the runtime exposure batch, the full gate passed:
  `cargo fmt --check`, `cargo test --workspace`, workspace clippy, wasm check,
  `npm --prefix web test`, `CI=1 npm --prefix web run test:viewer`
  (105 passed, 1 skipped), the WebGL2 fallback tests, and
  `python3 scripts/check-agent-sync.py`.
- Resolved: the TS mirror exists, the generic contract-root permission works,
  and the grid-inside-road and start/finish-fraction validations are in place.
- Track-ed implicit-layout export is merged into track-ed `main` as
  `e087ee1` (PR #6):
  - closed spawn sections emit the optional `race` block in
    `sim-track-glb-v2` with a centreline layout, start/finish, 8 grid slots,
    and 4 sectors;
  - open spawn sections omit `race` with a warning;
  - track-ed scope docs and the GLB manifest schema were updated.
- The parent `web/track-ed-src` pin is updated to `e087ee1`; the hosted-track-ed
  Test drive now asserts `race()` availability, 8 grid slots, and 4 sectors.
- The race-ready demo fixture is committed at `fixtures/tracks/race-loop/`:
  `project.json` from track-ed's loop project, generated `track.json`/`track.glb`,
  baked `pack.sima`, and a README. The pack carries layout `main`, 180 points,
  8 grid slots, and 4 sectors.
- The launcher exposes **Race Loop** through
  `web/src/ui/track-selection.ts` and `web/index.html`; Drive resolves
  `?track=race-loop`. The default remains Skidpad.
- Coverage: `crates/track-pack/tests/race_loop_fixture.rs` proves the checked-in
  pack matches a fresh compile and carries race data; web pack-loader tests
  cover the Race entrypoint and `chunkBytes("Race")`; `web/tests/race-loop.spec.ts`
  covers launcher selection and the runtime race view; the default Skidpad test
  asserts race-unavailable.
- Final full gate passed: cargo fmt/clippy/workspace tests/wasm; parent
  `npm test` (50); `CI=1 npm --prefix web run test:viewer` (106 passed,
  1 skipped); WebGL2 fallback (2/2); track-ed tests (219 passed, 1 skipped) and
  build; agent sync.
- Next: AI driver, race manager, and online-contact follow-ups. The demo fixture
  is the only shipped track with race data; Skidpad, Drift Tracks, and
  `fixtures/tracks/minimal` remain race-unavailable.
- Full details: `docs/features/track-race-mvp.md` §3.1, ADR-0011, and
  ADR-0012.

## Race manager MVP resume checkpoint

Branch: `feat/race-manager`, created from `dev` after PR #44.

- ADR-0013 approves AI racing and online contact as the next direction; `GOALS.md`
  no longer lists AI opponents as a non-goal. AI implementation remains a later
  batch.
- Contract: `RaceState` in `crates/sim-types/src/race.rs`; mirror
  `web/src/contracts/race-state.ts`; registry updated in `AGENTS.md` and
  `agents/contracts.md`.
- Core: `sim-core::RaceTracker` projects the car onto the layout, derives
  progress/sector, detects forward/backward start-finish crossings, starts the
  lap timer on movement, records last/best lap, and handles reset/degenerate
  inputs.
- Render: `DriveViewer` owns the tracker, updates it on main-thread, worker, and
  reset paths, and exposes `race_state()` plus telemetry `raceState`.
- Web: compact race overlay, `RaceStateView` contract tests, and Race Loop /
  Skidpad browser coverage.
- Track-ed spawn direction: the exporter did not pre-flip the metadata spawn for
  Lapster's runtime drive flip. Fixed in track-ed PR #7 (merged); the Race Loop
  fixture was regenerated, `pack.sima` re-baked, and the parent pin moved to the
  merged track-ed `main` commit 1b22f5a.
- Gate passed: cargo fmt, workspace clippy, 194 workspace tests, wasm check;
  parent `npm test` (57); `CI=1 npm --prefix web run test:viewer` (106 passed,
  1 skipped); WebGL2 fallback (2/2); track-ed tests (220 passed, 1 skipped) and
  build; agent sync. Track-ed PR #7 merged, the parent pin is updated, and the
  parent PR was merged to `dev` as `45fa03d` (PR #47).
- Next: AI opponents batch is complete; AI field batch is active.

## AI opponents resume checkpoint

Branch: `feat/ai-opponents`, created from `dev` at `abb7507`.

- ADR-0014 accepts AI-in-physics-worker: one AI by default, up to three
  supported, deterministic layout following, 500 Hz simulation, and 62.5 Hz
  `ai_state` frames over the worker control channel.
- Plan: `docs/features/ai-opponents.md`.
- No versioned contract change. Reuse `RaceData`, `RaceState`, and the
  64-float `SNAPSHOT_STATE` payload.
- Player stays at the track spawn/start-finish; AI starts at `race.grid[1..]`.
- AI uses `sim_core::Vehicle` and the track collider; no car-to-car contact.
- Web creates hidden remote rigs for AI and applies frames with
  `DriveViewer.set_remote_state`.
- Core: `sim_core::AiDriver`, `RaceTracker::sample`, and
  `RaceTracker::nearest_sample`.
- Worker: up to three AI cars, 500 Hz stepping, grid slots 1..N, and 64-float
  `ai_snapshot` frames.
- Web: `PhysicsClient.onAiFrame`, `ai_state` worker messages, one AI on
  race-ready single-player tracks, and remote-rig rendering.
- Race Loop grid rotations do not match the layout direction; AI heading is
  derived from the nearest layout tangent. Recorded as TD-0021.
- Manual Race Loop probe: AI stayed within 3.62 m of the centreline (5 m
  half-width), completed a lap in about 40 s, and produced no page errors.
- Gate: cargo fmt, workspace clippy, 213 workspace tests, wasm check; 59 web
  tests after the dev merge; 106 viewer tests passed / 1 skipped; WebGL2
  fallback 2/2; agent sync.
- Status: complete; merged to `dev` as `fc4fdf3` (PR #49).

## AI field resume checkpoint

Branch: `feat/ai-field`, created from `dev` at `fc4fdf3`.

- Plan: `docs/features/ai-field.md`.
- No versioned contract change. Reuse the existing AI snapshot and race data.
- Physics: `AiPace::{Chill, Club, Fast}` scales target speed and lateral
  acceleration; the worker accepts a pace index and applies it to all AI via a
  four-argument `Simulation::new`.
- Web: three AI by default, `?ai=0..3`, `?aiPace=chill|club|fast`, `AI N` HUD,
  and `aiCount` diagnostics/telemetry.
- Measured Race Loop, headless Chromium/SwiftShader: 1 AI p50 0.020 ms / p99
  0.034 ms; 3 AI p50 0.039 ms / p99 0.061 ms; both 499.85 Hz, no dropped ticks.
- Gate: cargo fmt, workspace clippy, 216 workspace tests, wasm check; 59 web
  tests; 110 viewer tests passed / 1 skipped; WebGL2 fallback 2/2; agent sync.
- Status: complete; merged to `dev` as `670312f` (PR #50).

## AI race resume checkpoint

Branch: `feat/ai-race`, created from `dev` at `670312f`.

- ADR-0015 accepts a web-owned race director, grid-start lap semantics, worker
  race placement/start/laps, and AI race state in `ai_state`.
- Plan: `docs/features/ai-race.md`.
- No versioned contract change. `RaceState` and the 64-float snapshot stay the
  same.
- Player starts at `race.grid[0]`; AI at `race.grid[1..]`; both use the layout
  tangent for heading.
- Countdown holds the worker paused; GO resumes and starts the race clock.
- Default race is 3 laps; `?laps=1..5` is for validation.
- Results appear when the player finishes, using current order for unfinished
  AI.
- Core: `RaceTracker::arm_grid_start`, `Vehicle::set_spawn`.
- Worker: race-grid placement, explicit start/lap limit, AI stop-after-limit,
  and AI `RaceState` JSON in `ai_state`.
- Render: `DriveViewer::place_on_race_grid`.
- Web: `RaceDirector`, 3-2-1-GO countdown, `P?/4` and `Lap ?/3`, results
  overlay, restart, and `?laps=1..5`.
- Gate for the AI race changes before the track-option merge: cargo fmt,
  workspace clippy, 228 workspace tests, wasm check; 68 web tests; 114 viewer
  tests passed / 1 skipped; WebGL2 fallback 2/2; agent sync. Combined branch CI
  covers the merged track-option fixture and launcher tests.
- Status: complete; merged to `dev` as `3f83bc8` (PR #52).

## Loop Spline Point Terrain track option

Branch: `feat/loop-spline-point-terrain`, created from `dev` at `670312f`.

- Fixture: `fixtures/tracks/loop-spline-point-terrain/` with the provided
  `track-ed/project@5` project, exported `track.json`/`track.glb`, freshly baked
  `pack.sima`, and README.
- Pack: id `loop-spline-point-terrain`, 941.3 m layout, 471 centreline points,
  8 grid slots, 4 sectors, Race chunk present. Pack size is 27 MB; source
  directory is 45 MB. Follow-up smoothing uses `samplesPerSegment: 32`.
- Launcher: `Loop Spline Point Terrain` option in `TRACK_OPTIONS` and
  `web/index.html`.
- Coverage: a `track-pack` fixture test loads the checked-in pack and checks the
  race shape; Playwright opens the new launcher entry and checks race
  availability.
- Gate: cargo fmt, workspace clippy, 217 workspace tests, wasm check; 59 web
  tests; 111 viewer tests passed / 1 skipped; WebGL2 fallback 2/2; agent sync.
- Status: complete; PR pending.

## AI motion smoothing resume checkpoint

Branch: `feat/ai-motion-smoothing`, created from `dev` at `0754a7c`.

- Plan: `docs/features/ai-motion-smoothing.md`.
- No versioned contract change. `RaceState` and the 64-float snapshot stay the
  same.
- AI: `AiDriver` steering rate default 3.0 units/s; reset clears it.
- Worker: publish AI frames every 8 ticks (62.5 Hz); race state at 20 Hz.
- Web: one `RemoteStateBuffer(40)` per AI slot; race state updates immediately.
- Player: time-based steering rate setting, default 6 units/s, 0 = off; wheel
  input stays direct.
- Gate: cargo fmt, workspace clippy, 233 workspace tests, wasm check; 76 web
  tests; 116 viewer tests passed / 1 skipped; WebGL2 fallback 2/2; agent sync.
- Status: complete; merged to `dev` as PR #54; released via PR #65.

## Online contact resume checkpoint

Branch: `feat/online-contact`, created from `dev` at `a4b82a7`.

- Plan: `docs/features/online-contact.md`.
- ADR-0019 (accepted) covers 3A: deterministic co-simulated contact in the
  worker, bounded events, and local feedback. ADR-0020 (proposed) covers 3B:
  non-authoritative online contact observation.
- 3A has no contract change. The solver is field-size-agnostic; the current
  four-car field has six pairs.
- 3B later adds the additive `contact` message to
  `crates/relay-server/src/protocol.rs` and `web/src/net/protocol.ts`.
- The field stays at three AI for 3A. A 20+ car grid is a later product
  direction; it needs worker cap, web field-size, renderer remote-slot, grid
  export, and profiling work.
- Follow-up 3A polish in the same batch: clamp grid lateral offsets to 1.8 m,
  place the player last on the grid, and show the AI cars before/while the
  countdown runs. Plan: `docs/features/race-grid-and-countdown.md`.
- The contact box now derives its size from each car's wheelbase and track
  width; the terrain-track probe moved the closest AI pair from ~3.3 m to
  ~5.4 m centre spacing.
- Car-to-car contact now reuses the environment wall pattern: eight body
  probes per car against the other car's box, a bounded deepest-first manifold
  (up to 4 contacts), per-contact impulses, and capped positional correction.
  Targeted checks pass; the full viewer gate after the footprint/probe changes
  is still pending.
- Race-grid polish verified in the local probe: player grid shift 2.7 m
  (raw 4.5 m slot clamped to 1.8 m), HUD `P4/4` at the grid, AI visible with
  the placement frames, and no deep AI overlap (side-by-side ~2.28 m lateral,
  nose-to-tail ~4.57 m longitudinal).
- AI jerk diagnosis/fix: AI frames are now 125 Hz (race state stays 20 Hz), and
  `RemoteStateBuffer` snaps its clock on jumps above 250 ms instead of
  smoothing through the 3 s countdown pause. Race-loop probe: 500 Hz physics,
  step p50 0.055 ms, p99 0.16 ms, 0 dropped ticks, 0 catch-up events.
- Tree-trunk diagnosis/fix: wall collision now has 11 probes including the
  footprint centre and interior points, with duplicate suppression and a
  straddle escape for thin posts. A fixed-step test covers 0.13 m and 0.24 m
  posts under the body.
- AI jerk root cause/fix: the AI throttle/brake loop was bang-bang, and the
  125 Hz frame buffer had only 48 ms of history for a 40 ms interpolation
  target. Added throttle/brake hysteresis, rate-limited controls, smoothed
  target speed, and raised `RemoteStateBuffer` history to 16 frames (128 ms).
  Measured one-AI speed ripple: reversals 108 -> 52 and max frame-to-frame
  speed step ~1.2 -> ~0.5 m/s; the remaining variation is mostly corner
  braking.
- Tree-trunk fix: wall collision has 11 probes including the centre/interior,
  with a fixed-step test for 0.13 m and 0.24 m posts under the body.
- AI jerk root cause/fix: widened the brake hysteresis to +2.0/-1.0 m/s with a
  0.5 m/s throttle deadband so small overspeed coasts. Added a closed-loop
  Vehicle+RaceTracker+AiDriver test: a settled 20 s straight run keeps speed
  ripple <=0.5 m/s with no brake/chatter. The AI and player share the same
  500 Hz worker step; there is no AI/user rate conflict and no single-player
  multiplayer interpolation.
- If the rig still shows stutter, the next isolation step is a spectator
  (`?aiOnly=1`) camera following an AI, plus an AI speed/alpha debug overlay.
- Render smoothing remains: AI interpolation 60 ms, 24-frame history, 50 ms
  pose filter.
- User ruled out player input as the cause of the AI stutter. Next isolation:
  add an `?aiDebug=1` hook recording raw AI worker frames (tick, speed,
  position) and the interpolated/smoothed render pose (alpha, depth, jitter,
  age), then compare on the terrain track to decide whether the stutter is AI
  physics/terrain or render/timebase.
- If raw speed is smooth and only the rendered pose stutters, the next step is
  a spectator/timebase fix; if raw speed stutters, focus on terrain collision
  and AI control on the real track.
- Isolation result (headless, terrain track, one AI): raw AI speed was smooth
  (22.9 -> 24.0 m/s monotonic, no reversals) and the rendered pose was smooth
  (alpha 0.38-0.63, depth 24, jitter <1 ms). The AI physics/render path is not
  stuttering in this environment; next check the user's browser for a stale
  service-worker build or local frame pacing. Added an `?sw=0` bypass.
- Isolation result: the user's trees/world are smooth while the AI car alone
  stutters, and the AI body position/raw speed are smooth. Spectator camera is
  not the fix. Next: log AI yaw/angular velocity and suspension/wheel fields;
  the pose filter currently smooths only position and rotation, not suspension
  travel or wheel angles.
- Spectate camera added (`?spectate=1..3`): follows an AI, hides the local car,
  and keeps input neutral. Verified locally (AI centered, no errors). This is
  the isolation test for the remaining AI-only stutter: smooth when
  screen-static means 60 Hz screen-space judder/camera-relative motion; still
  stutter when centered means the AI mesh/rig.
- Full viewer gate after the contact-footprint change was interrupted; re-run
  the full gate before commit.
- Open product decision for 3B: confirm observation-only online contact, or
  require a follow-up ADR for kinematic remote proxies and local physical
  response.
- Status: 3A implementation complete; full gate passed; PR #72 open to `dev`.
- Gate: cargo fmt/clippy/workspace tests/wasm; 111 web tests; 124 viewer
  passed / 1 skipped; WebGL2 fallback 2/2; agent sync.
- Dev camera hotfix (#71) merged before this branch. The AI-only stutter was
  ultimately screen-space/camera, not AI physics; AI smoothing, spectator, and
  debug diagnostics are retained in this PR.
- Temporary `aiDebug`, `aiNoWheels`, `aiNoSmooth`, and `aiRaw` flags are inert
  by default; remove them before merge if they are not wanted.
- 3B is not started.

## Completed checkpoints

| Checkpoint | Status |
| --- | --- |
| CP0 — contracts/fixtures | Done |
| CP1 — bake/load round trip | Done |
| CP2 — track render slice | Done |
| CP3 — car render slice | Done |
| CP4 — drivable slice | Done |
| CP4.5 — toon style slice | Done |
| CP5a — GLB car import | Working |
| CP6a — AC track import | Working |
| Collider BVH | Done |
| Default demo assets | Done |
| Renderer upgrade | Done |
| PWA + COI | Done |
| CP6.5 — WebHID wheel/FFB | Working; hardware validation pending |
| Cockpit dial presentation | Working |
| Speed Dreams car import | Working |
| Relay multiplayer prototype | Working prototype |
| Style spike | Working |
| track-ed hosted editor + local Test drive | Released to production |
| Track race foundation | Done; Race chunk, race-loop fixture, launcher entry |
| Race manager MVP | Done; merged to `dev` (PR #47) |
| AI opponents | Done; merged to `dev` (PR #49) |
| AI field | Done; merged to `dev` (PR #50) |
| AI race | Done; merged to `dev` (PR #52) |
| Online contact 3A | Implemented; full gate passed; PR #72 open |

## Current capabilities

- 500 Hz fixed-step physics in the SAB worker by default; `?physics=main`
  selects the main-thread fallback.
- Custom vehicle model: raycast suspension, anti-roll, Pacejka tires, load
  transfer, ABS/TC/ESC, auto gearbox, clutch, engine braking, wall contacts,
  and finite-state reset.
- wgpu 30 renderer with WebGPU/WebGL2 fallback, toon shading, outlines, shadow
  modes, grass, particles, cockpit dials, and time-of-day.
- WebXR: the Drive page enters an immersive `local-floor` session on supported
  WebXR devices through the WebGPU/WebGL2 external-framebuffer path; flat and XR
  share one viewer and the same race/physics state.
- Versioned asset packs: deterministic bake/validate, GLB/AC car and track
  import, IndexedDB cache, and build-version invalidation.
- Track authoring: hosted track-ed with browser-side `track-pack` compilation,
  local Test drive, and `track.glb` + `track.json` file import. The legacy
  procedural editor is removed under ADR-0025.
- Track race foundation: optional Race chunk, layout as the race route,
  start/finish, 10 grid slots, 4 sectors, track identity, and the Race Loop demo
  fixture/launcher entry.
- Viewers: drive, garage, track viewer, track-ed, track import, style spike,
  debug viewer, and multiplayer.
- Audio spike: Engine_Sim-based engine audio, tire screech, and surface noise;
  no sample assets or track reverb.
- WebHID wheel/FFB: vendored `webhid-wheel` 0.5.0, multi-device profiles, 200 Hz
  constant force; hardware validation pending.
- PWA + COI: installable, service worker injects COOP/COEP, and
  `SharedArrayBuffer` is verified.
- Wasm: 2.83 MiB raw / 1.06 MiB gzip; warm startup ~300–480 ms headless.

## Verified checks

- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace` — 194 tests
- `cargo check ... --target wasm32-unknown-unknown` including `track-pack-wasm`
- `npm test` — 57 tests
- `CI=1 npm run test:viewer` — 106 passed, 1 skipped
- `npm --prefix web/track-ed-src test` — 220 passed, 1 skipped
- `npm --prefix web/track-ed-src run build` — tsc + Vite clean
- `bash web/scripts/build-track-ed.sh` — hosted build with notices/licenses
- `python3 web/scripts/check-track-ed-deps.py` — exact pins, lockfile,
  5 runtime notices and licenses ok
- Hosted track-ed smoke — boot, Roadside modes, point edit, junction, export,
  Test drive, autosave restore, New-loop clear, invalid-data warning —
  3 passed
- WebGL2 fallback — 2/2 passed
- Production `9a02580` — landing legacy link count 0, legacy deprecation notice
  present, hosted track-ed and Drive return 200
- track-ed host build and `build-pages.sh`; notices and licenses present under
  `dist/web/track-ed/`
- Production smoke: hosted track-ed Test drive on a current `project@2`
  terrain-follow project opens drive with no page or console errors
- `npm run bench:physics`
- Track race MVP final gate — cargo fmt/clippy/workspace tests/wasm; parent
  `npm test` 50; `CI=1 npm --prefix web run test:viewer` 106 passed, 1 skipped;
  WebGL2 fallback 2/2; track-ed 219 passed, 1 skipped and build; agent sync.
- Race manager MVP final gate — cargo fmt/clippy/workspace tests/wasm; parent
  `npm test` 57; `CI=1 npm --prefix web run test:viewer` 106 passed, 1 skipped;
  WebGL2 fallback 2/2; track-ed 220 passed, 1 skipped and build; agent sync.
- Playwright runs Chromium with WebGPU; WebGL2 fallback checked separately.
- Manual GLB car and AC track checks passed on WebGPU.
- VR T3e.1 hardware smoke (2026-12-04): Samsung S25 Android Chrome (3DoF,
  smooth) and desktop Chrome + Samsung Odyssey via Oasis on Windows 11 (6DoF,
  stereo, ~90 fps); no console or validation errors. FFR on/off, explicit
  target-rate request, and Quest-class memory are deferred under TD-0029.
- Production release `9e57c0b` (PR #94, 2026-12-04): Pages deploy succeeded;
  `/lapster/`, Drive, hosted track-ed, service worker, and
  `/lapster/web/version.json` (`9e57c0b-1796414498`) return 200; production
  Drive boots `ready` in a headless browser with no console errors; `xr-lab`
  is absent (404).

## Known issues / carry-forward

- Legacy junction road geometry was superseded by track-ed (ADR-0007) and the
  legacy editor is removed (ADR-0025); do not continue ADR-0005/Phase 3d.
  TD-0008 is superseded.
- Hosted track-ed Test drive and the file-import path have manual coverage
  rather than a PR-gate smoke test.
- Production Pages builds depend on the pinned track-ed `main` submodule commit
  and build the host at deploy time.
- track-ed `project@1` JSON files are import-only. Editing them is unsupported
  and produces stale control handles and crossing geometry; use a current
  `project@2`/`@3` project for authoring.
- Wheel/FFB hardware acceptance is pending; CAMMUS C5 first.
- Audio is a spike: external-state compensations, no per-car sample layer,
  Doppler, reverb zones, or mobile listening test.
- Raw `sim-core` engine RPM is wheel-speed-derived and oscillates during
  wheelspin/TC; the HUD and engine torque see the raw signal.
- Traction control and engine braking are simplified; gear selection remains in
  the web UI layer.
- Engine_Sim upstream has no LICENSE file; the vendored copy includes the MIT
  text. Ask upstream before relying on it for release.
- The physics worker stays opt-in until CPU-throttled results are reproduced on
  target hardware.
- GLB/AC importers are first-pass: no full texture decoding/KTX2, decimation, or
  fence/tent collision; AC `.ini` physics is pending.
- Skidpad 0.5 source license/redistribution is unconfirmed; the baked pack is a
  temporary demo fixture.
- Speedometer, RPM, and seven-segment gear images are user-supplied; confirm
  redistribution rights.
- Playwright screenshot baselines are Linux/Chromium-specific and skipped in
  CI; headless WebGPU canvas capture is white in this environment.
- GitHub Pages has no COOP/COEP; the service worker injects them and the first
  controlled load needs one reload.
- Full history: `docs/history/progress-archive-2026-11-08.md`.

## Venue graph resume checkpoint

State on `dev` at `aae590d`, merged from `feat/venue-graph-step0b` (branched at
`662527e`) after the `@6` integration (`11622a7`). Dev preview validated the
junction branch, cap, host preservation, and track-pack export:

- PR CI runs `web-smoke` + the editor smoke; the full sharded web suite runs on
  `dev`/`main` pushes and manual dispatch.
- `@6` render model and B-spline evaluator: authored points are off-curve
  handles; start/finish and junction contacts are derived; section overlays
  sample at route density. `cargo test -p sim-render` — 81 passing.
- Step 0b render: `make_junction` adds a Normal role and a short open capped
  branch perpendicular to the host tangent without splitting the host; junction
  contacts are the nearest host-section point and drive both host smoothness and
  attached-section endpoints; all non-route sections bake into the visual and
  collision world; `PointEnd::Cap` loose ends get cap geometry and collision;
  partial/wrapped route legs sample correctly; decoration chains map across
  sections and closed-section seams with continuous element/phase/spacing.
  Unsupported loose-end treatments and non-contiguous/absent chains fail loudly.
- Step 0b web: Make junction in the point editor, branch centerlines and
  loose-end points are visible/selectable/draggable, host point lists stay
  unchanged, and the branch persists. The new Playwright test covers creation,
  dragging, Test Drive export, and reload. A pre-existing wasm reentrancy race
  in the prop-decoration test was fixed by waiting for the rebuild to settle.
- Web editor on `@6`: point/section selection, point drag, save/load/export/
  import, Test Drive, dashed control polygon, dotted contact lines, and a
  non-modal point-editor dialog. Click the road to insert, Delete/Backspace or
  the dialog to delete, and Set start/finish in the dialog. Alt/Option-click a
  section centerline to select it.
- Decoration editor: `Points | Kerbs | Props` modes; `editor_guide_rails()`
  lane rails; baked-default import on first entry (28 decorations);
  click-to-select with endpoint handles and resize; a single-item inspector for
  side/lane/prop kind/spacing/phase/elements and Delete; drag an empty rail to
  paint a single-section kerb/prop/tree; overlap errors; save/load persistence.
  Follow-up: cross-section chains, seam wrap, custom lanes, and multi-leg
  endpoint editing (TD-0006).
- Full gate green on this branch: 38 web unit tests, 95 viewer tests passed /
  1 skipped (1 pre-existing garage-camera flake), 153 workspace tests, clippy,
  fmt, wasm. TD-0001 resolved; TD-0005 resolved.
- TD-0006 seam batch merged to `dev` as `ff67366` (PR #27): painting across a
  closed-section seam wraps a single leg (`wrap: true`, entry > exit) with the
  drag hint `painting across the seam`; dragging an endpoint across the seam
  wraps the leg and keeps the far endpoint. Both are covered in
  `web/tests/track-editor.spec.ts`. Custom-lane authoring stays dropped for
  now; junction chain continuation is blocked on multi-leg routes (Phase 4).
- PR #24 merged to `dev` as `79d5c02`: CI excludes the WebGL2 fallback tests
  from both the sharded `web` job and `web-smoke`. `.githooks/pre-push` runs
  both fallback tests locally after `bash scripts/setup-hooks.sh`; the hook
  passed 2/2 and the post-merge `dev` CI run is green.
- Released to `main` as `506abaf` (PR #28); `dev` was synced with `main`
  afterwards. Production now includes the venue graph `@6`, seam decoration
  authoring, and the CI fast path.
- track-ed released to `main` in PR #35 (`914b2f6`) and hotfixed in PR #36
  (`16da199`). `track-pack` and `track-pack-wasm` compile GLB tracks in the
  browser; hosted track-ed and `web/track-import/` store `lapster.track-ed.v1`
  and open `/web/drive/?track=track-ed`. The submodule `e4325a5` tracks
  track-ed `main`, and the Pages build copies the track-ed notices and
  licenses. ADR 0006 is accepted. The racing line now samples the baked asphalt
  surface instead of raw terrain height.
- Road shading fix (PR #29): non-route sections and loose-end caps now use a
  runtime, material-driven `track_blend` instead of mesh-name sniffing, so
  junction branches and extra sections render as tarmac with dirt shoulders.
  Loose-end caps sample the centre asphalt band. Covered by a sim-render test
  and dev-preview validation; no asset-schema change.
- Legacy junction road geometry was re-assessed after angled-junction testing.
  The incremental branch outward/length/trim/cut experiments were reverted.
  It is superseded by track-ed's working junction bake and ADR-0007; do not
  continue ADR-0005/venue Phase 3d in the legacy editor. TD-0008 is superseded.
- Docs: ADR 0003, ADR 0004, ADR 0005, ADR 0006, ADR 0007, ADR 0008,
  editor consolidation report/plan, venue-graph plan, tech debt updated.
- Tag `venue-graph-5` marks the last `@5` checkpoint (`d6e0496`).
- `stash@{0}` holds the superseded `@5` selection UX.
- Local pages: `http://127.0.0.1:8123/web/track-ed/` (hosted) and
  `.../web/track-import/`.
- Dev preview: `https://joegaffey.com/lapster-dev/web/track-ed/` and
  `.../web/track-import/`.

Resume in this order:

1. Editor consolidation (`docs/features/editor-consolidation-plan.md`):
   remove hidden track-ed authoring UI, split app hotspots, add CI/browser and
   dependency gates, add autosave, decide migration, then remove the legacy
   editor.
2. Legacy Phase 3d junction work and TD-0006 are superseded for the supported
   product path by track-ed/ADR-0007; do not continue them in the legacy
   editor.
3. Multi-layout and pit lane remain deferred; layouts are ADR-0008.
4. Continue the non-editor workstreams: Speed Dreams physics, wheel/FFB
   validation, CP7 HID/audio, CP5/CP6 asset work.
5. Full gate, dev preview validation, then a PR to `dev` for the next batch.

## Next steps

**AI racing (done):** race manager, AI opponents, AI field, AI race, and motion
smoothing are merged to `dev` and released to `main` via PR #65. The next AI
direction is online contact (ADR-0013). 3A (player/AI contact) is in progress
on `feat/online-contact` under ADR-0019; 3B (online observation) is proposed
under ADR-0020. The field stays at three AI for now; a 20+ grid is a later
profiling and limits batch.

**Released (2026-12-04):** VR T3e.1 plus the painterly, XR-memory,
editor-removal, and CI batches shipped as `9e57c0b` (PR #94). Production Pages
deployed and the flat Drive, hosted track-ed, and version marker were verified.
TD-0029 keeps the unmeasured FFR/target-rate/Quest-memory items as a deferred
follow-up.

1. **Editor consolidation**: continue
   `docs/features/editor-consolidation-plan.md`. A1, A2/A3, B1, B3, C1–C3 and
   D1 are done. Next: D2 kernel/Worker work (bake is ~8.4 s on a 10-section
   venue). The legacy editor is already removed under ADR-0025; do not
   reintroduce it or continue legacy junction work.
2. **Speed Dreams physics**: XML physics mapping is implemented for the Deckard
   and all six 67GP cars and is wired through `--physics-xml`. Remaining:
   pack-level physics assertions, visual reverse/brake-light confirmation, and
   moving per-car audio/cockpit metadata into the pack. Do not re-implement the
   parser.
3. **CP6.5 — wheel/FFB validation**: run the CAMMUS C5 checklist, tune the feel
   mixer, and decide whether the main-thread adapter stays or moves into the
   HID worker.
4. **Vendored `webhid-wheel` validation**: run multi-device profile,
   pedal/button mapping, and worker-compatibility checks; then complete the
   CAMMUS C5 hardware checklist.
5. **CP7 — HID/audio integration**: move the tested FFB adapter into the HID
   worker, add per-car audio profiles or an optional sample layer, expand the
   hardware matrix, and run performance traces. The physics worker, input
   mailbox, snapshot ring, FFB mailbox, and audio worklet spike are in place.
6. **CP5 — real car**: finish the GLB path with decimation, palette/vertex-colour
   tuning, wheel geometry cleanup, and licensed AC `.ini` physics when a
   suitable pack is available. Add a simple steering-wheel/interior placeholder.
   Add real image decoding/KTX2 only where textures are the right choice. WebXR
   remains a later phase.
7. **CP6 — real track**: finish the AC path with full texture decoding
   (PNG/JPEG/DDS/KTX2 where useful), fence/tent collision policy, outer-ring
   collision or streaming, and performance measurement.
8. **Texture pipeline**: add full texture decoding to the GLB and AC importers,
   bake-time texture compression (KTX2/Basis with fallbacks), and texture atlases
   for compatible materials.
9. Replace per-frame JSON telemetry with typed arrays/SAB.
10. Add content-hash cache invalidation.
11. Add Rapier or Jolt only as a collision/query backend if the custom BVH
    becomes limiting.
12. Benchmark a real converted track: draw calls, triangles, texture memory,
    load time, and p99 physics.

## Key files

- `GOALS.md` — vision, goals, success criteria, and non-goals.
- `SPEC.md` — architecture, contracts, and engine policy.
- `PLAN.md` — checkpoint plan.
- `docs/features/editor-consolidation-plan.md` — active editor consolidation
  and track-ed refactoring plan.
- `docs/features/track-race-mvp.md` — track-side race layout/race chunk plan.
- `docs/features/race-manager.md` — lap progress, race state, and HUD plan.
- `docs/editor-consolidation-report.md` — editor analysis and recommendations.
- `docs/adr/0007-promote-track-ed-as-sole-editor.md` — sole-editor decision.
- `docs/adr/0008-defer-layouts-as-route-layer.md` — layout deferral decision.
- `docs/adr/0009-agent-runtime-policy-and-editor-domain.md` — agent limits,
  default agent, permissions and editor domain.
- `docs/adr/0011-race-layout-race-chunk.md` — race layout/race chunk decision.
- `docs/adr/0012-contract-roots-and-agent-permissions.md` — directory-based
  contract ownership and mirror roots.
- `docs/adr/0013-ai-racing-and-online-contact.md` — AI racing and online-contact
  direction.
- `docs/adr/0019-co-simulated-car-contact.md` — co-simulated car contact.
- `docs/adr/0020-online-contact-observation.md` — proposed online observation.
- `docs/features/online-contact.md` — active online-contact plan.
- `docs/features/race-grid-and-countdown.md` — grid placement and countdown
  visibility plan.
- `agents/` — multi-agent role cards, contracts, and protocol.
- `crates/sim-core` — custom vehicle physics and collider.
- `crates/sim-asset` — runtime pack validation and access.
- `crates/asset-compiler` — bake/inspect/validate.
- `crates/sim-render` — wgpu renderer and wasm viewers.
- `crates/sim-worker` — Rust/Wasm physics worker wrapper.
- `web/src/audio/engine-sim/` — vendored Engine_Sim MIT DSP.
- `docs/audio.md` — audio architecture, surface model, credits, and deferred work.
- `web/drive`, `web/garage`, `web/track-viewer` — browser pages.
- `web/tests` — Node and Playwright tests.
- `fixtures/cars/minimal`, `fixtures/tracks/minimal` — synthetic fixtures.

## Next-agent prompt

> Read `GOALS.md`, `SPEC.md`, `PLAN.md`, and `PROGRESS.md`. Run the resume
> checklist. Continue with the first item in Next steps. Do not switch the
> vehicle model to a general-purpose engine's vehicle controller; treat
> Rapier/Jolt as optional collision backends.
