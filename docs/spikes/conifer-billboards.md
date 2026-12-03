# Spike: conifer billboards for mass foliage

- **Branch:** `spike/conifer-billboards`
- **Base:** `dev` @ `abb5288`
- **Status:** prototype complete, ready for architect sign-off / product-owner look
- **Recommendation:** `test` (dev-preview look test), not promote yet

## Objective

Judge whether the demo's cel-shaded, alpha-cutout conifer billboards are a
better fit than the current broadleaf cluster cards for the runtime
mass-foliage trees in the style-spike scene. The spike measures visual match,
rendering cost, and integration cost. It is a look test, not a shipping
implementation.

Out of scope: the editor-exported GLB prop conifers
(`web/track-ed-src/src/kernel/conifer.ts` -> `prop_tree_*`). They stay untouched
and are listed as a follow-up.

## Licensing

The reference demo was user-supplied and is **unlicensed**. No demo code was
copied. `conifer_texture` is an independent Rust port of the *technique*
(tapered drooping bough tiers, baked sun/shade split, under-bough shadow,
height-scaled wind) written against the existing atlas/instance interfaces.

## Recipe and interfaces tested

- **Texture:** one procedural 1024x1024 conifer silhouette packed into the left
  half of a single 2048x1024 RGBA sRGB atlas. The legacy 128x128 leaf pattern is
  bilinearly upscaled into the right half so mass bushes and near-field foliage
  meshes keep their old appearance. The atlas is generated with a fixed LCG seed
  (deterministic) and gets the normal mip chain from `create_scene_texture`.
- **Boughs:** 7 tapered wedges (`y = 0.15 + i*0.12`, half-width
  `0.245 - i*0.028`, thickness `0.235 - i*0.019`), deterministic left/right
  length jitter (0.85..1.15), per-side droop/tip jitter, screen-left sunlit /
  right shaded, a dark band under each tier, and subtle needle/streak noise.
  Transparent texels carry a neutral bright colour to avoid dark bilinear
  fringes.
- **Cards:** 3 vertical quads per tree at `phase + 0/60/120 deg`, `6.4 x 8.5 m`
  scaled 0.90..1.08 from the existing per-tree height draw, bottom on the ground
  (`center.y = base.y + height/2`). Alpha test stays at the existing `0.45`.
- **Trunks:** two existing kind-1 cards are kept as separate dark-brown cards
  (the demo bakes a tapered trunk; this spike keeps the flat card equivalent and
  documents it). The conifer silhouette itself contains no trunk, so bark keeps
  its brown tint instead of taking the foliage tint.
- **Tones:** five deep conifer greens plus a sparse `TREE_GOLD`; gold is picked
  by a position hash at 6% so it stays rare. The near-field leaf palette is
  unchanged.
- **Wind:** existing `mass_foliage.wgsl` wind path. Weight is
  `wind_weight * (0.5 + uv.y * 0.5)` and sway already multiplies
  `mass_params.wind_strength`, so sway scales with height up the card and with
  wind strength.
- **Instance path:** `MassFoliageInstance` layout, `MassFoliage`, and
  `vegetation::build` return type are unchanged. Only the meaning of the `kind`
  channel is extended: `0` conifer bough, `1` trunk, `2` bush. The existing
  single instanced tree draw is preserved; no per-tree meshes and no per-frame
  allocations were added.

No canonical contracts or mirrors were edited. No public API was added. The
optional `?treeStyle=` A/B toggle was **skipped** because instance geometry is
built once at scene build time and a true A/B needs two instance sets; the spike
branch replaces the mass-tree look unconditionally.

## Proposed changes

Files:

- `crates/sim-render/src/vegetation.rs`
  - `foliage_atlas()` + `bilinear_rgba()` + `conifer_texture()` +
    `ConiferLevel`.
  - `add_mass_tree()` now emits 3 crossed bough cards + 2 trunk cards.
  - `add_mass_bush()` marks bushes with kind `2`.
  - `MeshBuilder::card` UVs map near-field foliage to the atlas leaf half.
  - `CONIFER_GREENS`, `TREE_GOLD`, `tree_tint()`.
  - `burn_legacy_tree_draws()` keeps the legacy RNG draw count so tree
    placement/layer counts stay identical to the pre-spike build.
  - Unit tests for layout, silhouette, determinism, card count/orientation, and
    sparse gold.
- `crates/sim-render/src/mass_foliage.wgsl`
  - `is_trunk` handling (`kind == 1`), bush kind `2`, atlas UV remap, and
    foliage shading applies to tree boughs *and* bushes.

## Verification

Run in `/tmp/opencode/lapster-spike-conifer` on `spike/conifer-billboards`.

| Command | Result |
|---|---|
| `cargo test -p sim-render` | **PASS** — 95 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (exit 0) — only a pre-existing Cargo manifest warning: `unused field rust-version in workspace.package` |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `npm --prefix web run build:viewer` | **PARTIAL** — sim-render release wasm and `wasm-bindgen` succeeded; `ensure-wasm-opt.sh` then failed extracting binaryen with `Disk quota exceeded` on the 6 GB `/tmp` tmpfs (the worktree `target/` is 2.3 GB). Continued the remaining generated steps manually (sim-worker wasm + bindgen, esbuild `style-spike/main.js` and `worker/physics-worker.js`) **without** wasm-opt for a local look test. |
| `bash web/scripts/test-viewer.sh tests/style-spike.spec.ts` | **6 passed, 1 failed** — see below |

Browser result detail:

