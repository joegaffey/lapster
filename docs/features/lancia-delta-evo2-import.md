# Import task: Lancia Delta HF Integrale Evo 2 (road car) — separate session

You are the architect for lapster. Continue from branch/worktree
`/home/joe/code/lapster-feat-lancia-delta-evo2` (`feat/lancia-delta-evo2`),
which already contains the approved LOD assets under
`fixtures/cars/lancia-delta-evo2/` (40k hero / 20k LOD0 / 10k LOD1, plus
README + `lod-report.json`). No runtime LOD switching exists yet: bake and
ship the **LOD0 20k** GLB as the current single-LOD game pack, and keep the
three LOD GLBs committed under `lod/` for the future feature.

Use `.agents/skills/import-car/SKILL.md` as the procedure (its generic
LOD-first fixture section is the durable guidance; this file is the
Lancia-specific task prompt). Read `AGENTS.md`, `agents/architect.md`,
`agents/protocol.md`, `agents/contracts.md`, and the fixture README first.

**Unattended run:** start this session with the `unattended` agent
(`.opencode/agents/unattended.md`). It has pre-granted edit/shell permissions
and works directly without dispatching subagents (`task` denied to avoid child
permission prompts). Do not edit protected contract mirrors; if a contract
change or product decision is required, record `BLOCKED` and stop instead of
waiting for input.

## Goal

Add `lancia-delta-evo2` as a playable road car with its physics setup,
calibration, baked pack, catalog entry, audio mapping, attribution and tests —
following the existing generic pipeline. Do NOT add car-specific branches or
name checks in the renderer, web client, physics, or asset compiler. Any
car-specific value must come from existing generic fields
(`setup.json`, `calibration.json`, manifest/asset metadata, catalog entries).
If a genuinely generic capability is missing (for example, bake support for
generic node roles `BODY_PAINT`/`DETAILS`/`GLASS`/`WHEEL_*` with 4 material
slots and vertex colours), implement it generically with tests and update the
import docs; if it changes a contract, follow the ADR process.

## Known asset facts

- Fixture assets (saved from the LOD pipeline; source master remains untracked):
  - `metres`, +Y up, +Z front, ground Y=0, X/Z centred; wheelbase ~2.477 m,
    track ~1.401 m, wheel radius ~0.2974 m.
  - Nodes: `BODY_PAINT`, `DETAILS`, `GLASS`, `WHEEL_FL`, `WHEEL_FR`,
    `WHEEL_RL`, `WHEEL_RR` (the four wheel nodes share one `WHEEL` mesh).
  - Materials (order): `paint` (recolorable red base factor + white vertex
    colours), `wheel`, `glass` (single-layer, alpha), `details`; 0 textures.
  - Livery/branding/decals stripped; no interior/cabin geometry in the source
    master (exterior-only, glass has no inner detail).
  - Not watertight (open body/trim/glass/wheel shells) — same convention as
    current cars; no closed-shell requirement. Topology diagnostics are in
    `lod-report.json`; do not chase watertightness.
  - LODs (signed off 2027-01-02): Hero `lod/...hero_40k.glb` (39,650 tris),
    LOD0 `lod/...lod0_20k.glb` (19,369 tris — use for the current bake), LOD1
    `lod/...lod1_10k.glb` (9,755 tris). 5k/2k were retired as visually
    unusable and are not in this fixture. `lod-report.json` has the full QA and
    topology table; a minimal 60-triangle exhaust pipe is included in DETAILS.
- Source/licence: "FREE Lancia Delta HF Integrale evo 2" by TARANTULA
  (@begemot.988888), Sketchfab, CC BY 4.0; external download
  https://disk.yandex.ru/d/yle9A7wvWehbjQ ; zip sha256
  `2e7c783a38e003886aaa24367b99cb523a5f84d1c0d540d295dbd38839fd0013`.
  Attribution is already in the fixture README and at the top of
  `THIRD_PARTY_NOTICES.md`; add the footer/index.html credits during import.
  No manufacturer affiliation implied.
- Generic tooling used to produce the LODs: https://github.com/joegaffey/car-lod-workbench

## Work

1. **Inspect/bake.** Try `asset-compiler bake-glb` on the LOD0 20k GLB. If it
   expects Sketchfab `LOD_A_*` naming and rejects the generic node/material
   layout, add a documented generic fallback path in the importer (recognizing
   `BODY_PAINT`/`DETAILS`/`GLASS`/`WHEEL_*` + `paint`/`wheel`/`glass`/
   `details`, vertex colours, shared wheel mesh) rather than a car-id check;
   keep existing fixtures/tests passing. Ensure `paint` stays paintable
   (red base factor; vertex-colour paint path), glass/lights map sensibly
   (`body_glass`, `body_lights` where applicable), and the four `WHEEL_*`
   nodes bake into rotating wheels with shared geometry.
2. **Physics.** Author `setup.json` (`lapster/setup@1`) for the Delta HF
   Integrale Evo 2 (2.0 L turbo I4, ~212 hp, AWD, 5-speed, ~1340 kg; use
   documented values and sanitizer ranges; do not invent exotic features —
   use existing drivetrain fields only). Derive CG height/split with care for
   the model origin; add a fixture README with rationale, source hashes,
   rebuild command and attribution.
3. **Calibration.** Produce `calibration.json` (cockpit/bonnet cameras, dash,
   collision box, steering-wheel placement) using the existing Car Calibration
   tool or measured values; no interior mesh means calibrate the cockpit view
   to the existing synthetic cowl/dials convention (document it).
4. **Register.** Add `lancia-delta-evo2` to the road category in
   `web/src/ui/car-selection.ts`, `index.html` (`CAR_NAMES`,
   `CAR_CATEGORIES`, `CARS_BY_CATEGORY`, credits), audio profile mapping
   (`i4`-style existing sample; no new licensed audio unless approved), and
   keep the road default car unchanged. Update fixture/rebuild docs in
   `fixtures/README.md`.
5. **Tests.** Update `web/tests/car-selection.test.ts`, `ai-roster.test.ts`,
   `default-assets.spec.ts`, `garage-viewer.spec.ts`, `track-launcher.spec.ts`
   (bay counts/lists), audio mapping test if touched, and add
   `web/tests/lancia-delta-evo2-physics.spec.ts` (load drive with the car,
   assert id/mass/wheelbase, hold `w` until gear > 1, assert speed/rpm, no
   page errors). Add an asset-compiler test covering the generic node layout
   if you extend the importer.
6. **Verify.** Scoped checks as in the import-car skill (assets: sim-asset,
   asset-compiler, track-pack tests + inspect/validate; web: web test,
   focused viewer specs), then the full gate:
   `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`, wasm check, `npm --prefix web test`,
   `npm --prefix web run test:viewer`, plus the WebGL2 fallback tests and
   Drive XR suite before pushing. Check the car in garage/drive
   chase/bonnet/isometric/cockpit views; record any residual gaps.
7. **Commit/PR.** Commit on `feat/lancia-delta-evo2` (never merge `main`; open
   a PR to `dev` with an architect gate comment, or hand off for review).
   Update `PROGRESS.md` with accepted state and note the future runtime LOD
   work (no car-specific renderer changes).

## Return

Report: files changed, generic importer changes (if any), bake stats
(triangles/vertices/materials/textures/draw calls), setup summary, verification
commands/results, browser checks, and residual gaps/debt.
