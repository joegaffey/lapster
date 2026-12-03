# Spike: exact conifer billboards for mass foliage

- **Branch:** `spike/conifer-billboards`
- **Base:** `dev` @ `abb5288`
- **Status:** exact port + tree-frame wind + per-instance scale implemented and
  visually validated; WGSL/Tint uniformity blocker fixed and WebGPU-validated;
  awaiting architect re-review
- **Recommendation:** `test` (dev-preview look test), not promote yet

## Objective

The human rejected the first approximation (neutral tint mask, toon-lit tinted
shader, 6% gold, flat trunk cards). This iteration is a **literal port of the
supplied Three.js demo**: the same canvas painter, four texture variants
(variant 3 gold), three crossed 6.4 x 8.5 m alpha-cutout planes, the unlit
`MeshBasicMaterial` look with `alphaTest 0.2`, per-instance size variation, and
the exact `applySway` wind vertex shader evaluated in the **tree** frame.
Placement, spacing, candidate selection, layer counts, and tree counts stay
unchanged.

Out of scope: the editor-exported GLB prop conifers
(`web/track-ed-src/src/kernel/conifer.ts` -> `prop_tree_*`).

## Licensing

The reference demo was user-supplied and is **unlicensed**. This branch is now a
direct port of that demo's painting algorithm, geometry, material settings,
scale, and wind code, implemented in Rust/WGSL. **Do not promote this port
without a licensing decision from the product owner.** This note supersedes the
previous "unlicensed, independent technique" note for the approximation.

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

### Geometry and per-instance scale (`buildConiferGeometry`)

- Three crossed planes per tree at `[0, PI/3, 2*PI/3]` plus the existing
  per-tree base yaw.
- Base card `w = 6.4`, `h = 8.5`. The demo scales every instance; this port now
  applies a deterministic per-tree X/Y scale from the placement RNG values that
  were already being consumed for parity:
  `scale_x = 0.5 + radius_norm * 0.7`,
  `scale_y = 0.5 + height_norm * 0.7`, where
  `radius_norm = (radius - 1.0) / 0.9`, `height_norm = (height - 2.6) / 1.9`
  and `radius`/`height` are the old 1.0..1.9 / 2.6..4.5 draws. Both scales are
  in 0.5..1.2; X and Y vary independently, and Z follows X.
- Effective card is `CONIFER_CARD_W * scale_x` by `CONIFER_CARD_H * scale_y`,
  centred at `base.y + card_height / 2`, so the bottom sits on the ground and
  the baked trunk scales with the card.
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

Exact formula, evaluated with `local_height` in metres (0..8.5 before scale):

```glsl
let wind_speed = mass_params.wind_strength * input.cluster_wind.w;
let local_height = (input.position.y + 0.5) * input.shape.y;
let sway = sin(
    mass_params.time * 2.3 * (wind_speed + 0.15) + local_height * 0.4
) * 0.14 * local_height * wind_speed;
let tree_yaw = input.tint_phase.r;
let local_x = vec3<f32>(cos(tree_yaw), 0.0, -sin(tree_yaw));
let local_z = vec3<f32>(sin(tree_yaw), 0.0, cos(tree_yaw));
world += (local_x * sway + local_z * (sway * 0.4)) * fade;
```

The demo injects `applySway` before the instance matrix, so all three planes of
one tree sway in the **tree's** local x/z frame and only then rotate by the
instance yaw. The shader therefore reads the tree yaw from `tint_phase.r`, not
the per-card yaw `shape.z` (0/60/120 degrees). Using `shape.z` made the three
cards sway in different directions and shear the tree; the tree-frame yaw makes
them lean as one while each card keeps its own orientation for the quad.

`tint_phase.rgb` is unused for unlit conifers, so `r` now carries the tree yaw
and `w` carries the variant index. Bushes still use `tint_phase.rgb` as colour
and `tint_phase.w` as wind phase, unchanged.

The demo default `uWindSpeed` of 0.4 is carried in the per-instance weight;
`mass_params.wind_strength` stays at the engine's 1.0 scale, so the effective
default is 0.4. The existing distance/near fade multiplies the whole tree
(including sway) only at fade edges; the formula is exact when `fade == 1`.