- Passed: renders track + vegetation, skidpad defaults, car/chase/isometric
  controls, mobile panel collapse, quality tiers drop vegetation, WebGL2
  fallback.
- Failed: `style-spike.spec.ts:108`
  `expect(state.style.mass.trees.instances).toBeGreaterThan(100_000)` received
  **94,390**. This assertion encodes the old ~20-cards-per-tree model. The spike
  emits 5 cards/tree (3 boughs + 2 trunks), so the maximum at 64 layers is
  `64 * 300 * 5 = 96,000`. The failure is expected and is evidence the change is
  active, not a rendering error. It should be replaced with a tree-count or
  `>= 90_000` assertion if promoted.

In-engine look (Playwright, `treeMass=12`, `bushMass=0`, high quality): layered
tiered conifer silhouettes dominate the verge, trunks sit on the ground, and a
sparse gold tree is visible among the greens. Canopy average colour moved from
~(122,147,83) with the bright leaf palette to ~(90,121,69) after the deeper
conifer palette.

## Findings

### Visual

- Mass trees now read as layered conifers with clear tiered bough silhouettes
  rather than broadleaf clusters.
- Cel shading comes from the baked sunlit-left / shaded-right split, the
  under-bough shadow bands, and the existing type-0 foliage toon ramp plus rim.
- Three-plus green tones and sparse gold accents are present (a gold tree was
  visible in the captured frame).
- The baked light split is card-relative, so from some orbit angles the shaded
  half faces the sun. This is the demo's approach; it is acceptable for a
  billboard look test but is a look-and-feel decision.
- Bushes and near-field foliage cards retain the old leaf texture and palette.

### Performance

- 5 instances/tree vs the legacy 2 trunk cards + 2-3 clusters x 4-6 cards
  (roughly 14-30 instances/tree). The debug HUD reports 94,390 tree instances
  at 64 layers, i.e. ~18.9k accepted trees (~295/layer).
- Still exactly one instanced tree draw and one instanced bush draw; no extra
  draw calls.
- The atlas adds one 2048x1024 sRGB texture with mips (~8 MB RGBA) instead of the
  old 128x128 leaf texture, plus a one-off CPU generation pass at scene build.
  Reusing one texture avoids a second bind group and renderer changes.

### Integration cost

- Small and contained: two owned files, no renderer/scene changes, no contract
  changes, no public API changes.
- Placement parity is structural: `burn_legacy_tree_draws()` consumes exactly
  the old broadleaf draw sequence, so the shared RNG stream (and therefore
  candidate/jitter/raycast selection and per-layer counts) is unchanged; only
  the emitted instance geometry differs.
- The atlas trick is what keeps mass bushes and near-field cards unchanged
  without a renderer change.

## Risks

- 8 MB atlas VRAM and mip generation may matter on low-end mobile/XR. Shrinking
  to 1024x512 or using a second small bush texture is a straightforward
  follow-up.
- The no-op RNG burn is intentionally odd. If mass construction changes later it
  must be updated or replaced with a deliberate placement reseed; otherwise
  placement parity silently breaks.
- Trunks remain flat rectangle cards, not the demo's tapered trunk. They are
  mostly hidden by the lowest skirt; baking a tapered trunk would need a
  tint override to keep bark brown.
- The stale `instances > 100_000` browser assertion will fail until updated.
- Baked sun/shade does not follow the world light direction.
- Full viewer build could not run end-to-end here because `/tmp` ran out of space
  during binaryen extraction; the manual build skipped wasm-opt. The architect
  should re-run the normal build path on a machine with room.

## Recommendation

**test** — sign off and deploy `spike/conifer-billboards` to the dev preview for
a product-owner look. The look is clearly conifer, integration is cheap, and the
single instanced draw is preserved. Promote only after the human accepts the
scale/tone and the world-consistency trade-off, and update the stale instance
count assertion (prefer asserting tree count or a threshold below 96,000).

## Open questions

1. Is the 8.5 m conifer scale right, or should card height track the old
   2.6-4.5 m tree height more closely? Denser/taller trees change the verge
   feel significantly.
2. Keep the demo's baked sunlit/shaded split, or derive shading from the
   world light so the lit side stays consistent while orbiting?
3. Keep the two flat trunk cards, or bake a tapered trunk into the silhouette
   with a tint override for bark?
4. Is the 2048x1024 atlas acceptable on mobile/XR, or should it be reduced
   (e.g. 1024x512) at some quality tiers?
5. Is 6% gold the right frequency, and should the green palette be pushed closer
   to the demo's `#2d6a3e` / `#1d472a`?
6. Follow-up: reconcile the editor-exported GLB prop conifers
   (`prop_tree_*`) with the runtime billboard conifers so both paths match.

## Architect sign-off

Date: 2026-12-03. Reviewed `32a394d` against `dev` @ `abb5288`; the diff is
limited to `crates/sim-render/src/vegetation.rs` and
`crates/sim-render/src/mass_foliage.wgsl` plus this report. No contract,
renderer, scene, CI, or agent files changed.

Re-run by the architect:

| Command | Result |
|---|---|
| `cargo test -p sim-render` | PASS — 95 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | PASS (exit 0; pre-existing `workspace.package.rust-version` warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | PASS |

Decision: **test**. Accepted for a dev-preview look test only. This is not a
promotion or merge. On promotion, re-implement through the strict workflow,
update the stale `mass.trees.instances > 100_000` browser assertion, and settle
the scale, baked-light, atlas-size, and prop-conifer reconciliation questions
above. The no-op legacy RNG burn must be replaced with deliberate placement
seeding before promotion.
