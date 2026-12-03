# Spike: exact conifer billboards for mass foliage

- **Branch:** `spike/conifer-billboards`
- **Base:** `dev` @ `abb5288`
- **Status:** exact port implemented and visually validated; awaiting architect re-review
- **Recommendation:** `test` (dev-preview look test), not promote yet

## Objective

The human rejected the first approximation (neutral tint mask, toon-lit tinted
shader, 6% gold, flat trunk cards). This iteration is a **literal port of the
supplied Three.js demo**: the same canvas painter, four texture variants
(variant 3 gold), three crossed 6.4 x 8.5 m alpha-cutout planes, the unlit
`MeshBasicMaterial` look with `alphaTest 0.2`, and the exact `applySway` wind
vertex shader. Placement, spacing, candidate selection, layer counts, and tree
counts stay unchanged.

Out of scope: the editor-exported GLB prop conifers
(`web/track-ed-src/src/kernel/conifer.ts` -> `prop_tree_*`).

## Licensing

The reference demo was user-supplied and is **unlicensed**. This branch is now a
direct port of that demo's painting algorithm, geometry, material settings, and
wind code, implemented in Rust/WGSL. **Do not promote this port without a
licensing decision from the product owner.** This note supersedes the previous
"unlicensed, independent technique" note for the approximation.

## Exact behaviour ported

### Texture painter (`getConiferBillboardTexture`)

Four distinct variants are painted with the same algorithm; variant 3 is
`isYellowAccent = true`.

- **Canvas:** 1024 x 1024 source space, painted at **512 x 512 (50%)** into a
  2048 x 1024 atlas. This is the only resolution delta; the algorithm, colours,
  tier data, pseudo-random values, and draw order are literal.
- **Atlas layout:** left 1024 x 1024 = variants 0-3 in a 2 x 2 grid of 512 x 512
  cells (`v0` top-left, `v1` top-right, `v2` bottom-left, `v3` bottom-right).
  Right 1024 x 1024 = the legacy leaf pattern used by mass bushes and near-field
  foliage meshes. One texture binding and one instanced tree draw are kept.
- **Cell orientation:** each cell's first buffer row is the card bottom, so mass
  quad `uv.y = 0` samples the tree base. The painter's canvas top row is flipped
  into the atlas cell.
- **Painter:** baked tapered trunk first (`#6b4226`, right half `#4d2e1a`), then
  seven bough tiers in order 0..6 with the demo's exact `{ y, w, h }` values.
  For each tier: dark under-bough shadow triangle `rgba(8,20,12,0.6)`, shaded
  right bough cubic + quadratic, sunlit left bough cubic + quadratic, drawn last.
- **Pseudo-random:** `Math.sin(seed + variantIndex * 37.4) * 1e4`, fractional
  part, kept in f64 to match JS.
- **Colours:** green `#2d6a3e` / `#1d472a`; gold `#d4b43a` / `#9e8224`.
- **Rasteriser:** anti-aliased polygon fill (4 x 4 supersampling, sRGB
  source-over compositing) matching `ctx.fill()` draw order. Transparent texels
  stay transparent black, as on the demo canvas.
- **Variant assignment:** tree index `i % 4` -> ~25% gold, deterministic for a
  given seed. No season/tint multiplication; the texture colour is final.

### Geometry (`buildConiferGeometry`)

- Three crossed planes per tree at `[0, PI/3, 2*PI/3]` plus the existing
  per-tree base yaw.
- `w = 6.4`, `h = 8.5`; centre at `base.y + 4.25`, so the bottom sits on ground.
- Double-sided. The mass pipeline already uses `cull_mode: None`, so a shared
  unit quad renders both faces. This is equivalent to the demo's four triangles
  per plane without changing the instanced draw.

### Material

- Conifer boughs are **unlit**: sample the variant cell, discard `alpha < 0.2`,
  output the texture colour with the engine's existing sRGB encode. No
  per-instance tint, toon ramp, or rim.
- Bushes keep the previous leaf texture, tint, toon ramp, rim, and wind path.
  Near-field foliage meshes keep the leaf half of the atlas and their existing
  shader unchanged.

### Wind (`applySway`)

Exact formula, evaluated with `local_height` in metres (0..8.5):