### Trunk

The demo texture already bakes the tapered trunk, and the three billboards show
it. The old separate flat trunk cards are removed. The demo's extra
`CylinderGeometry(0.12, 0.22, 2.5, 6)` `MeshToonMaterial` trunk is **not**
added: the mass path is one instanced quad mesh, and adding a second geometry
would be a separate instanced draw/vertex path. Delta documented below; the
baked billboard trunk is retained and scales with the per-tree card scale.

## Changes

- `crates/sim-render/src/vegetation.rs`
  - Replaced the tint-mask conifer with `conifer_variant()` (literal painter),
    `ConiferCanvas` (anti-aliased fill), cubic/quadratic flattening, and the
    demo's pseudo-random/tier/colour data.
  - `foliage_atlas()` packs four 512 x 512 variants into the left half.
  - `add_mass_tree()` emits three crossed cards at 0/60/120 degrees, bottom on
    ground. Card width/height now use the per-tree demo scale derived from the
    existing height/radius draws.
  - `add_mass_tree()` passes `tint = [tree_yaw, 0.0, 0.0]` and keeps the variant
    in the per-instance phase channel (`tint_phase.w`). The per-card yaw stays
    `phase + index * TAU/6` for orientation only.
  - Kept the old per-tree RNG draw sequence (`burn_legacy_tree_draws`) so shared
    placement/count logic is unchanged.
  - Removed the gold hash/tint palette and the flat trunk cards.
  - Updated/added unit tests for the painter, variants, geometry, variant
    assignment, per-instance scale, and shared tree-yaw sway frame.
- `crates/sim-render/src/mass_foliage.wgsl`
  - Unlit conifer branch with variant-atlas UVs and `alphaTest 0.2`.
  - Exact demo sway built from `tint_phase.r` (tree yaw), not `shape.z`.
  - Bushes keep the old branch; the bush colour/phase channel use is untouched.
  - `MassOut.kind` is now `@interpolate(flat)`, matching the per-instance
    constant it carries (`variant` was already flat).
  - `fs_mass` samples `leaf_texture` exactly once, unconditionally, and selects
    the conifer atlas UV vs. the legacy/bush UV before sampling; the branch only
    selects/returns the result. This removes `textureSample` from any branch or
    post-conditional-return path (see the WebGPU uniformity section).
- No `scene.rs`, `lib.rs`, `renderer.rs`, `web/style-spike/main.ts`, contract, or
  public-API changes.

## Verification

Run in `/tmp/opencode/lapster-spike-conifer` on `spike/conifer-billboards`.

| Command | Result |
|---|---|
| `cargo fmt -p sim-render -- --check` | **PASS** |
| `cargo test -p sim-render` | **PASS** — 98 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | **PASS** (exit 0) — only the pre-existing Cargo manifest warning `unused field rust-version in workspace.package` |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | **PASS** |
| `cargo build -p sim-render --release --target wasm32-unknown-unknown --features xr-external` | **PASS** |
| `wasm-bindgen --target web --out-dir web/pkg ...` + `npx esbuild web/style-spike/main.ts` | **PASS** |
| Browser: `http://127.0.0.1:3000/web/style-spike/?quality=high&treeMass=12&bushMass=0&grass=0` | **PASS** — viewer ready, 0 page errors |
| WebGPU/Tint: same URL with `&v=uniformity`, Chrome 158 headless + Vulkan (`--enable-unsafe-webgpu`), HUD `backend=BrowserWebGpu` | **PASS** — shader module and `mass foliage pipeline` validate; 0 WGSL/WebGPU errors, 261 trees / 10,638 cards render |

New coverage: `conifer_tree_emits_three_crossed_cards` asserts the shared tree
yaw, zeroed unused colour channels, the variant in `tint_phase.w`, and card
sizes within the 0.5..1.2 per-instance range. `conifer_sway_frame_uses_tree_yaw_not_card_yaw`
asserts the three cards have different card yaws but one shared tree yaw, and
that a second tree gets its own yaw.

The manual wasm + wasm-bindgen + esbuild path was used and **skipped wasm-opt**
because `/tmp` is close to quota (4.5 GB used, 1.5 GB free). The architect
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
- **Per-instance size variation is now obvious**: the stand mixes short and tall
  trees (roughly half to full 8.5 m card height) instead of a uniform row.
- All four variants render; gold variant 3 is clearly visible and follows the
  `i % 4` ~25% assignment. Green variants 0-2 use the demo greens.
- Two uncropped frames captured 1.0 s apart (HUD hidden) show each tree's canopy
  displaced together and returning as one; the trunk base stays planted. The
  three cards do **not** shear against each other, which was the bug when the
  shader used `shape.z` for the sway frame.
- The light-green broadleaf blobs among the conifers are the unchanged
  near-field foliage meshes sampling the leaf half.
- Canvas average colour and silhouette match the demo design rather than the
  previous neutral-mask/tinted approximation.

### WebGPU uniformity fix

The dev preview was blank on WebGPU with Tint reporting:

```text
error: 'textureSample' must only be called from uniform control flow
  let texel = textureSample(leaf_texture, leaf_sampler, uv);
note: control flow depends on possibly non-uniform value
  if !is_trunk && !is_bush {
note: parameter 'input' of 'fs_mass' may be non-uniform
```

Two Tint-specific behaviours caused this; both are now fixed:

1. `MassOut.kind` was a normally interpolated varying even though it is a
   per-instance constant. It is now `@interpolate(flat)` (like `variant`), so a
   branch on `is_trunk`/`is_bush` is uniform across the primitive.
2. Flat `kind` alone was not enough: Tint also treats code **after a conditional
   `return`** as potentially non-uniform, so the second `textureSample` (the bush
   / legacy path) was still rejected. `fs_mass` now takes a single
   `textureSample` in top-level uniform control flow and uses
   `select(legacy_uv, conifer_uv, is_conifer)` to choose the UV. The branch then
   only discards/returns the sampled conifer texel or runs the unchanged
   bush/leaf shading on the legacy sample.

The painter, conifer material (unlit, `alphaTest 0.2`, sRGB encode), four atlas
variants, tree-frame wind, and bush/leaf path are unchanged.

Note: the workspace's naga-based `Validator` (the existing shader unit-test
pattern) accepts both the broken and fixed modules, so it does not catch this
class of uniformity error. Verification must use a Tint-backed WebGPU device
(here: headless Chrome with `--enable-unsafe-webgpu --enable-features=Vulkan`).
The fix is semantics-preserving for the legacy UV: bushes still sample
`0.5 + 0.5 * uv.x`, trunks still sample `uv`, and conifers still sample their
variant cell.

## Deltas from the demo

1. **Texture resolution (retained):** variants are 512 x 512 in a shared
   2048 x 1024 atlas instead of four full 1024 x 1024 textures. Four 1024 cells
   plus the 1024 leaf half would need a >2048 dimension (2048 min is the WebGL2
   guarantee; 3072+ is not) or a texture-array binding change, and would raise
   VRAM from ~8 MB to ~24 MB. Neither is safe for this pass, so the 512 cells
   are kept. This is the one resolution delta.
2. **Geometry encoding:** shared unit quad with `cull_mode: None` instead of the
   demo's explicit front/back triangle list. Equivalent double-sided result.
3. **Trunk:** baked tapered billboard trunk only; the demo's separate 6-sided
   cylinder trunk is not added.
4. **Scale source:** per-instance scale is derived from the already-consumed
   placement height/radius draws rather than the demo's separate `pseudoRand1/2`
   draws, so placement RNG parity is preserved. The mapping is
   `0.5 + norm * 0.7` (range 0.5..1.2) with independent X/Y and Z = X; the
   supplied demo snippet used `0.85 + pseudoRand * 0.35`. No new RNG draws.
5. **Per-instance tilt:** fixed at 0 for conifers (the old broadleaf path had a
   small random lean); the demo's conifer cards are upright.
6. **Wind uniform:** the demo's 0.4 default rides in the per-instance weight;
   `mass_params.wind_strength` remains the engine's 1.0 global scale. No
   renderer change and no new UI control.