```glsl
let wind_speed = mass_params.wind_strength * input.cluster_wind.w;
let local_height = (input.position.y + 0.5) * input.shape.y;
let sway = sin(
    mass_params.time * 2.3 * (wind_speed + 0.15) + local_height * 0.4
) * 0.14 * local_height * wind_speed;
world += (tree_local_x * sway + tree_local_z * (sway * 0.4)) * fade;
```

The displacement is applied in the tree-local x/z frame and then rotated by the
instance yaw, so all three planes sway together. The demo default `uWindSpeed`
of 0.4 is carried in the per-instance weight; `mass_params.wind_strength` stays
at the engine's 1.0 scale, so the effective default is 0.4. The existing
distance/near fade multiplies the whole tree (including sway) only at fade
edges; the formula is exact when `fade == 1`.

### Trunk

The demo texture already bakes the tapered trunk, and the three billboards show
it. The old separate flat trunk cards are removed. The demo's extra
`CylinderGeometry(0.12, 0.22, 2.5, 6)` `MeshToonMaterial` trunk is **not**
added: the mass path is one instanced quad mesh, and adding a second geometry
would be a separate instanced draw/vertex path. Delta documented below; the
baked billboard trunk is retained.

## Changes

- `crates/sim-render/src/vegetation.rs`
  - Replaced the tint-mask conifer with `conifer_variant()` (literal painter),
    `ConiferCanvas` (anti-aliased fill), cubic/quadratic flattening, and the
    demo's pseudo-random/tier/colour data.
  - `foliage_atlas()` now packs four 512 x 512 variants into the left half.
  - `add_mass_tree()` emits three 6.4 x 8.5 crossed cards at 0/60/120 degrees,
    bottom on ground, variant in the per-instance phase channel.
  - Kept the old per-tree RNG draw sequence (`burn_legacy_tree_draws`) so shared
    placement/count logic is unchanged.
  - Removed the gold hash/tint palette and the flat trunk cards.
  - Updated/added unit tests for the painter, variants, geometry, and variant
    assignment.
- `crates/sim-render/src/mass_foliage.wgsl`
  - Unlit conifer branch with variant-atlas UVs and `alphaTest 0.2`.
  - Exact demo sway; bushes keep the old branch.
  - Variant passed through a flat per-instance varying.
- No `scene.rs`, `lib.rs`, `renderer.rs`, `web/style-spike/main.ts`, contract, or
  public-API changes.

## Verification

Run in `/tmp/opencode/lapster-spike-conifer` on `spike/conifer-billboards`.

| Command | Result |
|---|---|
| `cargo test -p sim-render` | **PASS** — 97 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (exit 0) — only the pre-existing Cargo manifest warning `unused field rust-version in workspace.package` |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo build -p sim-render --release --target wasm32-unknown-unknown --features xr-external` | **PASS** |
| `wasm-bindgen --target web --out-dir web/pkg ...` + `esbuild web/style-spike/main.ts` | **PASS** |
| Browser: `http://127.0.0.1:3000/web/style-spike/?quality=high&treeMass=12&bushMass=0&grass=0` | **PASS** — viewer ready, no page errors |

The manual wasm + wasm-bindgen + esbuild path was used and **skipped wasm-opt**
because `/tmp` is close to quota (target/ is 2.3 GB, 1.5 GB free). The architect
should re-run the normal `npm --prefix web run build:viewer` on a machine with
room before sharing/promotion.

### Browser observations

At the requested URL (`treeMass=12`, `bushMass=0`, high quality):

- `massFoliage.trees.instances` = **56,634** cards = **18,878 trees** across 64
  layers (~295 accepted trees/layer, unchanged). Active at 12 layers = 10,638
  cards / 3,546 trees.
- `massFoliage.bushes.instances` = 84,720 (inactive at `bushMass=0`).
- Layered drooping bough tiers, baked tapered trunks sitting on the ground, the
  left-sunlit/right-shaded split, and dark under-bough bands are all visible.
- All four variants render; gold variant 3 is clearly visible and follows the
  `i % 4` ~25% assignment. Green variants 0-2 use the demo greens.
- Two frames captured 1.2 s apart show the trees displaced by the wind sway.
- The light-green broadleaf blobs among the conifers are the unchanged
  near-field foliage meshes sampling the leaf half.