7. **Fade:** the engine distance/near fade multiplies geometry and sway at fade
   edges. It does not change the design or the formula when fully visible.

## Findings

- The exact design reads as a conifer immediately: tiered skirts, baked trunk,
  sunlit/shaded split, and the gold accent. Bushes and near-field foliage are
  visually unchanged.
- The tree-frame sway fix removes the inter-card shearing: all three planes of a
  tree translate by the same sway vector before their own rotation.
- Per-instance scale from the recycled placement draws restores the demo's
  height variety with no change to placement, counts, or RNG consumption.
- Tint requires both flat interpolation for a branch-guarding value *and* no
  derivative sampling after a conditional early return. Sampling once up front
  and selecting the UV is the minimal structure that satisfies both while
  preserving the exact conifer and bush looks.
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
  baked billboard trunk is still tapered, brown, and correctly scaled.
- `web/tests/style-spike.spec.ts` still asserts
  `style.mass.trees.instances > 100_000`, which encodes the old ~5-cards/tree
  model. With 3 cards/tree the maximum is `64 * 300 * 3 = 57,600`. Update that
  assertion on promotion (assert tree count or `>= 55_000`).
- The naga validator used by unit tests does not enforce Tint's uniformity
  rules, so a green `cargo test -p sim-render` is not sufficient for shader
  uniformity. WebGPU browser validation is required for changes to
  `mass_foliage.wgsl` control flow.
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
   geometry, scale, and wind shader, and with what attribution?
2. Keep the demo's ~25% gold, or reduce it in-engine?
3. Add the separate 3D cylinder trunk, or keep the baked billboard trunk?
4. Is the 512 x 512 variant atlas acceptable, or should variants be 1024 with a
   larger/array texture (and the extra VRAM/binding work)?
5. Should `mass_params.wind_strength` become the demo's 0.4 directly (one-line
   renderer change) or stay as the 1.0 engine scale with the 0.4 per-instance
   weight?
6. Is the derived 0.5..1.2 scale mapping acceptable, or should it match the
   supplied demo snippet's 0.85..1.2 exactly?
7. Follow-up: reconcile the editor-exported GLB prop conifers (`prop_tree_*`)
   with the runtime billboard conifers.

## Architect sign-off

Date: 2026-12-03. Reviewed `8ad2ea8` and `be8cd32` against `dev` @ `abb5288`.
The diff is limited to `crates/sim-render/src/vegetation.rs`,
`crates/sim-render/src/mass_foliage.wgsl`, and this report. No contract, scene,
renderer, CI, or agent-config edits.

Re-run by the architect:

| Command | Result |
|---|---|
| `cargo fmt -p sim-render -- --check` | PASS |
| `cargo test -p sim-render` | PASS — 98 passed, 0 failed |
| `cargo clippy -p sim-render -- -D warnings` | PASS (exit 0; pre-existing `workspace.package.rust-version` warning) |
| `cargo check -p sim-render --target wasm32-unknown-unknown` | PASS |
| LAN Vite browser at `?quality=high&treeMass=12&bushMass=0&grass=0` | PASS — exact painter visible, varied heights, ~25% gold, tree-frame sway, no page errors |

Decision: **test**. Accepted for a dev-preview look test only; not a promotion
or merge. The literal painter, four variants, unlit alpha-test material, exact
sway formula, tree-local sway frame, and demo-style scale variation are in
place. Remaining deltas are documented above: 512x512 variant cells, the
separate 3D cylinder trunk, per-instance tilt, and the engine's distance fade.
Promotion still requires the product owner's licensing/attribution decision, the
stale `mass.trees.instances > 100_000` assertion update, and a decision on the
remaining look deltas.

### Follow-up fix (Tint uniform flow)

`a13ed49` declares `MassOut.kind` flat and moves the single `textureSample`
into uniform control flow (select the conifer/bush UV before sampling). The
architect re-ran `cargo fmt -p sim-render -- --check`, `cargo test -p
sim-render` (98 passed), `cargo clippy -p sim-render -- -D warnings`, and the
wasm check; the spike also validated the WebGPU/Tint pipeline in the browser
with zero shader/pipeline errors.