- Canvas average colour and silhouette now match the demo design rather than the
  previous neutral-mask/tinted approximation.

## Deltas from the demo

1. **Texture resolution:** variants are 512 x 512 in a shared 2048 x 1024 atlas
   instead of four full 1024 x 1024 textures. Exact painter at 50% resolution;
   one texture and one instanced draw preserved.
2. **Geometry encoding:** shared unit quad with `cull_mode: None` instead of the
   demo's explicit front/back triangle list. Equivalent double-sided result.
3. **Trunk:** baked tapered billboard trunk only; the demo's separate 6-sided
   cylinder trunk is not added.
4. **Scale:** fixed 6.4 x 8.5 m demo cards instead of the old 0.90..1.08
   per-tree scale. Old height/radius draws are still consumed to keep
   placement RNG identical.
5. **Wind uniform:** the demo's 0.4 default rides in the per-instance weight;
   `mass_params.wind_strength` remains the engine's 1.0 global scale. No
   renderer change and no new UI control.
6. **Fade:** the engine distance/near fade multiplies geometry and sway at fade
   edges. It does not change the design or the formula when fully visible.

## Findings

- The exact design reads as a conifer immediately: tiered skirts, baked trunk,
  sunlit/shaded split, and the gold accent. Bushes and near-field foliage are
  visually unchanged.
- One instanced tree draw and one instanced bush draw remain; no per-tree meshes
  and no per-frame allocations were added.
- Placement parity is structural: the old per-tree draw sequence is still
  consumed, so candidate/jitter/raycast selection and per-layer tree counts do
  not move.
- Variant assignment is deterministic and exactly 25% gold.
- The 512 atlas is visibly softer than a full 1024 demo texture at very close
  range, but holds up at normal viewing distance and keeps VRAM at the previous
  8 MB.

## Risks

- **Licensing:** this is now a direct port of an unlicensed user-supplied demo.
  It needs owner permission/attribution before promotion.
- 25% gold is the demo behaviour but may read busier than the previous 6%; this
  is a product look decision.
- Baked sun/shade is card-relative and does not follow the world sun direction.
- 512 x 512 variant cells and mip filtering can soften edges; transparent margins
  keep adjacent cells from bleeding into the silhouette.
- The missing 3D cylinder trunk is most noticeable at very close range; the
  baked billboard trunk is still tapered and brown.
- `web/tests/style-spike.spec.ts` still asserts
  `style.mass.trees.instances > 100_000`, which encodes the old ~5-cards/tree
  model. With 3 cards/tree the maximum is `64 * 300 * 3 = 57,600`. Update that
  assertion on promotion (assert tree count or `>= 55_000`).
- The manual build skipped wasm-opt; re-run the normal build path before sharing.
- The no-op legacy RNG burn remains intentionally odd and must be replaced with
  deliberate placement seeding before promotion.

## Recommendation

**`test`** — sign off and deploy `spike/conifer-billboards` to the dev preview so
the product owner can compare the in-engine look directly against the supplied
demo. Do not promote until the licensing question is resolved, the look/gold
frequency is accepted, and the stale style-spike instance assertion is updated.
If the 3D cylinder trunk or full-resolution variants are required, treat those as
follow-ups rather than promotion blockers unless the product owner says
otherwise.

## Open questions

1. Does the product owner grant permission to port the unlicensed demo's painter,
   geometry, and wind shader, and with what attribution?
2. Keep the demo's ~25% gold, or reduce it in-engine?
3. Add the separate 3D cylinder trunk, or keep the baked billboard trunk?
4. Is the 512 x 512 variant atlas acceptable, or should variants be 1024 with a
   larger/array texture?
5. Keep the fixed 8.5 m card height, or reintroduce per-tree scale?
6. Should `mass_params.wind_strength` become the demo's 0.4 directly (one-line
   renderer change) or stay as the 1.0 engine scale with the 0.4 per-instance
   weight?
7. Follow-up: reconcile the editor-exported GLB prop conifers (`prop_tree_*`)
   with the runtime billboard conifers.

## Architect sign-off

Pending re-review of this exact port. The previous sign-off applied to the
rejected approximation at `f80f7a9`; it does not cover this change.
